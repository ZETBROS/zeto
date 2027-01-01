//! What a long turn does when it cannot simply carry on: shrinking the transcript
//! after a context overflow, and keeping the record of the work when it fails anyway.

use super::context_hygiene::{prune_single_message, replace_inline_images_in_msg};
use super::round_policy::notice_step;
use super::transcript_repair::should_recover_overflow;
use serde_json::{json, Value};

const TRIMMED_RESULT_CHARS: usize = 300;
const TRIMMED_ARGS_CHARS: usize = 500;
const LISTED_STEPS: usize = 8;

fn blocks<'a>(msg: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    msg.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn is_tool_call_message(msg: &Value) -> bool {
    blocks(msg, "tool_calls").next().is_some()
        || blocks(msg, "content").any(|b| b["type"] == "tool_use")
        || blocks(msg, "parts").any(|p| p.get("functionCall").is_some())
}

fn omitted(chars: usize) -> Value {
    json!({ "_trimmed": format!("{chars} characters of arguments removed to fit the context window") })
}

/// Shortens large call arguments (file contents, patches) while keeping them valid.
fn trim_call_args(msg: &mut Value) {
    let trim_object = |args: &mut Value| {
        let len = args.to_string().len();
        if len > TRIMMED_ARGS_CHARS {
            *args = omitted(len);
        }
    };
    if let Some(calls) = msg.get_mut("tool_calls").and_then(Value::as_array_mut) {
        for call in calls {
            let Some(args) = call.pointer_mut("/function/arguments") else {
                continue;
            };
            let len = args.as_str().map_or(0, str::len);
            if len > TRIMMED_ARGS_CHARS {
                *args = Value::String(omitted(len).to_string());
            }
        }
    }
    if let Some(content) = msg.get_mut("content").and_then(Value::as_array_mut) {
        for block in content.iter_mut().filter(|b| b["type"] == "tool_use") {
            if let Some(input) = block.get_mut("input") {
                trim_object(input);
            }
        }
    }
    if let Some(parts) = msg.get_mut("parts").and_then(Value::as_array_mut) {
        // A signed Gemini call must be sent back exactly as it was received.
        for part in parts.iter_mut().filter(|p| p.get("thoughtSignature").is_none()) {
            if let Some(args) = part.pointer_mut("/functionCall/args") {
                trim_object(args);
            }
        }
    }
}

fn size(msgs: &[Value]) -> usize {
    msgs.iter().map(|m| m.to_string().len()).sum()
}

/// Shrinks everything before the last `keep` tool rounds. No message is removed, so
/// every tool call keeps its result.
fn trimmed(msgs: &[Value], rounds: &[usize], keep: usize) -> Vec<Value> {
    let boundary = if rounds.len() >= keep { rounds[rounds.len() - keep] } else { 0 };
    msgs.iter()
        .enumerate()
        .map(|(i, msg)| {
            if i >= boundary {
                return msg.clone();
            }
            let pruned = prune_single_message(msg, TRIMMED_RESULT_CHARS);
            let mut all_images = usize::MAX;
            let mut out = replace_inline_images_in_msg(&pruned, &mut all_images);
            trim_call_args(&mut out);
            out
        })
        .collect()
}

/// After a context overflow, trims older tool traffic in place, keeping the latest two
/// rounds whole (only the latest one when that would free little). Returns the step to
/// show, or `None` when there was nothing to trim and a retry would be pointless.
pub(super) fn trim_for_overflow(msgs: &mut Vec<Value>) -> Option<Value> {
    let rounds: Vec<usize> = (0..msgs.len()).filter(|&i| is_tool_call_message(&msgs[i])).collect();
    let before = size(msgs);
    let mut out = trimmed(msgs, &rounds, 2);
    if before.saturating_sub(size(&out)) < before / 4 {
        out = trimmed(msgs, &rounds, 1);
    }
    let after = size(&out);
    if after >= before {
        return None;
    }
    *msgs = out;
    Some(notice_step(
        "Context limit reached, trimmed older tool output and retrying",
        &format!("Request history ~{}k → ~{}k characters", before.div_ceil(1000), after.div_ceil(1000)),
    ))
}

pub(super) fn provider_error(provider: &str, status: u16, message: &str) -> String {
    let overflow = if should_recover_overflow(status, message) {
        " (context limit exceeded — compact or start a new chat)"
    } else {
        ""
    };
    if status < 300 {
        format!("{provider}stream error{overflow}: {message}")
    } else {
        format!("{provider}HTTP {status}{overflow}: {message}")
    }
}

/// Whether a step records something that happened, as opposed to a notice, a thought
/// or a piece of harness bookkeeping.
fn is_work_step(step: &Value) -> bool {
    let id = step["id"].as_str().unwrap_or("");
    !["step-notice-", "step-thought-", "step-fb-", "step-compact-"]
        .iter()
        .any(|prefix| id.starts_with(prefix))
}

/// Whether a failed turn has anything worth keeping.
pub(super) fn did_real_work(reply: &str, steps: &[Value]) -> bool {
    !reply.trim().is_empty() || steps.iter().any(is_work_step)
}

/// A short list of the tool steps that ran, or empty. Later turns only see message
/// text, so this is how the model learns what was already done.
pub(super) fn completed_summary(steps: &[Value]) -> String {
    let done: Vec<String> = steps
        .iter()
        .filter(|s| is_work_step(s) && !matches!(s["kind"].as_str(), Some("header" | "thought")))
        .map(|s| {
            let clip = |key: &str| -> String {
                s[key].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect()
            };
            match clip("detail") {
                detail if detail.is_empty() => clip("label"),
                detail => format!("{} ({detail})", clip("label")),
            }
        })
        .collect();
    if done.is_empty() {
        return String::new();
    }
    let recent = &done[done.len().saturating_sub(LISTED_STEPS)..];
    format!(
        "\nCompleted before the error ({} tool step(s), latest last): {}",
        done.len(),
        recent.join("; ")
    )
}

/// The lines appended to a partial reply that is being saved.
pub(super) fn failure_note(error: &str, steps: &[Value]) -> String {
    let error: String = error.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(500).collect();
    format!("**The turn stopped early:** {error}{}", completed_summary(steps))
}

/// Decides what a failed turn returns. With real work behind it the error becomes a
/// closing note on the reply (also returned, for streaming); otherwise it stays an error.
pub(super) fn keep_partial_work(reply: &mut String, steps: &[Value], error: String) -> Result<String, String> {
    if !did_real_work(reply, steps) {
        return Err(error);
    }
    let gap = if reply.is_empty() { "" } else { "\n\n" };
    let note = format!("{gap}{}", failure_note(&error, steps));
    reply.push_str(&note);
    Ok(note)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(kind: &str, i: usize) -> Vec<Value> {
        let big = "x".repeat(4_000);
        let id = format!("c{i}");
        match kind {
            "openai" => vec![
                json!({ "role": "assistant", "content": null, "tool_calls": [{ "id": id, "type": "function", "function": { "name": "write_file", "arguments": json!({ "content": big }).to_string() } }] }),
                json!({ "role": "tool", "tool_call_id": id, "content": big }),
            ],
            "anthropic" => vec![
                json!({ "role": "assistant", "content": [{ "type": "tool_use", "id": id, "name": "write_file", "input": { "content": big } }] }),
                json!({ "role": "user", "content": [{ "type": "tool_result", "tool_use_id": id, "content": big }] }),
            ],
            _ => vec![
                json!({ "role": "model", "parts": [{ "functionCall": { "name": "write_file", "args": { "content": big } } }] }),
                json!({ "role": "user", "parts": [{ "functionResponse": { "name": "write_file", "response": { "ok": true, "out": big } } }] }),
            ],
        }
    }

    #[test]
    fn older_rounds_shrink_and_recent_ones_and_pairing_survive() {
        for kind in ["openai", "anthropic", "gemini"] {
            let mut msgs = vec![json!({ "role": "user", "content": "go" })];
            (0..5).for_each(|i| msgs.extend(round(kind, i)));
            let original = msgs.clone();
            assert!(trim_for_overflow(&mut msgs).is_some(), "{kind}");
            assert_eq!(msgs.len(), original.len());
            assert_eq!(msgs[7..], original[7..], "{kind}: the last two rounds are whole");
            assert!(msgs[1].to_string().len() < 700 && msgs[2].to_string().len() < 700, "{kind}");
            assert_eq!(msgs[1]["role"], original[1]["role"]);
            if kind == "openai" {
                assert_eq!(msgs[2]["tool_call_id"], "c0");
                let args = msgs[1]["tool_calls"][0]["function"]["arguments"].as_str().unwrap();
                assert!(serde_json::from_str::<Value>(args).is_ok());
            }
        }
    }

    #[test]
    fn a_lone_old_round_is_trimmed_and_nothing_to_trim_says_so() {
        let mut msgs = vec![json!({ "role": "user", "content": "go" })];
        msgs.extend(round("openai", 0));
        assert!(trim_for_overflow(&mut msgs).is_none(), "the latest round is never trimmed");
        msgs.extend(round("openai", 1));
        assert!(trim_for_overflow(&mut msgs).is_some());
        assert!(trim_for_overflow(&mut msgs).is_none());
    }

    #[test]
    fn notices_and_thoughts_are_not_work() {
        let idle = [
            notice_step("Rate limited, retrying", ""),
            json!({ "id": "step-thought-1", "kind": "thought" }),
            json!({ "id": "step-compact-1", "kind": "tool" }),
        ];
        assert!(!did_real_work("  ", &idle));
        assert!(did_real_work("partial", &idle));
        let ran = [json!({ "id": "step-1", "kind": "tool", "label": "Read file", "detail": "a.rs" })];
        assert!(did_real_work("", &ran));
        assert!(failure_note("boom", &ran).contains("Read file (a.rs)"));
    }
}
