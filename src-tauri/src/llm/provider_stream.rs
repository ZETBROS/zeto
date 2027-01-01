//! Reading a provider's `200` answer, either server-sent events or one JSON body,
//! including the errors providers report inside it.

use super::helpers::format_reqwest_err;
use super::transcript_repair::should_recover_overflow;
use serde_json::{json, Value};
use std::collections::VecDeque;

#[derive(Debug)]
pub(super) enum StreamFault {
    /// The provider sent an `error` object.
    Reported(Value),
    /// The body could not be read to the end.
    Broken(String),
}

impl StreamFault {
    fn message(&self) -> String {
        match self {
            Self::Reported(error) => {
                let text = |key: &str| error.get(key).and_then(Value::as_str);
                let kind = text("type").or_else(|| text("status")).or_else(|| text("code"));
                let detail = text("message").map(str::to_string).unwrap_or_else(|| error.to_string());
                let kind = kind.map(|k| format!("{k}: ")).unwrap_or_default();
                format!("The provider reported an error mid-response: {kind}{detail}")
            }
            Self::Broken(e) => format!("The connection was lost mid-response: {e}"),
        }
    }
}

/// The HTTP status an in-stream `error` object stands for, so the retry and overflow
/// rules apply to it unchanged. 200 means "unrecognised".
pub(super) fn status_of_error(error: &Value) -> u16 {
    let numeric = ["code", "status", "status_code"]
        .iter()
        .find_map(|k| error.get(k).and_then(Value::as_u64))
        .filter(|c| (400..600).contains(c));
    let status = numeric.map(|c| c as u16).unwrap_or_else(|| {
        let kind = ["type", "code", "status"]
            .iter()
            .filter_map(|k| error.get(k).and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        let has = |needles: &[&str]| needles.iter().any(|n| kind.contains(n));
        match () {
            _ if has(&["overloaded"]) => 529,
            _ if has(&["rate_limit", "resource_exhausted", "insufficient_quota"]) => 429,
            _ if has(&["unavailable"]) => 503,
            _ if has(&["timeout", "deadline"]) => 504,
            _ if has(&["api_error", "server_error", "internal"]) => 500,
            _ if has(&["authentication", "unauthenticated", "invalid_api_key"]) => 401,
            _ if has(&["permission"]) => 403,
            _ if has(&["not_found"]) => 404,
            _ if has(&["request_too_large"]) => 413,
            _ if has(&["invalid_request", "invalid_argument", "context_length"]) => 400,
            _ => 200,
        }
    });
    if matches!(status, 200 | 500) && should_recover_overflow(status, &error.to_string()) {
        return 400;
    }
    status
}

fn reported_error(event: &Value, named_error: bool) -> Option<Value> {
    match event.get("error") {
        Some(Value::Null | Value::Bool(false)) | None => {}
        Some(Value::String(s)) if s.is_empty() => {}
        Some(Value::String(s)) => return Some(json!({ "message": s })),
        Some(error) => return Some(error.clone()),
    }
    (named_error || event.get("type").and_then(Value::as_str) == Some("error")).then(|| event.clone())
}

/// Whether an event carries text or thinking the user would see. Tool-call fragments
/// do not count: nothing is shown or run until the whole response has arrived.
fn carries_output(event: &Value) -> bool {
    let text = |v: Option<&Value>| v.and_then(Value::as_str).is_some_and(|s| !s.is_empty());
    let pointers = [
        "/delta/text",
        "/delta/thinking",
        "/choices/0/delta/content",
        "/choices/0/delta/reasoning_content",
    ];
    pointers.iter().any(|p| text(event.pointer(p)))
        || event
            .pointer("/candidates/0/content/parts")
            .and_then(Value::as_array)
            .is_some_and(|parts| parts.iter().any(|p| text(p.get("text"))))
}

pub(super) struct ProviderStream {
    response: reqwest::Response,
    /// Bytes not yet split into a line.
    pending: Vec<u8>,
    /// Text before the first `data:` line; a plain JSON body ends up here whole.
    preamble: String,
    /// Events already read by `probe`.
    ready: VecDeque<Value>,
    saw_data: bool,
    error_event: bool,
    ended: bool,
}

impl ProviderStream {
    pub(super) fn new(response: reqwest::Response) -> Self {
        Self {
            response,
            pending: Vec::new(),
            preamble: String::new(),
            ready: VecDeque::new(),
            saw_data: false,
            error_event: false,
            ended: false,
        }
    }

    pub(super) fn status(&self) -> u16 {
        self.response.status().as_u16()
    }

    fn take_line(&mut self) -> Option<String> {
        let end = match self.pending.iter().position(|b| *b == b'\n') {
            Some(i) => i + 1,
            None if self.ended && !self.pending.is_empty() => self.pending.len(),
            None => return None,
        };
        let line: Vec<u8> = self.pending.drain(..end).collect();
        Some(String::from_utf8_lossy(&line).into_owned())
    }

    async fn read(&mut self) -> Result<Option<Value>, StreamFault> {
        loop {
            while let Some(raw) = self.take_line() {
                let line = raw.trim();
                if let Some(name) = line.strip_prefix("event:") {
                    self.error_event = name.trim() == "error";
                    continue;
                }
                let Some(data) = line.strip_prefix("data:") else {
                    if !self.saw_data {
                        self.preamble.push_str(&raw);
                    }
                    continue;
                };
                self.saw_data = true;
                let Ok(event) = serde_json::from_str::<Value>(data.trim()) else {
                    continue;
                };
                if let Some(error) = reported_error(&event, std::mem::take(&mut self.error_event)) {
                    return Err(StreamFault::Reported(error));
                }
                return Ok(Some(event));
            }
            if self.ended {
                let body_error = (!self.saw_data)
                    .then(|| serde_json::from_str::<Value>(&self.preamble).ok())
                    .flatten()
                    .and_then(|body| reported_error(&body, false));
                return match body_error {
                    Some(error) => Err(StreamFault::Reported(error)),
                    None => Ok(None),
                };
            }
            match self.response.chunk().await {
                Ok(Some(bytes)) => self.pending.extend_from_slice(&bytes),
                Ok(None) => self.ended = true,
                Err(e) => return Err(StreamFault::Broken(format_reqwest_err(&e))),
            }
        }
    }

    /// Reads ahead until the reply holds something the user would see, or ends. A
    /// fault found here happened before anything was shown, so it may be retried.
    pub(super) async fn probe(&mut self) -> Result<(), StreamFault> {
        while let Some(event) = self.read().await? {
            let visible = carries_output(&event);
            self.ready.push_back(event);
            if visible {
                break;
            }
        }
        Ok(())
    }

    /// The next streamed event. A fault here is final: output is already showing.
    pub(super) async fn next_event(&mut self) -> Result<Option<Value>, String> {
        if let Some(event) = self.ready.pop_front() {
            return Ok(Some(event));
        }
        self.read().await.map_err(|fault| fault.message())
    }

    /// The body of a non-streamed reply, after `probe` (`{}` when it was not JSON).
    pub(super) fn into_json(self) -> Value {
        serde_json::from_str(&self.preamble).unwrap_or_else(|_| json!({}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_stream_errors_map_to_statuses() {
        let status = |e: Value| status_of_error(&e);
        assert_eq!(status(json!({ "type": "overloaded_error" })), 529);
        assert_eq!(status(json!({ "type": "rate_limit_error" })), 429);
        assert_eq!(status(json!({ "type": "api_error", "message": "boom" })), 500);
        assert_eq!(status(json!({ "code": 502, "message": "Provider returned error" })), 502);
        assert_eq!(status(json!({ "code": 503, "status": "UNAVAILABLE" })), 503);
        assert_eq!(status(json!({ "type": "authentication_error" })), 401);
        assert_eq!(status(json!({ "type": "invalid_request_error", "message": "prompt is too long" })), 400);
        assert_eq!(status(json!({ "type": "server_error", "message": "maximum context length" })), 400);
        assert_eq!(status(json!({ "message": "something odd" })), 200);
    }

    #[test]
    fn errors_are_recognised_and_null_errors_are_not() {
        assert!(reported_error(&json!({ "type": "error", "error": { "type": "x" } }), false).is_some());
        assert!(reported_error(&json!({ "error": { "message": "x" }, "choices": [] }), false).is_some());
        assert!(reported_error(&json!({ "message": "x" }), true).is_some());
        assert!(reported_error(&json!({ "error": null, "choices": [] }), false).is_none());
    }
}
