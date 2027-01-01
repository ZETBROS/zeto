use super::{is_sender_allowed, split_chunks};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

pub const DEFAULT_NTFY_SERVER_URL: &str = "https://ntfy.sh";
const MAX_NTFY_TOPIC_LEN: usize = 64;
const MAX_NTFY_MESSAGE_CHARS: usize = 4000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NtfyConfig {
    #[serde(default = "default_ntfy_server_url")]
    pub server_url: String,
    pub topic: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bearer_token: Option<String>,
    #[serde(default)]
    pub allowed_senders: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

fn default_ntfy_server_url() -> String {
    DEFAULT_NTFY_SERVER_URL.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NtfyEvent {
    pub id: String,
    pub time: i64,
    pub event: String,
    pub topic: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub click: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender: Option<String>,
}

fn has_control_chars(s: &str) -> bool {
    s.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
}

/// Normalize and validate an ntfy server base URL (self-hosted or `https://ntfy.sh`).
/// Validates via `url_safety::validate_outbound_url` (allowing loopback/private IPs for self-hosting
/// while unconditionally blocking cloud metadata endpoints and IDNA SSRF bypasses).
pub fn normalize_ntfy_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(DEFAULT_NTFY_SERVER_URL.to_string());
    }
    if has_control_chars(trimmed) || trimmed.chars().any(char::is_whitespace) {
        return Err("ntfy server URL contains invalid whitespace or control characters.".to_string());
    }
    if trimmed.contains('?') || trimmed.contains('#') {
        return Err("ntfy server URL must not include a query string or fragment.".to_string());
    }
    let normalized_scheme = if let Some((scheme, rest)) = trimmed.split_once("://") {
        let lower = scheme.to_ascii_lowercase();
        if lower != "http" && lower != "https" {
            return Err("ntfy server URL must start with http:// or https://.".to_string());
        }
        format!("{lower}://{rest}")
    } else {
        return Err("ntfy server URL must start with http:// or https://.".to_string());
    };
    let policy = crate::url_safety::UrlPolicy {
        allow_loopback: true,
        allow_private_ips: true,
        allowed_domains: Vec::new(),
        blocked_domains: Vec::new(),
    };
    let validated = crate::url_safety::validate_outbound_url(&normalized_scheme, &policy)?;
    Ok(validated.trim_end_matches('/').to_string())
}

/// Validate an ntfy topic name strictly to avoid path traversal or query injection.
pub fn verify_ntfy_topic(topic: &str) -> Result<String, String> {
    let clean = topic.trim();
    if clean.is_empty() {
        return Err("ntfy topic is required.".to_string());
    }
    if clean.len() > MAX_NTFY_TOPIC_LEN {
        return Err(format!(
            "ntfy topic exceeds maximum length of {MAX_NTFY_TOPIC_LEN} characters."
        ));
    }
    if !clean
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(
            "ntfy topic may only contain ASCII letters, digits, hyphens, and underscores."
                .to_string(),
        );
    }
    Ok(clean.to_string())
}

/// Validate and normalize an `NtfyConfig`.
pub fn validate_ntfy_config(cfg: &NtfyConfig) -> Result<NtfyConfig, String> {
    let server_url = normalize_ntfy_url(&cfg.server_url)?;
    let topic = verify_ntfy_topic(&cfg.topic)?;
    let bearer_token = match cfg.bearer_token.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(tok) => {
            if has_control_chars(tok) || tok.chars().any(char::is_whitespace) {
                return Err("ntfy bearer token contains invalid characters.".to_string());
            }
            Some(tok.to_string())
        }
    };
    if let Some(p) = cfg.priority {
        if !(1..=5).contains(&p) {
            return Err("ntfy priority must be between 1 and 5.".to_string());
        }
    }
    let title = match cfg.title.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(t) => {
            if has_control_chars(t) {
                return Err("ntfy title must not contain CR, LF, or NUL.".to_string());
            }
            Some(t.to_string())
        }
    };
    let mut allowed_senders = Vec::new();
    for entry in &cfg.allowed_senders {
        let s = entry.trim();
        if s.is_empty() {
            continue;
        }
        if has_control_chars(s) {
            return Err("ntfy allowed sender contains invalid control characters.".to_string());
        }
        if !allowed_senders.iter().any(|existing: &String| existing.eq_ignore_ascii_case(s)) {
            allowed_senders.push(s.to_string());
        }
    }
    Ok(NtfyConfig {
        server_url,
        topic,
        bearer_token,
        allowed_senders,
        priority: cfg.priority,
        title,
    })
}

/// Parse one NDJSON line from an ntfy `/json` stream.
/// Returns `Ok(None)` for blank lines or non-message control frames (`open`, `keepalive`, etc.).
pub fn parse_ntfy_event_line(line: &str) -> Result<Option<NtfyEvent>, String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let val: Value =
        serde_json::from_str(trimmed).map_err(|e| format!("Invalid ntfy event JSON: {e}"))?;
    let obj = val
        .as_object()
        .ok_or_else(|| "ntfy event line must be a JSON object.".to_string())?;
    let event_kind = obj
        .get("event")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if event_kind != "message" {
        return Ok(None);
    }
    let id = obj
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "ntfy message event missing id.".to_string())?
        .to_string();
    let topic = obj
        .get("topic")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "ntfy message event missing topic.".to_string())?
        .to_string();
    let time = obj
        .get("time")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let message = obj
        .get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let title = obj
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let tags = obj
        .get("tags")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let priority = obj
        .get("priority")
        .and_then(|v| v.as_u64())
        .and_then(|n| u8::try_from(n).ok())
        .filter(|p| (1..=5).contains(p));
    let click = obj
        .get("click")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let sender = obj
        .get("sender")
        .or_else(|| obj.get("author"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    Ok(Some(NtfyEvent {
        id,
        time,
        event: event_kind.to_string(),
        topic,
        message,
        title,
        tags,
        priority,
        click,
        sender,
    }))
}

/// Fail-closed sender allowlist check for incoming ntfy message events.
pub fn is_ntfy_sender_allowed(allowed_senders: &[String], event: &NtfyEvent) -> bool {
    let has_rules = allowed_senders.iter().any(|s| !s.trim().is_empty());
    if !has_rules {
        return true;
    }
    let Some(sender) = event.sender.as_deref() else {
        return false;
    };
    is_sender_allowed(allowed_senders, sender, None)
}

/// Publish a message (chunked if long) to an ntfy topic via its JSON publish endpoint.
pub async fn send_ntfy_message(
    http: &Client,
    cfg: &NtfyConfig,
    message: &str,
    title: Option<&str>,
    priority: Option<u8>,
    tags: &[String],
) -> Result<(), String> {
    let valid = validate_ntfy_config(cfg)?;
    let effective_priority = priority.or(valid.priority);
    if let Some(p) = effective_priority {
        if !(1..=5).contains(&p) {
            return Err("ntfy priority must be between 1 and 5.".to_string());
        }
    }
    let effective_title = title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(valid.title.as_deref());
    if let Some(t) = effective_title {
        if has_control_chars(t) {
            return Err("ntfy title must not contain CR, LF, or NUL.".to_string());
        }
    }

    let url = valid.server_url.clone();
    for chunk in split_chunks(message, MAX_NTFY_MESSAGE_CHARS) {
        let mut payload = json!({
            "topic": valid.topic,
            "message": chunk,
        });
        if let Some(t) = effective_title {
            payload["title"] = json!(t);
        }
        if let Some(p) = effective_priority {
            payload["priority"] = json!(p);
        }
        if !tags.is_empty() {
            payload["tags"] = json!(tags);
        }
        let mut req = http
            .post(&url)
            .timeout(Duration::from_secs(15))
            .json(&payload);
        if let Some(tok) = valid.bearer_token.as_deref() {
            req = req.bearer_auth(tok);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("ntfy publish failed: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let detail = resp.text().await.unwrap_or_default();
            return Err(format!(
                "ntfy API HTTP {status}: {}",
                detail.chars().take(180).collect::<String>()
            ));
        }
    }
    Ok(())
}

pub async fn test_ntfy(http: &Client, cfg: &Value) -> Result<Value, String> {
    let parsed = NtfyConfig {
        server_url: cfg
            .get("serverUrl")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        topic: cfg
            .get("topic")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        bearer_token: cfg
            .get("bearerToken")
            .or_else(|| cfg.get("accessToken"))
            .or_else(|| cfg.get("botToken"))
            .and_then(|v| v.as_str())
            .map(ToString::to_string),
        allowed_senders: cfg
            .get("allowedSenders")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        priority: cfg
            .get("priority")
            .and_then(|v| v.as_u64())
            .and_then(|n| u8::try_from(n).ok()),
        title: cfg
            .get("title")
            .and_then(|v| v.as_str())
            .map(ToString::to_string),
    };
    let valid = validate_ntfy_config(&parsed)?;
    let poll_url = format!("{}/{}/json?poll=1&since=10s", valid.server_url, valid.topic);
    let mut req = http.get(&poll_url).timeout(Duration::from_secs(12));
    if let Some(tok) = valid.bearer_token.as_deref() {
        req = req.bearer_auth(tok);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("ntfy server unreachable: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("ntfy server returned HTTP {}", resp.status()));
    }
    Ok(json!({
        "ok": true,
        "detail": format!("Connected to ntfy topic '{}' on {}", valid.topic, valid.server_url)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_url_defaults_and_rejects_bad_inputs() {
        assert_eq!(normalize_ntfy_url("").unwrap(), "https://ntfy.sh");
        assert_eq!(normalize_ntfy_url("  ").unwrap(), "https://ntfy.sh");
        assert_eq!(
            normalize_ntfy_url("https://notify.example.com///").unwrap(),
            "https://notify.example.com"
        );
        assert_eq!(
            normalize_ntfy_url("http://127.0.0.1:8080/").unwrap(),
            "http://127.0.0.1:8080"
        );
        assert!(normalize_ntfy_url("ftp://notify.example.com").is_err());
        assert!(normalize_ntfy_url("https://user:pass@notify.example.com").is_err());
        assert!(normalize_ntfy_url("https://notify.example.com?foo=bar").is_err());
        assert!(normalize_ntfy_url("https://notify.example.com\r\nX-Inject: 1").is_err());
        assert_eq!(
            normalize_ntfy_url("HTTPS://notify.example.com///").unwrap(),
            "https://notify.example.com"
        );
        assert!(normalize_ntfy_url("http://169.254.169.254/").is_err());
        assert!(normalize_ntfy_url("http://metadata.google.internal/").is_err());
        assert!(normalize_ntfy_url("https://").is_err());
    }

    #[test]
    fn verify_topic_strict_charset() {
        assert_eq!(verify_ntfy_topic("ops_alerts-01").unwrap(), "ops_alerts-01");
        assert!(verify_ntfy_topic("").is_err());
        assert!(verify_ntfy_topic("../admin").is_err());
        assert!(verify_ntfy_topic("topic/sub").is_err());
        assert!(verify_ntfy_topic("topic?poll=1").is_err());
        assert!(verify_ntfy_topic("bad topic").is_err());
        assert!(verify_ntfy_topic(&"a".repeat(65)).is_err());
    }

    #[test]
    fn validate_config_normalizes_fields_and_rejects_injection() {
        let cfg = NtfyConfig {
            server_url: "  ".to_string(),
            topic: "  alerts-1 ".to_string(),
            bearer_token: Some("   ".to_string()),
            allowed_senders: vec![" Alice ".to_string(), "alice".to_string(), "".to_string()],
            priority: Some(3),
            title: Some("  Build Status ".to_string()),
        };
        let valid = validate_ntfy_config(&cfg).unwrap();
        assert_eq!(valid.server_url, DEFAULT_NTFY_SERVER_URL);
        assert_eq!(valid.topic, "alerts-1");
        assert_eq!(valid.bearer_token, None);
        assert_eq!(valid.allowed_senders, vec!["Alice"]);
        assert_eq!(valid.title.as_deref(), Some("Build Status"));

        let mut bad = cfg.clone();
        bad.priority = Some(6);
        assert!(validate_ntfy_config(&bad).is_err());

        let mut bad_tok = cfg;
        bad_tok.bearer_token = Some("tok\r\nInject: 1".to_string());
        assert!(validate_ntfy_config(&bad_tok).is_err());
    }

    #[test]
    fn parse_event_line_handles_control_and_message_frames() {
        assert_eq!(parse_ntfy_event_line("").unwrap(), None);
        assert_eq!(
            parse_ntfy_event_line(r#"{"id":"a","time":1,"event":"open","topic":"ops"}"#).unwrap(),
            None
        );
        assert_eq!(
            parse_ntfy_event_line(r#"{"id":"b","time":2,"event":"keepalive","topic":"ops"}"#)
                .unwrap(),
            None
        );
        let msg = parse_ntfy_event_line(
            r#"{"id":"m1","time":1700000000,"event":"message","topic":"ops","message":"ping","title":"Hello","tags":["bot"],"priority":4,"sender":"alice"}"#,
        )
        .unwrap()
        .expect("expected message event");
        assert_eq!(msg.id, "m1");
        assert_eq!(msg.message, "ping");
        assert_eq!(msg.title.as_deref(), Some("Hello"));
        assert_eq!(msg.tags, vec!["bot"]);
        assert_eq!(msg.priority, Some(4));
        assert_eq!(msg.sender.as_deref(), Some("alice"));
        assert!(parse_ntfy_event_line("not json").is_err());
        assert!(parse_ntfy_event_line(r#"{"event":"message","topic":"ops"}"#).is_err());
    }

    #[test]
    fn sender_allowlist_fails_closed_when_configured() {
        let ev_with_sender = NtfyEvent {
            id: "1".into(),
            time: 0,
            event: "message".into(),
            topic: "ops".into(),
            message: "hi".into(),
            title: None,
            tags: vec![],
            priority: None,
            click: None,
            sender: Some("Alice".into()),
        };
        let mut ev_no_sender = ev_with_sender.clone();
        ev_no_sender.sender = None;

        assert!(is_ntfy_sender_allowed(&[], &ev_no_sender));
        assert!(is_ntfy_sender_allowed(&["alice".into()], &ev_with_sender));
        assert!(!is_ntfy_sender_allowed(&["bob".into()], &ev_with_sender));
        assert!(!is_ntfy_sender_allowed(&["alice".into()], &ev_no_sender));
    }
}
