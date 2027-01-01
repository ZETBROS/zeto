//! One retry policy for every provider request (Gemini, Anthropic, OpenAI-style).
//!
//! A request is only retried before its response is handed to the caller, so nothing
//! has been shown to the user and no tool from that response has run. That includes
//! an error or a broken body inside a `200`, when no output preceded it.

use super::helpers::format_reqwest_err;
use super::provider_stream::{status_of_error, ProviderStream, StreamFault};
use super::transcript_repair::should_recover_overflow;
use crate::cron_resilience::next_backoff_ms;
use rand::Rng;
use reqwest::header::HeaderMap;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const RETRYABLE_STATUS: &[u16] = &[408, 429, 500, 502, 503, 504, 529];
const CANCEL_POLL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy)]
pub(super) struct RetryPolicy {
    /// Total tries, including the first one.
    pub max_attempts: u32,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
    /// Cap on the sum of all backoff waits, and so on any single `Retry-After`.
    pub max_total_wait_ms: u64,
    /// No further try starts once this much time has passed (bounds slow timeouts).
    pub max_elapsed_ms: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 4,
            base_delay_ms: 1_000,
            max_delay_ms: 16_000,
            max_total_wait_ms: 60_000,
            max_elapsed_ms: 180_000,
        }
    }
}

/// A provider answer. A success is read up to its first output.
pub(super) enum ProviderReply {
    Success(ProviderStream),
    Failed { status: u16, body: String },
}

impl ProviderReply {
    pub(super) fn status(&self) -> u16 {
        match self {
            Self::Success(r) => r.status(),
            Self::Failed { status, .. } => *status,
        }
    }
}

#[derive(Debug)]
pub(super) enum SendError {
    /// Stop or emergency pause ended the backoff wait.
    Cancelled(String),
    Failed(String),
}

fn is_quota_exhausted(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    [
        "insufficient_quota",
        "billing_hard_limit",
        "billing_not_active",
        "credit balance is too low",
        "insufficient credits",
        "insufficient balance",
        "insufficient funds",
        "payment required",
        "spending limit",
        "monthly limit",
        "perday",
        "per day",
        "daily limit",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn is_retryable(status: u16, body: &str) -> bool {
    RETRYABLE_STATUS.contains(&status)
        && !should_recover_overflow(status, body)
        && !(status == 429 && is_quota_exhausted(body))
}

fn parse_retry_after(value: &str, now: chrono::DateTime<chrono::Utc>) -> Option<u64> {
    let value = value.trim();
    if let Ok(secs) = value.parse::<f64>() {
        return (secs.is_finite() && secs >= 0.0).then(|| (secs * 1000.0).ceil() as u64);
    }
    let at = chrono::DateTime::parse_from_rfc2822(value).ok()?;
    Some((at.with_timezone(&chrono::Utc) - now).num_milliseconds().max(0) as u64)
}

/// How long the provider asked us to wait, from headers or Gemini's `RetryInfo`.
fn requested_wait_ms(headers: &HeaderMap, body: &str) -> Option<u64> {
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    if let Some(ms) = header("retry-after-ms").and_then(|v| v.trim().parse::<u64>().ok()) {
        return Some(ms);
    }
    if let Some(ms) = header("retry-after").and_then(|v| parse_retry_after(v, chrono::Utc::now())) {
        return Some(ms);
    }
    let parsed: Value = serde_json::from_str(body).ok()?;
    parsed
        .pointer("/error/details")?
        .as_array()?
        .iter()
        .find_map(|d| d.get("retryDelay").and_then(Value::as_str))
        .and_then(|s| parse_retry_after(s.trim_end_matches('s'), chrono::Utc::now()))
}

fn problem_label(status: Option<u16>) -> String {
    match status {
        Some(429) => "Rate limited".to_string(),
        Some(529) => "Provider overloaded".to_string(),
        Some(code) => format!("Provider error (HTTP {code})"),
        None => "Connection problem".to_string(),
    }
}

fn backoff_with_jitter(policy: &RetryPolicy, retry_index: u32) -> u64 {
    let backoff = next_backoff_ms(retry_index, policy.base_delay_ms, policy.max_delay_ms);
    backoff + rand::thread_rng().gen_range(0..=backoff / 4)
}

async fn cancellable_wait(wait: Duration, cancelled: &(impl Fn() -> bool + Sync)) -> bool {
    let deadline = Instant::now() + wait;
    loop {
        if cancelled() {
            return false;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        tokio::time::sleep(left.min(CANCEL_POLL)).await;
    }
}

/// Sends `request()` until it succeeds, fails permanently, or the policy is spent.
/// `on_retry` receives a short user-facing line before every wait.
pub(super) async fn send_with_retry(
    policy: &RetryPolicy,
    request: impl Fn() -> reqwest::RequestBuilder + Send,
    cancelled: impl Fn() -> bool + Send + Sync,
    mut on_retry: impl FnMut(String) + Send,
) -> Result<ProviderReply, SendError> {
    let started = Instant::now();
    let mut waited_ms: u64 = 0;
    let mut attempt: u32 = 1;
    loop {
        let (status, headers, body, transport_error) = match request().send().await {
            Ok(resp) if resp.status().is_success() => {
                let mut stream = ProviderStream::new(resp);
                match stream.probe().await {
                    Ok(()) => return Ok(ProviderReply::Success(stream)),
                    Err(StreamFault::Reported(error)) => {
                        let status = status_of_error(&error);
                        let body = json!({ "error": error }).to_string();
                        if !is_retryable(status, &body) {
                            return Ok(ProviderReply::Failed { status, body });
                        }
                        (Some(status), HeaderMap::new(), body, None)
                    }
                    Err(StreamFault::Broken(message)) => (None, HeaderMap::new(), String::new(), Some(message)),
                }
            }
            Ok(resp) => {
                let status = resp.status().as_u16();
                let headers = resp.headers().clone();
                let body = resp.text().await.unwrap_or_default();
                if !is_retryable(status, &body) {
                    return Ok(ProviderReply::Failed { status, body });
                }
                (Some(status), headers, body, None)
            }
            Err(e) => {
                let message = format_reqwest_err(&e);
                if !(e.is_connect() || e.is_timeout() || e.is_request()) {
                    return Err(SendError::Failed(message));
                }
                (None, HeaderMap::new(), String::new(), Some(message))
            }
        };

        let requested = status.and_then(|_| requested_wait_ms(&headers, &body));
        let remaining_wait = policy.max_total_wait_ms.saturating_sub(waited_ms);
        if let (Some(ms), Some(code)) = (requested, status) {
            if ms > remaining_wait {
                let detail: String = body.chars().take(300).collect();
                return Err(SendError::Failed(format!(
                    "{} (HTTP {code}): the provider asked to wait {}s, longer than Zeto's {}s retry limit. Try again later. {detail}",
                    problem_label(status),
                    ms.div_ceil(1000),
                    policy.max_total_wait_ms / 1000,
                )));
            }
        }
        let delay = requested
            .unwrap_or_else(|| backoff_with_jitter(policy, attempt - 1))
            .min(remaining_wait);
        let out_of_time = started.elapsed().as_millis() as u64 + delay >= policy.max_elapsed_ms;
        if attempt >= policy.max_attempts || remaining_wait == 0 || out_of_time {
            return match status {
                Some(status) => Ok(ProviderReply::Failed { status, body }),
                None => Err(SendError::Failed(format!(
                    "{} (after {attempt} attempt(s))",
                    transport_error.unwrap_or_default()
                ))),
            };
        }

        attempt += 1;
        on_retry(format!(
            "{}, retrying in {}s ({attempt}/{})",
            problem_label(status),
            delay.div_ceil(1000),
            policy.max_attempts
        ));
        if !cancellable_wait(Duration::from_millis(delay), &cancelled).await {
            return Err(SendError::Cancelled(format!(
                "Stopped while waiting to retry ({}).",
                problem_label(status)
            )));
        }
        waited_ms += delay;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_after_parses_seconds_dates_and_gemini_retry_info() {
        let now = chrono::DateTime::parse_from_rfc3339("2027-01-01T00:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        assert_eq!(parse_retry_after("7", now), Some(7_000));
        assert_eq!(parse_retry_after(" 0 ", now), Some(0));
        assert_eq!(parse_retry_after("Fri, 01 Jan 2027 00:00:12 GMT", now), Some(12_000));
        assert_eq!(parse_retry_after("Thu, 31 Dec 2026 23:59:00 GMT", now), Some(0));
        assert_eq!(parse_retry_after("soon", now), None);
        let gemini = r#"{"error":{"code":429,"details":[{"retryDelay":"22s"}]}}"#;
        assert_eq!(requested_wait_ms(&HeaderMap::new(), gemini), Some(22_000));
    }

    #[test]
    fn quota_exhaustion_is_told_apart_from_rate_limits() {
        assert!(is_quota_exhausted(r#"{"error":{"code":"insufficient_quota"}}"#));
        assert!(is_quota_exhausted("GenerateRequestsPerDayPerProjectPerModel-FreeTier"));
        assert!(!is_quota_exhausted(
            "You exceeded your current quota, please check your plan and billing details. Please retry in 22s."
        ));
        assert!(!is_quota_exhausted("Rate limit reached for requests per minute"));
    }

    #[test]
    fn backoff_grows_and_stays_bounded() {
        let policy = RetryPolicy::default();
        for (index, base) in [(0u32, 1_000u64), (1, 2_000), (2, 4_000), (10, 16_000)] {
            let delay = backoff_with_jitter(&policy, index);
            assert!(delay >= base && delay <= base + base / 4, "{index}: {delay}");
        }
    }
}
