//! Output token limits, and what happens when a reply is cut off by one.

use super::round_policy::notice_step;
use serde_json::{json, Value};

/// Used for models whose limit is not known, and to keep voice replies short.
pub(super) const DEFAULT_MAX_TOKENS: u32 = 4_096;
const STREAMING_MAX_TOKENS: u32 = 64_000;
const NON_STREAMING_MAX_TOKENS: u32 = 16_000;
/// Below this much room, shrinking the request beats shrinking the reply.
const MIN_CONTEXT_ROOM: u64 = 1_024;

#[derive(Clone, Copy)]
pub(super) enum CallShape {
    Streaming,
    NonStreaming,
    Voice,
}

/// Published maximum output of a Claude model. Accepts provider prefixes
/// (`us.anthropic.`, `anthropic/`), date and version suffixes, and dotted versions.
fn published_max_output(model: &str) -> Option<u32> {
    let lower = model.to_ascii_lowercase();
    let name = &lower[lower.find("claude-")? + "claude-".len()..];
    let mut parts = name.split(['-', '.', '@', ':', '[']);
    let family = parts.next()?;
    let number = |part: Option<&str>| part.filter(|p| p.len() <= 2).and_then(|p| p.parse::<u32>().ok());
    let major = number(parts.next())?;
    let version = (major, number(parts.next()).unwrap_or(0));
    match family {
        "fable" | "mythos" if major >= 5 => Some(128_000),
        "opus" | "sonnet" if version >= (4, 6) => Some(128_000),
        "haiku" if version >= (5, 5) => Some(128_000),
        "haiku" if version == (4, 5) => Some(64_000),
        _ => None,
    }
}

/// The `max_tokens` to send to an Anthropic-style endpoint.
pub(super) fn max_tokens_for(model: &str, shape: CallShape) -> u32 {
    let wanted = match shape {
        CallShape::Streaming => STREAMING_MAX_TOKENS,
        CallShape::NonStreaming => NON_STREAMING_MAX_TOKENS,
        CallShape::Voice => return DEFAULT_MAX_TOKENS,
    };
    published_max_output(model).map_or(DEFAULT_MAX_TOKENS, |max| max.min(wanted))
}

/// A smaller `max_tokens` to resend with after a provider rejected the request.
#[derive(Debug, PartialEq)]
pub(super) enum Relimit {
    /// Above the model's own limit; keep using it.
    Model(u32),
    /// Only this request is too close to the context window.
    Context(u32),
}

impl Relimit {
    pub(super) fn tokens(&self) -> u32 {
        match self {
            Self::Model(n) | Self::Context(n) => *n,
        }
    }
}

fn numbers(text: &str) -> Vec<u64> {
    text.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

pub(super) fn relimit(status: u16, body: &str, current: u32) -> Option<Relimit> {
    // Read the message alone: request ids in the body carry digits of their own.
    let parsed: Value = serde_json::from_str(body).unwrap_or_default();
    let message = parsed.pointer("/error/message").or_else(|| parsed.get("message")).and_then(Value::as_str);
    let lower = message.unwrap_or(body).to_ascii_lowercase().replace('`', "");
    if !matches!(status, 400 | 422) || !lower.contains("max_tokens") {
        return None;
    }
    // "input length and max_tokens exceed context limit: A + B > C"
    if let Some((_, sums)) = lower.split_once("exceed context limit:") {
        let [input, _, window] = numbers(sums)[..] else {
            return None;
        };
        let room = window.saturating_sub(input).min(u64::from(current));
        return (room >= MIN_CONTEXT_ROOM && room < u64::from(current)).then(|| Relimit::Context(room as u32));
    }
    let too_large = ["maximum allowed", "too large", "at most", "must be less", "<=", "exceeds the max", "greater than the max"];
    if !too_large.iter().any(|phrase| lower.contains(phrase)) {
        return None;
    }
    // The stated limit is the largest plausible number below what was asked for.
    let stated = numbers(&lower)
        .into_iter()
        .filter(|n| *n >= 256 && *n < u64::from(current))
        .max()
        .map_or(DEFAULT_MAX_TOKENS, |n| n as u32);
    (stated < current).then_some(Relimit::Model(stated))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum CutOff {
    OutputLimit,
    ContextFull,
}

impl CutOff {
    /// The notice shown under a cut-off answer.
    fn note(self) -> &'static str {
        match self {
            Self::OutputLimit => "*[Cut off: the reply reached the model's output limit. Ask me to continue.]*",
            Self::ContextFull => "*[Cut off: the model's context window is full. Compact or start a new chat to continue.]*",
        }
    }
}

/// Reads the stop reason of a stream event or a whole reply, in any provider style.
pub(super) fn cut_off(reply: &Value) -> Option<CutOff> {
    let reason = [
        "/delta/stop_reason",
        "/stop_reason",
        "/choices/0/finish_reason",
        "/candidates/0/finishReason",
    ]
    .iter()
    .find_map(|p| reply.pointer(p).and_then(Value::as_str))?;
    match reason {
        "max_tokens" | "length" | "MAX_TOKENS" => Some(CutOff::OutputLimit),
        "model_context_window_exceeded" => Some(CutOff::ContextFull),
        _ => None,
    }
}

/// Appends the cut-off notice to an answer and returns the text that was added.
pub(super) fn add_cut_off_note(answer: &mut String, cut: Option<CutOff>) -> Option<String> {
    let note = cut?.note();
    let gap = if answer.is_empty() { "" } else { "\n\n" };
    let added = format!("{gap}{note}");
    answer.push_str(&added);
    Some(added)
}

const CUT_OFF_CALL: &str = "This tool call was cut off by the output limit, so it was not run. Split the work into smaller pieces (for example, write a large file in several smaller writes or edits).";
const BAD_ARGUMENTS: &str = "The arguments of this tool call were not valid JSON, so it was not run. Send complete, valid JSON, and split large work into smaller pieces.";

/// Why a call whose arguments arrived whole must not run: it was the last thing in
/// a reply that hit a limit, so fields may be missing.
pub(super) fn whole_call_rejection(cut: Option<CutOff>, last: bool) -> Option<&'static str> {
    (cut.is_some() && last).then_some(CUT_OFF_CALL)
}

/// Parses arguments that arrived as text. `last` marks the final call of the reply.
/// Blank arguments are valid (tools that take none) unless the reply was cut there.
pub(super) fn parse_call_args(raw: &str, cut: Option<CutOff>, last: bool) -> Result<Value, &'static str> {
    if raw.trim().is_empty() {
        return match whole_call_rejection(cut, last) {
            Some(why) => Err(why),
            None => Ok(json!({})),
        };
    }
    serde_json::from_str(raw).map_err(|_| if cut.is_some() { CUT_OFF_CALL } else { BAD_ARGUMENTS })
}

/// The error result and visible step of a call that was not run.
pub(super) fn rejected_call(name: &str, why: &str) -> (Value, Value) {
    let step = notice_step(&format!("Tool call not run: {name}"), why);
    (json!({ "ok": false, "error": why }), step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_follow_the_model_name() {
        let streaming = |m: &str| max_tokens_for(m, CallShape::Streaming);
        for big in [
            "claude-fable-5-2", "claude-mythos-5-1", "claude-opus-4-6", "claude-opus-5-6",
            "claude-sonnet-4-6", "claude-sonnet-5", "claude-haiku-5-5", "claude-haiku-4-5",
            "claude-haiku-4-5-20251001", "us.anthropic.claude-opus-4-6-v1:0",
            "anthropic/claude-sonnet-4.6", "claude-opus-5-6[1m]",
        ] {
            assert_eq!(streaming(big), 64_000, "{big}");
            assert_eq!(max_tokens_for(big, CallShape::NonStreaming), 16_000, "{big}");
            assert_eq!(max_tokens_for(big, CallShape::Voice), 4_096, "{big}");
        }
        for small in [
            "claude-opus-4-5", "claude-opus-4-20250514", "claude-sonnet-4-5-20250929",
            "claude-3-5-sonnet-20241022", "claude-haiku-5", "claude-sonnet-latest",
            "claude-opus-4-1@20250805", "kimi-k2", "my-proxy-model", "",
        ] {
            assert_eq!(streaming(small), 4_096, "{small}");
            assert_eq!(max_tokens_for(small, CallShape::NonStreaming), 4_096, "{small}");
        }
        assert_eq!(published_max_output("claude-haiku-4-5"), Some(64_000));
    }

    #[test]
    fn rejected_limits_are_lowered_and_not_mistaken_for_overflow() {
        use super::super::transcript_repair::should_recover_overflow;
        let anthropic = "max_tokens: 64000 > 32000, which is the maximum allowed number of output tokens for claude-x-4-6";
        assert_eq!(relimit(400, anthropic, 64_000), Some(Relimit::Model(32_000)));
        assert!(!should_recover_overflow(400, anthropic));
        let proxy = "max_tokens is too large: 64000. This model supports at most 8192 completion tokens";
        assert_eq!(relimit(400, proxy, 64_000), Some(Relimit::Model(8_192)));
        assert_eq!(relimit(422, "`max_tokens` is too large", 64_000), Some(Relimit::Model(4_096)));
        assert_eq!(relimit(422, "max_tokens is too large", 4_096), None);
        let window = "input length and `max_tokens` exceed context limit: 188240 + 64000 > 200000, decrease input length or `max_tokens`";
        assert_eq!(relimit(400, window, 64_000), Some(Relimit::Context(11_760)));
        let full = "input length and `max_tokens` exceed context limit: 199900 + 64000 > 200000";
        assert_eq!(relimit(400, full, 64_000), None);
        assert!(should_recover_overflow(400, full), "a full window is an overflow");
        assert_eq!(relimit(400, "prompt is too long: 210000 tokens", 64_000), None);
        assert_eq!(relimit(429, anthropic, 64_000), None);
        let body = json!({ "error": { "message": anthropic }, "request_id": "req_011c-45821-9" }).to_string();
        assert_eq!(relimit(400, &body, 64_000), Some(Relimit::Model(32_000)));
    }

    #[test]
    fn stop_reasons_and_arguments() {
        for reply in [
            json!({ "delta": { "stop_reason": "max_tokens" } }),
            json!({ "stop_reason": "max_tokens" }),
            json!({ "choices": [{ "finish_reason": "length" }] }),
            json!({ "candidates": [{ "finishReason": "MAX_TOKENS" }] }),
        ] {
            assert_eq!(cut_off(&reply), Some(CutOff::OutputLimit), "{reply}");
        }
        assert_eq!(cut_off(&json!({ "stop_reason": "tool_use" })), None);
        let cut = Some(CutOff::OutputLimit);
        assert_eq!(parse_call_args("", None, true), Ok(json!({})));
        assert!(parse_call_args("", cut, true).is_err());
        assert_eq!(parse_call_args("", cut, false), Ok(json!({})));
        assert_eq!(parse_call_args("{\"a\":1}", cut, true), Ok(json!({ "a": 1 })));
        assert!(parse_call_args("{\"a\":\"xx", cut, true).is_err_and(|e| e.contains("cut off")));
        assert!(parse_call_args("{\"a\":\"xx", None, true).is_err_and(|e| e.contains("not valid JSON")));
    }
}
