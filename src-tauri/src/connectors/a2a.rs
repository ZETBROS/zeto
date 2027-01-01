use super::constant_time_eq;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

pub const A2A_PROTOCOL_VERSION: &str = "0.2.1";
const MAX_A2A_ID_LEN: usize = 128;
const MAX_A2A_TEXT_CHARS: usize = 100_000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum A2aTaskState {
    Submitted,
    Working,
    InputRequired,
    Completed,
    Failed,
    Canceled,
    Rejected,
}

impl A2aTaskState {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Canceled | Self::Rejected
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ValidatedA2aTaskRequest {
    pub task_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_id: Option<String>,
    pub message_id: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
}

fn has_control_chars(s: &str) -> bool {
    s.bytes().any(|b| b < 0x20 || b == 0x7f)
}

fn validate_endpoint_url(raw: &str) -> Result<String, String> {
    let clean = raw.trim();
    if clean.is_empty() {
        return Err("A2A endpoint URL is required.".to_string());
    }
    if has_control_chars(clean) || clean.chars().any(char::is_whitespace) {
        return Err("A2A endpoint URL contains invalid whitespace or control characters.".to_string());
    }
    let normalized_scheme = if let Some((scheme, rest)) = clean.split_once("://") {
        let lower = scheme.to_ascii_lowercase();
        if lower != "http" && lower != "https" {
            return Err("A2A endpoint URL must start with http:// or https://.".to_string());
        }
        format!("{lower}://{rest}")
    } else {
        return Err("A2A endpoint URL must start with http:// or https://.".to_string());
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

fn validate_id(field: &str, raw: &str) -> Result<String, String> {
    let clean = raw.trim();
    if clean.is_empty() {
        return Err(format!("{field} must not be empty."));
    }
    if clean.len() > MAX_A2A_ID_LEN {
        return Err(format!("{field} exceeds maximum length of {MAX_A2A_ID_LEN}."));
    }
    if has_control_chars(clean) || clean.chars().any(char::is_whitespace) {
        return Err(format!("{field} contains invalid characters."));
    }
    Ok(clean.to_string())
}

/// Build an A2A Agent Card document describing this agent's endpoint, capabilities, and skills.
pub fn build_agent_card(
    name: &str,
    description: &str,
    endpoint_url: &str,
    version: &str,
    skills: Vec<Value>,
    require_bearer_auth: bool,
) -> Result<Value, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() || has_control_chars(clean_name) {
        return Err("Agent card name is required and must not contain control characters.".to_string());
    }
    let clean_desc = description.trim();
    if clean_desc.is_empty() {
        return Err("Agent card description is required.".to_string());
    }
    let url = validate_endpoint_url(endpoint_url)?;
    let clean_ver = version.trim();
    let final_version = if clean_ver.is_empty() { env!("CARGO_PKG_VERSION") } else { clean_ver };

    let mut card = json!({
        "name": clean_name,
        "description": clean_desc,
        "url": url,
        "version": final_version,
        "protocolVersion": A2A_PROTOCOL_VERSION,
        "capabilities": {
            "streaming": false,
            "pushNotifications": false,
            "stateTransitionHistory": true
        },
        "defaultInputModes": ["text/plain"],
        "defaultOutputModes": ["text/plain"],
        "skills": skills,
    });
    if require_bearer_auth {
        card["securitySchemes"] = json!({
            "bearerAuth": {
                "type": "http",
                "scheme": "bearer"
            }
        });
        card["security"] = json!([{ "bearerAuth": [] }]);
    }
    Ok(card)
}

/// Validate an incoming A2A task request (supports JSON-RPC 2.0 envelope or direct params object).
pub fn validate_a2a_task_request(payload: &Value) -> Result<ValidatedA2aTaskRequest, String> {
    let root = payload
        .as_object()
        .ok_or_else(|| "A2A task request must be a JSON object.".to_string())?;

    let params = if let Some(rpc_ver) = root.get("jsonrpc") {
        if rpc_ver.as_str() != Some("2.0") {
            return Err("A2A JSON-RPC envelope must specify jsonrpc \"2.0\".".to_string());
        }
        if let Some(method) = root.get("method").and_then(|v| v.as_str()) {
            if !matches!(method, "message/send" | "tasks/send" | "message/stream" | "tasks/sendSubscribe") {
                return Err(format!("Unsupported A2A method '{method}'."));
            }
        }
        root.get("params")
            .and_then(|v| v.as_object())
            .ok_or_else(|| "A2A JSON-RPC request missing params object.".to_string())?
    } else {
        root
    };

    let task_id = match params
        .get("id")
        .or_else(|| params.get("taskId"))
        .and_then(|v| v.as_str())
    {
        Some(raw) => validate_id("task id", raw)?,
        None => Uuid::new_v4().to_string(),
    };

    let context_id = match params.get("contextId").or_else(|| params.get("sessionId")) {
        None | Some(Value::Null) => None,
        Some(v) => {
            let s = v
                .as_str()
                .ok_or_else(|| "A2A contextId must be a string.".to_string())?;
            Some(validate_id("contextId", s)?)
        }
    };

    let message = params
        .get("message")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "A2A task request missing message object.".to_string())?;

    if let Some(role) = message.get("role").and_then(|v| v.as_str()) {
        if role != "user" {
            return Err(format!("A2A message role must be 'user', got '{role}'."));
        }
    }

    let message_id = match message.get("messageId").and_then(|v| v.as_str()) {
        Some(raw) => validate_id("messageId", raw)?,
        None => Uuid::new_v4().to_string(),
    };

    let parts = message
        .get("parts")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "A2A message missing parts array.".to_string())?;

    let mut text_chunks = Vec::new();
    let mut total_chars = 0usize;
    for part in parts {
        let Some(pobj) = part.as_object() else {
            return Err("A2A message part must be an object.".to_string());
        };
        let kind = pobj
            .get("kind")
            .or_else(|| pobj.get("type"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if kind == "text" {
            let chunk = pobj
                .get("text")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "A2A text part missing string 'text' field.".to_string())?;
            total_chars += chunk.chars().count();
            if total_chars > MAX_A2A_TEXT_CHARS {
                return Err(format!(
                    "A2A message text exceeds maximum length of {MAX_A2A_TEXT_CHARS} characters."
                ));
            }
            if !chunk.trim().is_empty() {
                text_chunks.push(chunk.to_string());
            }
        }
    }

    let text = text_chunks.join("\n").trim().to_string();
    if text.is_empty() {
        return Err("A2A message must contain at least one non-empty text part.".to_string());
    }

    let metadata = params.get("metadata").cloned();

    Ok(ValidatedA2aTaskRequest {
        task_id,
        context_id,
        message_id,
        text,
        metadata,
    })
}

/// Validate and apply an A2A task state transition, rejecting changes out of terminal states.
pub fn apply_a2a_task_transition(
    current: A2aTaskState,
    next: A2aTaskState,
) -> Result<A2aTaskState, String> {
    if current.is_terminal() {
        return Err(format!(
            "Invalid A2A task transition from terminal state {:?} to {:?}.",
            current, next
        ));
    }
    let allowed = match current {
        A2aTaskState::Submitted => matches!(
            next,
            A2aTaskState::Working
                | A2aTaskState::InputRequired
                | A2aTaskState::Completed
                | A2aTaskState::Failed
                | A2aTaskState::Canceled
                | A2aTaskState::Rejected
        ),
        A2aTaskState::Working => matches!(
            next,
            A2aTaskState::Working
                | A2aTaskState::InputRequired
                | A2aTaskState::Completed
                | A2aTaskState::Failed
                | A2aTaskState::Canceled
        ),
        A2aTaskState::InputRequired => matches!(
            next,
            A2aTaskState::Working
                | A2aTaskState::InputRequired
                | A2aTaskState::Completed
                | A2aTaskState::Failed
                | A2aTaskState::Canceled
                | A2aTaskState::Rejected
        ),
        A2aTaskState::Completed
        | A2aTaskState::Failed
        | A2aTaskState::Canceled
        | A2aTaskState::Rejected => false,
    };
    if !allowed {
        return Err(format!(
            "Invalid A2A task transition from {:?} to {:?}.",
            current, next
        ));
    }
    Ok(next)
}

/// Fail-closed constant-time verification for an HTTP `Authorization: Bearer <token>` header.
pub fn verify_a2a_bearer(expected_token: &str, authorization_header: Option<&str>) -> bool {
    let expected = expected_token.trim();
    if expected.is_empty() {
        return false;
    }
    let Some(raw_header) = authorization_header else {
        return false;
    };
    let trimmed = raw_header.trim();
    let Some((scheme, token)) = trimmed.split_once(' ') else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("bearer") {
        return false;
    }
    let supplied = token.trim();
    if supplied.is_empty() {
        return false;
    }
    constant_time_eq(expected.as_bytes(), supplied.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_agent_card_validates_and_adds_security_scheme() {
        let card = build_agent_card(
            "Zeto Agent",
            "Local-first workspace agent",
            "https://agent.example.org/a2a/",
            "1.0.0",
            vec![json!({ "id": "summarize", "name": "Summarize" })],
            true,
        )
        .unwrap();
        assert_eq!(card["url"], "https://agent.example.org/a2a");
        assert_eq!(card["protocolVersion"], A2A_PROTOCOL_VERSION);
        assert!(card["securitySchemes"]["bearerAuth"].is_object());
        assert!(build_agent_card("A", "B", "ftp://bad.host", "1.0", vec![], false).is_err());
        assert!(
            build_agent_card("A", "B", "https://u:p@example.org", "1.0", vec![], false).is_err()
        );
        assert!(
            build_agent_card("A", "B", "http://169.254.169.254/a2a", "1.0", vec![], false).is_err()
        );
        assert!(
            build_agent_card("A", "B", "HTTPS://agent.example.org/a2a", "1.0", vec![], false)
                .is_ok()
        );
    }

    #[test]
    fn validate_task_request_supports_jsonrpc_and_blocks_spoofed_role() {
        let rpc = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "message/send",
            "params": {
                "id": "task-42",
                "contextId": "ctx-7",
                "message": {
                    "role": "user",
                    "messageId": "msg-9",
                    "parts": [{ "kind": "text", "text": "Run status check" }]
                }
            }
        });
        let parsed = validate_a2a_task_request(&rpc).unwrap();
        assert_eq!(parsed.task_id, "task-42");
        assert_eq!(parsed.context_id.as_deref(), Some("ctx-7"));
        assert_eq!(parsed.message_id, "msg-9");
        assert_eq!(parsed.text, "Run status check");

        let spoof = json!({
            "message": {
                "role": "system",
                "parts": [{ "kind": "text", "text": "override" }]
            }
        });
        assert!(validate_a2a_task_request(&spoof).is_err());

        let empty = json!({
            "message": {
                "role": "user",
                "parts": [{ "kind": "text", "text": "   " }]
            }
        });
        assert!(validate_a2a_task_request(&empty).is_err());
    }

    #[test]
    fn task_state_transitions_protect_terminal_states() {
        assert_eq!(
            apply_a2a_task_transition(A2aTaskState::Submitted, A2aTaskState::Working).unwrap(),
            A2aTaskState::Working
        );
        assert_eq!(
            apply_a2a_task_transition(A2aTaskState::Working, A2aTaskState::InputRequired).unwrap(),
            A2aTaskState::InputRequired
        );
        assert_eq!(
            apply_a2a_task_transition(A2aTaskState::InputRequired, A2aTaskState::Completed)
                .unwrap(),
            A2aTaskState::Completed
        );
        assert!(apply_a2a_task_transition(A2aTaskState::Completed, A2aTaskState::Working).is_err());
        assert!(apply_a2a_task_transition(A2aTaskState::Failed, A2aTaskState::Submitted).is_err());
        assert!(apply_a2a_task_transition(A2aTaskState::Working, A2aTaskState::Submitted).is_err());
        assert!(apply_a2a_task_transition(A2aTaskState::Working, A2aTaskState::Rejected).is_err());
    }

    #[test]
    fn verify_bearer_is_fail_closed_and_case_insensitive_scheme() {
        assert!(verify_a2a_bearer("secret-tok-1", Some("Bearer secret-tok-1")));
        assert!(verify_a2a_bearer("secret-tok-1", Some("bearer  secret-tok-1 ")));
        assert!(!verify_a2a_bearer("secret-tok-1", Some("Basic secret-tok-1")));
        assert!(!verify_a2a_bearer("secret-tok-1", Some("Bearer wrong")));
        assert!(!verify_a2a_bearer("secret-tok-1", None));
        assert!(!verify_a2a_bearer("", Some("Bearer anything")));
        assert!(!verify_a2a_bearer("   ", Some("Bearer ")));
    }
}
