use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

const SYNTHETIC_TOOL_ERR_JSON: &str =
    r#"{"ok":false,"error":"Tool result unavailable (interrupted or missing from transcript).","synthetic":true}"#;
const SYNTHETIC_TOOL_ERR_TEXT: &str =
    "Tool result unavailable (interrupted or missing from transcript).";

/// Repairs malformed or interrupted transcripts across `gemini`, `anthropic`, and OpenAI-compatible formats.
pub(crate) fn repair_transcript(msgs: &[Value], provider_kind: &str) -> Vec<Value> {
    match provider_kind.trim().to_ascii_lowercase().as_str() {
        "gemini" => repair_gemini_transcript(msgs),
        "anthropic" => repair_anthropic_transcript(msgs),
        _ => repair_openai_transcript(msgs),
    }
}

/// Returns `true` when an empty assistant response (no visible text, no tool calls) is retryable.
#[allow(dead_code)]
pub(crate) fn is_empty_response_retryable(
    reply: &str,
    tool_call_count: usize,
    stop_reason: Option<&str>,
) -> bool {
    if tool_call_count > 0 || !reply.trim().is_empty() {
        return false;
    }
    let reason = stop_reason.unwrap_or("").trim().to_ascii_lowercase();
    !matches!(
        reason.as_str(),
        "safety" | "image_safety" | "recitation" | "content_filter" | "prohibited_content"
            | "spii" | "blocklist" | "refusal" | "max_tokens" | "length"
    )
}

/// Returns `true` when an HTTP status and error message indicate context-window / payload overflow.
pub(crate) fn should_recover_overflow(status: u16, error_msg: &str) -> bool {
    if status == 413 {
        return true;
    }
    if matches!(status, 401 | 403 | 404 | 408 | 429 | 502 | 503 | 504) {
        return false;
    }
    let lo = error_msg.to_ascii_lowercase();
    const STRONG_PHRASES: &[&str] = &[
        "context length", "context_length_exceeded", "context window", "maximum context",
        "max context", "max_model_len", "prompt is too long", "input is too long",
        "too many tokens", "exceeds the maximum number of tokens", "exceeds maximum input",
        "exceeds the model's maximum", "input token count exceeds", "request too large",
        "payload too large", "reduce the length of the messages", "reduce your prompt", "exceed context limit",
    ];
    if STRONG_PHRASES.iter().any(|p| lo.contains(p)) {
        return true;
    }
    let is_rate_or_billing = lo.contains("rate limit")
        || lo.contains("tokens per minute")
        || lo.contains("requests per minute")
        || lo.contains("quota")
        || lo.contains("billing");
    if is_rate_or_billing {
        return false;
    }
    lo.contains("token limit")
        || (lo.contains("prompt_tokens") && (lo.contains("exceed") || lo.contains("limit")))
}

pub(super) fn apply_hygiene_and_repair(msgs: &[Value], kind: &str) -> Vec<Value> {
    let pruned = super::context_hygiene::prune_stale_tool_outputs(msgs, 12, 8_000);
    let budgeted = super::context_hygiene::budget_vision_history(&pruned, 6);
    repair_transcript(&budgeted, kind)
}

pub(super) fn prepare_initial_msgs(msgs: &[Value], kind: &str, has_images: bool) -> Vec<Value> {
    let trailing_empty_user = if has_images {
        msgs.last().filter(|m| {
            m.get("role").and_then(|v| v.as_str()) == Some("user")
                && m.get("content").and_then(|v| v.as_str()).map(|s| s.trim().is_empty()).unwrap_or(false)
        }).cloned()
    } else { None };
    let mut repaired = apply_hygiene_and_repair(msgs, kind);
    if let Some(empty_user) = trailing_empty_user {
        if repaired.last().and_then(|m| m.get("role").and_then(|v| v.as_str())) != Some("user") {
            repaired.push(empty_user);
        }
    }
    repaired
}

// ---------------------------------------------------------------------------
// OpenAI-compatible repair
// ---------------------------------------------------------------------------

fn is_non_empty_text_or_media_content(content: Option<&Value>) -> bool {
    match content {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.trim().is_empty(),
        Some(Value::Array(arr)) => arr.iter().any(|item| {
            let Some(obj) = item.as_object() else {
                return false;
            };
            let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if ty == "text" {
                obj.get("text")
                    .and_then(|v| v.as_str())
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
            } else {
                !ty.is_empty()
            }
        }),
        Some(_) => true,
    }
}

fn plain_text_content(msg: &Value) -> Option<&str> {
    if msg.get("tool_calls").and_then(|v| v.as_array()).map(|a| !a.is_empty()).unwrap_or(false) {
        return None;
    }
    msg.get("content").and_then(|v| v.as_str())
}

fn valid_openai_tool_calls(msg: &Value) -> Vec<Value> {
    let Some(arr) = msg.get("tool_calls").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for tc in arr {
        let Some(id) = tc.get("id").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let fname = tc
            .pointer("/function/name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if fname.is_empty() {
            continue;
        }
        if seen.insert(id.to_string()) {
            out.push(tc.clone());
        }
    }
    out
}

fn flush_openai_pending(
    pending_ids: &mut Vec<String>,
    buffered: &mut HashMap<String, Value>,
    out: &mut Vec<Value>,
) {
    for id in pending_ids.drain(..) {
        if let Some(tool_msg) = buffered.remove(&id) {
            out.push(tool_msg);
        } else {
            out.push(json!({
                "role": "tool",
                "tool_call_id": id,
                "content": SYNTHETIC_TOOL_ERR_JSON
            }));
        }
    }
    buffered.clear();
}

fn merge_openai_same_role(prev: &mut Value, next_role: &str, next_msg: &Value) -> bool {
    let prev_role = prev.get("role").and_then(|v| v.as_str()).unwrap_or("");
    if prev_role != next_role || next_role == "tool" {
        return false;
    }
    if !matches!(next_role, "user" | "assistant" | "system" | "developer") {
        return false;
    }
    let Some(next_text) = plain_text_content(next_msg) else {
        return false;
    };
    if plain_text_content(prev).is_none() {
        return false;
    }
    if let Some(prev_obj) = prev.as_object_mut() {
        let existing = prev_obj.get("content").and_then(|v| v.as_str()).unwrap_or("");
        let merged = if existing.is_empty() {
            next_text.to_string()
        } else if next_text.is_empty() {
            existing.to_string()
        } else {
            format!("{existing}\n\n{next_text}")
        };
        prev_obj.insert("content".into(), Value::String(merged));

        if let Some(next_reason) = next_msg
            .get("reasoning_content")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            let prev_reason = prev_obj
                .get("reasoning_content")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let merged_reason = if prev_reason.is_empty() {
                next_reason.to_string()
            } else {
                format!("{prev_reason}\n\n{next_reason}")
            };
            prev_obj.insert("reasoning_content".into(), Value::String(merged_reason));
        }
        return true;
    }
    false
}

fn repair_openai_transcript(msgs: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::with_capacity(msgs.len());
    let mut pending_ids: Vec<String> = Vec::new();
    let mut buffered: HashMap<String, Value> = HashMap::new();

    for raw in msgs {
        let Some(obj) = raw.as_object() else {
            continue;
        };
        let role = obj
            .get("role")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        if role.is_empty() {
            continue;
        }

        if role == "tool" {
            let call_id = obj
                .get("tool_call_id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            if call_id.is_empty() || pending_ids.is_empty() {
                continue;
            }
            if !pending_ids.iter().any(|id| id.as_str() == call_id)
                || buffered.contains_key(call_id)
            {
                continue;
            }
            let mut normalized = obj.clone();
            normalized.insert("role".into(), json!("tool"));
            normalized.insert("tool_call_id".into(), json!(call_id));
            match normalized.get("content") {
                None | Some(Value::Null) => {
                    normalized.insert("content".into(), json!(""));
                }
                Some(Value::String(_)) => {}
                Some(other) => {
                    normalized.insert("content".into(), json!(other.to_string()));
                }
            }
            buffered.insert(call_id.to_string(), Value::Object(normalized));
            if buffered.len() == pending_ids.len() {
                flush_openai_pending(&mut pending_ids, &mut buffered, &mut out);
            }
            continue;
        }

        if !pending_ids.is_empty() {
            flush_openai_pending(&mut pending_ids, &mut buffered, &mut out);
        }

        if role == "assistant" {
            let valid_tcs = valid_openai_tool_calls(raw);
            let has_content = is_non_empty_text_or_media_content(obj.get("content"));
            if !valid_tcs.is_empty() {
                let mut normalized = obj.clone();
                normalized.insert("role".into(), json!("assistant"));
                for tc in &valid_tcs {
                    if let Some(id) = tc.get("id").and_then(|v| v.as_str()).map(str::trim) {
                        pending_ids.push(id.to_string());
                    }
                }
                normalized.insert("tool_calls".into(), Value::Array(valid_tcs));
                if !has_content {
                    normalized.insert("content".into(), Value::Null);
                }
                out.push(Value::Object(normalized));
                continue;
            }
            if !has_content {
                continue;
            }
            let mut normalized = obj.clone();
            normalized.insert("role".into(), json!("assistant"));
            normalized.remove("tool_calls");
            let msg_val = Value::Object(normalized);
            if let Some(prev) = out.last_mut() {
                if merge_openai_same_role(prev, "assistant", &msg_val) {
                    continue;
                }
            }
            out.push(msg_val);
            continue;
        }

        if matches!(role.as_str(), "user" | "system" | "developer") {
            if !is_non_empty_text_or_media_content(obj.get("content")) {
                continue;
            }
            let mut normalized = obj.clone();
            normalized.insert("role".into(), json!(role));
            let msg_val = Value::Object(normalized);
            if let Some(prev) = out.last_mut() {
                if merge_openai_same_role(prev, &role, &msg_val) {
                    continue;
                }
            }
            out.push(msg_val);
        }
    }

    if !pending_ids.is_empty() {
        flush_openai_pending(&mut pending_ids, &mut buffered, &mut out);
    }

    out
}

// ---------------------------------------------------------------------------
// Anthropic repair
// ---------------------------------------------------------------------------

fn anthropic_content_to_blocks(content: Option<&Value>) -> Vec<Value> {
    match content {
        Some(Value::String(s)) => {
            if s.trim().is_empty() {
                Vec::new()
            } else {
                vec![json!({ "type": "text", "text": s })]
            }
        }
        Some(Value::Array(arr)) => arr.clone(),
        _ => Vec::new(),
    }
}

fn is_valid_anthropic_block(block: &Value) -> bool {
    let Some(obj) = block.as_object() else {
        return false;
    };
    let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match ty {
        "text" => obj
            .get("text")
            .and_then(|v| v.as_str())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false),
        "tool_use" => {
            let id_ok = obj
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
            let name_ok = obj
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
            id_ok && name_ok
        }
        "tool_result" => obj
            .get("tool_use_id")
            .and_then(|v| v.as_str())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false),
        "" => false,
        _ => true,
    }
}

fn make_anthropic_stub(tool_use_id: &str) -> Value {
    json!({
        "type": "tool_result",
        "tool_use_id": tool_use_id,
        "is_error": true,
        "content": SYNTHETIC_TOOL_ERR_TEXT
    })
}

fn push_anthropic_merged_blocks(out: &mut Vec<Value>, role: &str, blocks: Vec<Value>) {
    if blocks.is_empty() {
        return;
    }
    if let Some(prev) = out.last_mut() {
        let prev_role = prev.get("role").and_then(|v| v.as_str()).unwrap_or("");
        if prev_role == role && matches!(role, "user" | "assistant") {
            let prev_blocks = anthropic_content_to_blocks(prev.get("content"));
            let prev_has_tool_use = prev_blocks
                .iter()
                .any(|b| b.get("type").and_then(|v| v.as_str()) == Some("tool_use"));
            if !prev_has_tool_use && prev.is_object() {
                let mut combined = prev_blocks;
                combined.extend(blocks);
                if role == "user" {
                    // Anthropic requires tool_result blocks before text/image blocks.
                    let (results, mut others): (Vec<Value>, Vec<Value>) = combined
                        .into_iter()
                        .partition(|b| b.get("type").and_then(|v| v.as_str()) == Some("tool_result"));
                    let mut ordered = results;
                    ordered.append(&mut others);
                    combined = ordered;
                }
                if let Some(obj) = prev.as_object_mut() {
                    let all_text = combined
                        .iter()
                        .all(|b| b.get("type").and_then(|v| v.as_str()) == Some("text"));
                    if all_text {
                        let joined = combined
                            .iter()
                            .filter_map(|b| b.get("text").and_then(|v| v.as_str()))
                            .collect::<Vec<_>>()
                            .join("\n\n");
                        obj.insert("content".into(), Value::String(joined));
                    } else {
                        obj.insert("content".into(), Value::Array(combined));
                    }
                }
                return;
            }
        }
    }

    let content = if blocks.len() == 1
        && blocks[0].get("type").and_then(|v| v.as_str()) == Some("text")
    {
        Value::String(
            blocks[0]
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        )
    } else {
        Value::Array(blocks)
    };
    out.push(json!({ "role": role, "content": content }));
}

fn repair_anthropic_transcript(msgs: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::with_capacity(msgs.len());
    let mut pending_use_ids: Vec<String> = Vec::new();

    for raw in msgs {
        let Some(obj) = raw.as_object() else {
            continue;
        };
        let role = obj
            .get("role")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        if role.is_empty() || role == "tool" {
            // Standalone OpenAI-style `tool` messages are orphaned in Anthropic mode.
            continue;
        }
        if role == "system" {
            if is_non_empty_text_or_media_content(obj.get("content")) {
                if !pending_use_ids.is_empty() {
                    let stubs: Vec<Value> =
                        pending_use_ids.drain(..).map(|id| make_anthropic_stub(&id)).collect();
                    push_anthropic_merged_blocks(&mut out, "user", stubs);
                }
                let mut cloned = obj.clone();
                cloned.insert("role".into(), json!("system"));
                out.push(Value::Object(cloned));
            }
            continue;
        }

        let raw_blocks = anthropic_content_to_blocks(obj.get("content"));
        let valid_blocks: Vec<Value> = raw_blocks
            .into_iter()
            .filter(is_valid_anthropic_block)
            .collect();

        if role == "assistant" {
            if !pending_use_ids.is_empty() {
                let stubs: Vec<Value> =
                    pending_use_ids.drain(..).map(|id| make_anthropic_stub(&id)).collect();
                push_anthropic_merged_blocks(&mut out, "user", stubs);
            }
            let mut seen_use = HashSet::new();
            let mut cleaned = Vec::new();
            for b in valid_blocks {
                match b.get("type").and_then(|v| v.as_str()) {
                    Some("tool_result") => continue, // tool_result is illegal in assistant role
                    Some("tool_use") => {
                        let id = b
                            .get("id")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .unwrap_or("")
                            .to_string();
                        if !id.is_empty() && seen_use.insert(id.clone()) {
                            pending_use_ids.push(id);
                            cleaned.push(b);
                        }
                    }
                    _ => cleaned.push(b),
                }
            }
            push_anthropic_merged_blocks(&mut out, "assistant", cleaned);
            continue;
        }

        if role == "user" {
            let mut matched: HashMap<String, Value> = HashMap::new();
            let mut other_blocks: Vec<Value> = Vec::new();
            for b in valid_blocks {
                match b.get("type").and_then(|v| v.as_str()) {
                    Some("tool_use") => continue, // tool_use is illegal in user role
                    Some("tool_result") => {
                        let id = b
                            .get("tool_use_id")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .unwrap_or("")
                            .to_string();
                        if pending_use_ids.iter().any(|p| p == &id) && !matched.contains_key(&id) {
                            matched.insert(id, b);
                        }
                    }
                    _ => other_blocks.push(b),
                }
            }

            let mut final_blocks: Vec<Value> = Vec::new();
            if !pending_use_ids.is_empty() {
                for id in pending_use_ids.drain(..) {
                    if let Some(res_block) = matched.remove(&id) {
                        final_blocks.push(res_block);
                    } else {
                        final_blocks.push(make_anthropic_stub(&id));
                    }
                }
            }
            final_blocks.extend(other_blocks);
            push_anthropic_merged_blocks(&mut out, "user", final_blocks);
        }
    }

    if !pending_use_ids.is_empty() {
        let stubs: Vec<Value> =
            pending_use_ids.drain(..).map(|id| make_anthropic_stub(&id)).collect();
        push_anthropic_merged_blocks(&mut out, "user", stubs);
    }

    out
}

// ---------------------------------------------------------------------------
// Gemini repair
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct PendingGeminiCall {
    name: String,
    id: Option<String>,
}

fn is_valid_gemini_part(part: &Value) -> bool {
    let Some(obj) = part.as_object() else {
        return false;
    };
    if let Some(txt) = obj.get("text").and_then(|v| v.as_str()) {
        return !txt.trim().is_empty();
    }
    if let Some(fc) = obj.get("functionCall").and_then(|v| v.as_object()) {
        return fc
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
    }
    if let Some(fr) = obj.get("functionResponse").and_then(|v| v.as_object()) {
        return fr
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
    }
    obj.contains_key("inlineData") || obj.contains_key("inline_data") || obj.contains_key("fileData")
}

fn make_gemini_stub_part(call: &PendingGeminiCall) -> Value {
    let mut fr = serde_json::Map::new();
    fr.insert("name".into(), json!(call.name));
    if let Some(id) = &call.id {
        fr.insert("id".into(), json!(id));
    }
    fr.insert(
        "response".into(),
        json!({
            "ok": false,
            "error": SYNTHETIC_TOOL_ERR_TEXT,
            "synthetic": true
        }),
    );
    json!({ "functionResponse": Value::Object(fr) })
}

fn push_gemini_parts_msg(out: &mut Vec<Value>, role: &str, parts: Vec<Value>) {
    if parts.is_empty() {
        return;
    }
    if let Some(prev) = out.last_mut() {
        let prev_role = prev.get("role").and_then(|v| v.as_str()).unwrap_or("");
        if prev_role == role {
            if let Some(prev_parts) = prev.get_mut("parts").and_then(|v| v.as_array_mut()) {
                let prev_has_fc = prev_parts.iter().any(|p| p.get("functionCall").is_some());
                if !prev_has_fc {
                    prev_parts.extend(parts);
                    return;
                }
            }
        }
    }
    out.push(json!({ "role": role, "parts": parts }));
}

fn repair_gemini_transcript(msgs: &[Value]) -> Vec<Value> {
    let has_parts_format = msgs.iter().any(|m| m.get("parts").and_then(|v| v.as_array()).is_some());
    if !has_parts_format {
        // Pre-conversion `{ role, content }` messages: clean empty frames & merge consecutive text.
        return repair_openai_transcript(msgs);
    }

    let mut out: Vec<Value> = Vec::with_capacity(msgs.len());
    let mut pending_calls: Vec<PendingGeminiCall> = Vec::new();

    for raw in msgs {
        let Some(obj) = raw.as_object() else {
            continue;
        };
        let role_raw = obj
            .get("role")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        let role = match role_raw.as_str() {
            "model" | "assistant" => "model",
            "user" | "function" => "user",
            _ => continue,
        };

        let raw_parts: Vec<Value> = if let Some(arr) = obj.get("parts").and_then(|v| v.as_array()) {
            arr.clone()
        } else if let Some(s) = obj.get("content").and_then(|v| v.as_str()) {
            if s.trim().is_empty() {
                Vec::new()
            } else {
                vec![json!({ "text": s })]
            }
        } else {
            Vec::new()
        };

        let valid_parts: Vec<Value> = raw_parts.into_iter().filter(is_valid_gemini_part).collect();

        if role == "model" {
            if !pending_calls.is_empty() {
                let stubs: Vec<Value> = pending_calls.drain(..).map(|c| make_gemini_stub_part(&c)).collect();
                push_gemini_parts_msg(&mut out, "user", stubs);
            }
            let mut cleaned = Vec::new();
            for p in valid_parts {
                if p.get("functionResponse").is_some() {
                    continue; // functionResponse is illegal on model role
                }
                if let Some(fc) = p.get("functionCall").and_then(|v| v.as_object()) {
                    let name = fc
                        .get("name")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .unwrap_or("")
                        .to_string();
                    let id = fc
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string);
                    if !name.is_empty() {
                        pending_calls.push(PendingGeminiCall { name, id });
                        cleaned.push(p);
                    }
                } else {
                    cleaned.push(p);
                }
            }
            push_gemini_parts_msg(&mut out, "model", cleaned);
            continue;
        }

        // role == "user"
        let mut matched: HashMap<usize, Value> = HashMap::new();
        let mut other_parts: Vec<Value> = Vec::new();

        for p in valid_parts {
            if p.get("functionCall").is_some() {
                continue; // functionCall is illegal on user role
            }
            if let Some(fr) = p.get("functionResponse").and_then(|v| v.as_object()) {
                let fr_name = fr.get("name").and_then(|v| v.as_str()).map(str::trim).unwrap_or("");
                let fr_id = fr
                    .get("id")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());

                let match_idx = pending_calls.iter().enumerate().position(|(idx, pc)| {
                    if matched.contains_key(&idx) {
                        return false;
                    }
                    if let (Some(pid), Some(fid)) = (&pc.id, fr_id) {
                        pid == fid
                    } else {
                        pc.name == fr_name
                    }
                });

                if let Some(idx) = match_idx {
                    matched.insert(idx, p);
                }
                // Unmatched functionResponse is dropped (orphaned).
            } else {
                other_parts.push(p);
            }
        }

        let mut final_parts = Vec::new();
        if !pending_calls.is_empty() {
            for (idx, call) in pending_calls.drain(..).enumerate() {
                if let Some(fr_part) = matched.remove(&idx) {
                    final_parts.push(fr_part);
                } else {
                    final_parts.push(make_gemini_stub_part(&call));
                }
            }
        }
        final_parts.extend(other_parts);
        push_gemini_parts_msg(&mut out, "user", final_parts);
    }

    if !pending_calls.is_empty() {
        let stubs: Vec<Value> = pending_calls.drain(..).map(|c| make_gemini_stub_part(&c)).collect();
        push_gemini_parts_msg(&mut out, "user", stubs);
    }

    out
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openai_drops_orphaned_tool_and_empty_frames() {
        let msgs = vec![
            json!({ "role": "tool", "tool_call_id": "orphan_1", "content": "nope" }),
            json!({ "role": "user", "content": "   " }),
            json!({ "role": "assistant", "content": null }),
            json!({ "role": "user", "content": "Hello" }),
            json!({ "role": "user", "content": "World" }),
        ];
        let repaired = repair_transcript(&msgs, "openai");
        assert_eq!(repaired.len(), 1);
        assert_eq!(repaired[0]["role"], "user");
        assert_eq!(repaired[0]["content"], "Hello\n\nWorld");
    }

    #[test]
    fn openai_inserts_stub_for_missing_tool_response() {
        let msgs = vec![
            json!({ "role": "user", "content": "Read files" }),
            json!({
                "role": "assistant",
                "content": null,
                "tool_calls": [
                    { "id": "call_1", "type": "function", "function": { "name": "read_file", "arguments": "{}" } },
                    { "id": "call_2", "type": "function", "function": { "name": "list_files", "arguments": "{}" } }
                ]
            }),
            json!({ "role": "tool", "tool_call_id": "call_1", "content": "file-data" }),
            json!({ "role": "user", "content": "Next question" }),
            json!({ "role": "tool", "tool_call_id": "call_2", "content": "too-late" }),
        ];
        let repaired = repair_transcript(&msgs, "openai");
        assert_eq!(repaired.len(), 5);
        assert_eq!(repaired[2]["role"], "tool");
        assert_eq!(repaired[2]["tool_call_id"], "call_1");
        assert_eq!(repaired[2]["content"], "file-data");
        assert_eq!(repaired[3]["role"], "tool");
        assert_eq!(repaired[3]["tool_call_id"], "call_2");
        assert!(repaired[3]["content"].as_str().unwrap().contains("\"synthetic\":true"));
        assert_eq!(repaired[4]["role"], "user");
        assert_eq!(repaired[4]["content"], "Next question");
    }

    #[test]
    fn openai_inserts_stub_at_end_of_transcript() {
        let msgs = vec![json!({
            "role": "assistant",
            "content": null,
            "tool_calls": [
                { "id": "c1", "type": "function", "function": { "name": "glob_files", "arguments": "{}" } }
            ]
        })];
        let repaired = repair_transcript(&msgs, "openrouter");
        assert_eq!(repaired.len(), 2);
        assert_eq!(repaired[1]["role"], "tool");
        assert_eq!(repaired[1]["tool_call_id"], "c1");
    }

    #[test]
    fn anthropic_drops_orphaned_tool_result_and_orders_matched_first() {
        let msgs = vec![
            json!({
                "role": "user",
                "content": [
                    { "type": "tool_result", "tool_use_id": "ghost", "content": "bad" },
                    { "type": "text", "text": "Start" }
                ]
            }),
            json!({
                "role": "assistant",
                "content": [
                    { "type": "tool_use", "id": "u1", "name": "read_file", "input": {} },
                    { "type": "tool_use", "id": "u2", "name": "search", "input": {} }
                ]
            }),
            json!({
                "role": "user",
                "content": [
                    { "type": "text", "text": "Also note this" },
                    { "type": "tool_result", "tool_use_id": "u1", "content": "ok" }
                ]
            }),
        ];
        let repaired = repair_transcript(&msgs, "anthropic");
        assert_eq!(repaired.len(), 3);
        assert_eq!(repaired[0]["content"], "Start");
        let u_blocks = repaired[2]["content"].as_array().unwrap();
        assert_eq!(u_blocks.len(), 3);
        assert_eq!(u_blocks[0]["type"], "tool_result");
        assert_eq!(u_blocks[0]["tool_use_id"], "u1");
        assert_eq!(u_blocks[1]["type"], "tool_result");
        assert_eq!(u_blocks[1]["tool_use_id"], "u2");
        assert_eq!(u_blocks[1]["is_error"], true);
        assert_eq!(u_blocks[2]["type"], "text");
    }

    #[test]
    fn anthropic_merges_consecutive_text_and_stubs_missing_user_turn() {
        let msgs = vec![
            json!({ "role": "user", "content": "First" }),
            json!({ "role": "user", "content": "Second" }),
            json!({
                "role": "assistant",
                "content": [
                    { "type": "tool_use", "id": "u9", "name": "run", "input": {} }
                ]
            }),
            json!({ "role": "assistant", "content": "Resumed" }),
        ];
        let repaired = repair_transcript(&msgs, "anthropic");
        assert_eq!(repaired.len(), 4);
        assert_eq!(repaired[0]["content"], "First\n\nSecond");
        assert_eq!(repaired[1]["role"], "assistant");
        assert_eq!(repaired[2]["role"], "user");
        assert_eq!(repaired[2]["content"][0]["tool_use_id"], "u9");
        assert_eq!(repaired[3]["role"], "assistant");
        assert_eq!(repaired[3]["content"], "Resumed");
    }

    #[test]
    fn gemini_pairs_function_calls_and_drops_orphans() {
        let msgs = vec![
            json!({
                "role": "user",
                "parts": [
                    { "functionResponse": { "name": "orphan", "response": { "ok": true } } },
                    { "text": "Hi" }
                ]
            }),
            json!({
                "role": "model",
                "parts": [
                    { "functionCall": { "name": "read_file", "args": { "path": "a.rs" } } },
                    { "functionCall": { "name": "list_files", "args": {} } }
                ]
            }),
            json!({
                "role": "user",
                "parts": [
                    { "functionResponse": { "name": "read_file", "response": { "ok": true } } }
                ]
            }),
        ];
        let repaired = repair_transcript(&msgs, "gemini");
        assert_eq!(repaired.len(), 3);
        assert_eq!(repaired[0]["parts"].as_array().unwrap().len(), 1);
        assert_eq!(repaired[0]["parts"][0]["text"], "Hi");
        let resp_parts = repaired[2]["parts"].as_array().unwrap();
        assert_eq!(resp_parts.len(), 2);
        assert_eq!(resp_parts[0]["functionResponse"]["name"], "read_file");
        assert_eq!(resp_parts[1]["functionResponse"]["name"], "list_files");
        assert_eq!(resp_parts[1]["functionResponse"]["response"]["synthetic"], true);
    }

    #[test]
    fn gemini_matches_by_call_id_when_present() {
        let msgs = vec![
            json!({
                "role": "model",
                "parts": [
                    { "functionCall": { "id": "fc1", "name": "read_file", "args": {} } },
                    { "functionCall": { "id": "fc2", "name": "read_file", "args": {} } }
                ]
            }),
            json!({
                "role": "user",
                "parts": [
                    { "functionResponse": { "id": "fc2", "name": "read_file", "response": { "v": 2 } } }
                ]
            }),
        ];
        let repaired = repair_transcript(&msgs, "gemini");
        let resp_parts = repaired[1]["parts"].as_array().unwrap();
        assert_eq!(resp_parts.len(), 2);
        assert_eq!(resp_parts[0]["functionResponse"]["id"], "fc1");
        assert_eq!(resp_parts[0]["functionResponse"]["response"]["synthetic"], true);
        assert_eq!(resp_parts[1]["functionResponse"]["id"], "fc2");
        assert_eq!(resp_parts[1]["functionResponse"]["response"]["v"], 2);
    }

    #[test]
    fn gemini_pre_conversion_content_format_works() {
        let msgs = vec![
            json!({ "role": "user", "content": "One" }),
            json!({ "role": "user", "content": "Two" }),
            json!({ "role": "assistant", "content": "  " }),
        ];
        let repaired = repair_transcript(&msgs, "gemini");
        assert_eq!(repaired.len(), 1);
        assert_eq!(repaired[0]["content"], "One\n\nTwo");

        let legacy = vec![
            json!({ "role": "model", "parts": [{ "functionCall": { "name": "ping", "args": {} } }] }),
            json!({ "role": "function", "parts": [{ "functionResponse": { "name": "ping", "response": { "ok": true } } }] }),
        ];
        let r2 = repair_transcript(&legacy, "gemini");
        assert_eq!(r2.len(), 2);
        assert_eq!(r2[1]["role"], "user");
        assert_eq!(r2[1]["parts"][0]["functionResponse"]["response"]["ok"], true);
    }

    #[test]
    fn empty_response_retryable_classification() {
        assert!(is_empty_response_retryable("", 0, None));
        assert!(is_empty_response_retryable("   \n", 0, Some("stop")));
        assert!(is_empty_response_retryable("", 0, Some("end_turn")));
        assert!(!is_empty_response_retryable("hi", 0, Some("stop")));
        assert!(!is_empty_response_retryable("", 1, Some("tool_use")));
        assert!(!is_empty_response_retryable("", 0, Some("SAFETY")));
        assert!(!is_empty_response_retryable("", 0, Some("content_filter")));
        assert!(!is_empty_response_retryable("", 0, Some("max_tokens")));
        assert!(!is_empty_response_retryable("", 0, Some("length")));
        assert!(!is_empty_response_retryable("", 0, Some("refusal")));
    }

    #[test]
    fn overflow_recovery_classification() {
        assert!(should_recover_overflow(413, "anything"));
        assert!(should_recover_overflow(400, "maximum context length exceeded"));
        assert!(should_recover_overflow(400, "prompt is too long: 210000 tokens"));
        assert!(should_recover_overflow(422, "input token count exceeds maximum"));
        assert!(should_recover_overflow(400, "error: context_length_exceeded"));
        assert!(!should_recover_overflow(429, "rate limit exceeded: tokens per minute"));
        assert!(!should_recover_overflow(400, "rate limit token limit reached"));
        assert!(!should_recover_overflow(401, "invalid api key"));
        assert!(!should_recover_overflow(404, "model not found"));
        assert!(!should_recover_overflow(503, "service unavailable"));
        assert!(!should_recover_overflow(400, "invalid JSON syntax"));
    }
}
