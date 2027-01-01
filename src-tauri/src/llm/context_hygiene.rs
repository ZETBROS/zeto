use serde_json::{json, Value};

// ---------------------------------------------------------------------------
// 1. Stale tool output pruning
// ---------------------------------------------------------------------------

fn head_tail_trim(text: &str, max_chars: usize) -> String {
    let total = text.chars().count();
    if total <= max_chars {
        return text.to_string();
    }
    let marker_upper = format!(
        "\n\n[... pruned {total} chars of stale tool output (original: {total} chars) ...]\n\n"
    );
    let marker_len = marker_upper.chars().count();
    if max_chars <= marker_len {
        let compact = format!("[... pruned {total} chars ...]");
        return if compact.chars().count() < total { compact } else { text.to_string() };
    }
    let budget = max_chars - marker_len;
    let head_len = (budget * 70) / 100;
    let tail_len = budget - head_len;
    let omitted = total.saturating_sub(head_len + tail_len);
    if omitted == 0 {
        return text.to_string();
    }
    let head: String = text.chars().take(head_len).collect();
    let tail: String = text.chars().rev().take(tail_len).collect::<Vec<_>>().into_iter().rev().collect();
    let candidate = format!(
        "{head}\n\n[... pruned {omitted} chars of stale tool output (original: {total} chars) ...]\n\n{tail}"
    );
    if candidate.chars().count() < total && candidate.chars().count() <= max_chars {
        candidate
    } else {
        text.to_string()
    }
}

pub(super) fn prune_single_message(msg: &Value, max_old_chars: usize) -> Value {
    let Some(obj) = msg.as_object() else {
        return msg.clone();
    };
    let role = obj
        .get("role")
        .and_then(|v| v.as_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    // OpenAI-style `role: "tool"`
    if role == "tool" {
        if let Some(s) = obj.get("content").and_then(|v| v.as_str()) {
            if s.chars().count() > max_old_chars {
                let mut cloned = obj.clone();
                cloned.insert("content".into(), Value::String(head_tail_trim(s, max_old_chars)));
                return Value::Object(cloned);
            }
        }
        return msg.clone();
    }

    let mut cloned = obj.clone();
    let mut changed = false;

    // Anthropic-style `tool_result` blocks inside `user.content`
    if role == "user" {
        if let Some(Value::Array(blocks)) = cloned.get_mut("content") {
            for block in blocks.iter_mut() {
                let Some(bobj) = block.as_object_mut() else {
                    continue;
                };
                if bobj.get("type").and_then(|v| v.as_str()) != Some("tool_result") {
                    continue;
                }
                match bobj.get_mut("content") {
                    Some(Value::String(s)) if s.chars().count() > max_old_chars => {
                        *s = head_tail_trim(s, max_old_chars);
                        changed = true;
                    }
                    Some(Value::Array(inner)) => {
                        for sub in inner.iter_mut() {
                            if let Some(sobj) = sub.as_object_mut() {
                                if sobj.get("type").and_then(|v| v.as_str()) == Some("text") {
                                    if let Some(t) = sobj.get("text").and_then(|v| v.as_str()) {
                                        if t.chars().count() > max_old_chars {
                                            let trimmed = head_tail_trim(t, max_old_chars);
                                            sobj.insert("text".into(), Value::String(trimmed));
                                            changed = true;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        // Gemini-style `functionResponse` inside `user.parts`
        if let Some(Value::Array(parts)) = cloned.get_mut("parts") {
            for part in parts.iter_mut() {
                let Some(fr) = part.get_mut("functionResponse").and_then(|v| v.as_object_mut())
                else {
                    continue;
                };
                let Some(resp_val) = fr.get("response") else {
                    continue;
                };
                let serialized = resp_val.to_string();
                let orig_chars = serialized.chars().count();
                if orig_chars > max_old_chars {
                    let preview = head_tail_trim(&serialized, max_old_chars);
                    let ok_flag = resp_val.get("ok").and_then(|v| v.as_bool());
                    let mut compact = serde_json::Map::new();
                    if let Some(ok) = ok_flag {
                        compact.insert("ok".into(), json!(ok));
                    }
                    compact.insert("pruned".into(), json!(true));
                    compact.insert("originalChars".into(), json!(orig_chars));
                    compact.insert("preview".into(), json!(preview));
                    fr.insert("response".into(), Value::Object(compact));
                    changed = true;
                }
            }
        }
    }

    if changed {
        Value::Object(cloned)
    } else {
        msg.clone()
    }
}

/// Proactively trims oversized tool outputs in older messages to a head+tail
/// summary placeholder while leaving the last `keep_recent_turns` messages
/// completely untouched.
pub(crate) fn prune_stale_tool_outputs(
    msgs: &[Value],
    keep_recent_turns: usize,
    max_old_chars: usize,
) -> Vec<Value> {
    if msgs.is_empty() || keep_recent_turns >= msgs.len() {
        return msgs.to_vec();
    }
    let cutoff = msgs.len() - keep_recent_turns;
    msgs.iter()
        .enumerate()
        .map(|(idx, m)| {
            if idx < cutoff {
                prune_single_message(m, max_old_chars)
            } else {
                m.clone()
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// 2. Vision history budgeting
// ---------------------------------------------------------------------------

fn parse_data_image_url(url: &str) -> Option<(String, usize)> {
    let trimmed = url.trim();
    let prefix = trimmed.get(..5)?;
    if trimmed.len() < 12 || !prefix.eq_ignore_ascii_case("data:") {
        return None;
    }
    let rest = trimmed.get(5..)?;
    let (meta, data) = rest.split_once(',')?;
    if !meta.to_ascii_lowercase().contains(";base64") {
        return None;
    }
    let mime = meta
        .split(';')
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("image");
    Some((mime.to_string(), data.len()))
}

fn image_placeholder_text(mime: &str, b64_len: usize) -> String {
    let approx_bytes = (b64_len * 3) / 4;
    let approx_kb = (approx_bytes + 512) / 1024;
    if approx_kb > 0 {
        format!("[Earlier image omitted to conserve context ({mime}, ~{approx_kb} KB)]")
    } else {
        format!("[Earlier image omitted to conserve context ({mime})]")
    }
}

fn inline_image_info_block(block: &Value) -> Option<(String, usize)> {
    let obj = block.as_object()?;
    match obj.get("type").and_then(|v| v.as_str()) {
        Some("image_url") => match obj.get("image_url") {
            Some(Value::String(s)) => parse_data_image_url(s),
            Some(Value::Object(iu)) => iu
                .get("url")
                .and_then(|v| v.as_str())
                .and_then(parse_data_image_url),
            _ => None,
        },
        Some("image") => {
            let src = obj.get("source")?.as_object()?;
            if src.get("type").and_then(|v| v.as_str()) != Some("base64") {
                return None;
            }
            let data = src.get("data").and_then(|v| v.as_str())?;
            let mime = src
                .get("media_type")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("image");
            Some((mime.to_string(), data.len()))
        }
        _ => None,
    }
}

fn inline_image_info_gemini_part(part: &Value) -> Option<(String, usize)> {
    let obj = part.as_object()?;
    let inline = obj
        .get("inlineData")
        .or_else(|| obj.get("inline_data"))
        .and_then(|v| v.as_object())?;
    let data = inline.get("data").and_then(|v| v.as_str())?;
    let mime = inline
        .get("mimeType")
        .or_else(|| inline.get("mime_type"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    if !mime.to_ascii_lowercase().starts_with("image/") {
        return None;
    }
    Some((mime.to_string(), data.len()))
}

fn count_inline_images_in_msg(msg: &Value) -> usize {
    let mut count = 0;
    if let Some(arr) = msg.get("content").and_then(|v| v.as_array()) {
        for block in arr {
            if inline_image_info_block(block).is_some() {
                count += 1;
            } else if block.get("type").and_then(|v| v.as_str()) == Some("tool_result") {
                if let Some(inner) = block.get("content").and_then(|v| v.as_array()) {
                    for sub in inner {
                        if inline_image_info_block(sub).is_some() {
                            count += 1;
                        }
                    }
                }
            }
        }
    }
    if let Some(parts) = msg.get("parts").and_then(|v| v.as_array()) {
        for part in parts {
            if inline_image_info_gemini_part(part).is_some() {
                count += 1;
            }
        }
    }
    count
}

pub(super) fn replace_inline_images_in_msg(msg: &Value, remaining_drops: &mut usize) -> Value {
    if *remaining_drops == 0 {
        return msg.clone();
    }
    let Some(obj) = msg.as_object() else {
        return msg.clone();
    };
    let mut cloned = obj.clone();
    let mut changed = false;

    if let Some(Value::Array(blocks)) = cloned.get_mut("content") {
        for block in blocks.iter_mut() {
            if *remaining_drops == 0 {
                break;
            }
            if let Some((mime, b64_len)) = inline_image_info_block(block) {
                *block = json!({ "type": "text", "text": image_placeholder_text(&mime, b64_len) });
                *remaining_drops -= 1;
                changed = true;
            } else if block.get("type").and_then(|v| v.as_str()) == Some("tool_result") {
                if let Some(Value::Array(inner)) = block.get_mut("content") {
                    for sub in inner.iter_mut() {
                        if *remaining_drops == 0 {
                            break;
                        }
                        if let Some((mime, b64_len)) = inline_image_info_block(sub) {
                            *sub = json!({ "type": "text", "text": image_placeholder_text(&mime, b64_len) });
                            *remaining_drops -= 1;
                            changed = true;
                        }
                    }
                }
            }
        }
    }

    if let Some(Value::Array(parts)) = cloned.get_mut("parts") {
        for part in parts.iter_mut() {
            if *remaining_drops == 0 {
                break;
            }
            if let Some((mime, b64_len)) = inline_image_info_gemini_part(part) {
                *part = json!({ "text": image_placeholder_text(&mime, b64_len) });
                *remaining_drops -= 1;
                changed = true;
            }
        }
    }

    if changed {
        Value::Object(cloned)
    } else {
        msg.clone()
    }
}

/// Caps the number of inline base64 images retained across the transcript
/// (`image_url` data URIs, Anthropic `image` blocks including inside
/// `tool_result`, and Gemini `inlineData` parts). The oldest images beyond
/// `max_inline_images` are replaced with concise text placeholders.
pub(crate) fn budget_vision_history(msgs: &[Value], max_inline_images: usize) -> Vec<Value> {
    let total: usize = msgs.iter().map(count_inline_images_in_msg).sum();
    let mut to_drop = total.saturating_sub(max_inline_images);
    if to_drop == 0 {
        return msgs.to_vec();
    }
    msgs.iter()
        .map(|m| replace_inline_images_in_msg(m, &mut to_drop))
        .collect()
}

// ---------------------------------------------------------------------------
// 3. Per-provider tool schema sanitization
// ---------------------------------------------------------------------------

const GEMINI_STRIPPED_KEYS: &[&str] = &[
    "$schema", "$id", "$defs", "$ref", "$comment", "definitions", "additionalProperties",
    "patternProperties", "propertyNames", "minProperties", "maxProperties", "unevaluatedProperties",
    "dependentRequired", "dependentSchemas", "exclusiveMinimum", "exclusiveMaximum", "default",
    "examples", "oneOf", "allOf", "not", "if", "then", "else",
];

fn is_null_schema(v: &Value) -> bool {
    v.get("type")
        .and_then(|t| t.as_str())
        .map(|s| s.eq_ignore_ascii_case("null"))
        .unwrap_or(false)
}

fn sanitize_schema_node(val: &Value, is_gemini: bool, is_root: bool) -> Value {
    match val {
        Value::Object(map) => {
            // Unwrap simple Gemini nullable unions: anyOf/oneOf: [T, { type: "null" }]
            if is_gemini {
                for union_key in ["anyOf", "oneOf"] {
                    if let Some(Value::Array(variants)) = map.get(union_key) {
                        let non_null: Vec<&Value> =
                            variants.iter().filter(|v| !is_null_schema(v)).collect();
                        let has_null = non_null.len() < variants.len();
                        if has_null && non_null.len() == 1 {
                            let mut unwrapped = sanitize_schema_node(non_null[0], true, is_root);
                            if let Some(uobj) = unwrapped.as_object_mut() {
                                uobj.insert("nullable".into(), json!(true));
                                if let Some(desc) = map.get("description") {
                                    uobj.entry("description").or_insert_with(|| desc.clone());
                                }
                            }
                            return unwrapped;
                        }
                    }
                }
            }

            let mut out = serde_json::Map::new();
            let mut const_val: Option<Value> = None;

            for (k, v) in map {
                if is_gemini {
                    if GEMINI_STRIPPED_KEYS.contains(&k.as_str()) {
                        continue;
                    }
                    if k == "const" {
                        const_val = Some(v.clone());
                        continue;
                    }
                    if k == "type" {
                        if let Some(arr) = v.as_array() {
                            let non_null: Vec<&str> = arr
                                .iter()
                                .filter_map(|t| t.as_str())
                                .filter(|s| !s.eq_ignore_ascii_case("null"))
                                .collect();
                            if let Some(first) = non_null.first() {
                                out.insert("type".into(), json!(first.to_ascii_lowercase()));
                                if non_null.len() < arr.len() {
                                    out.insert("nullable".into(), json!(true));
                                }
                                continue;
                            }
                        } else if let Some(s) = v.as_str() {
                            out.insert("type".into(), json!(s.to_ascii_lowercase()));
                            continue;
                        }
                    }
                } else if matches!(k.as_str(), "$schema" | "$comment") {
                    continue;
                }

                let sanitized_child = match k.as_str() {
                    "properties" => {
                        if let Some(props) = v.as_object() {
                            let mut pmap = serde_json::Map::new();
                            for (pk, pv) in props {
                                pmap.insert(pk.clone(), sanitize_schema_node(pv, is_gemini, false));
                            }
                            Value::Object(pmap)
                        } else {
                            Value::Object(serde_json::Map::new())
                        }
                    }
                    "items" | "additionalProperties" => sanitize_schema_node(v, is_gemini, false),
                    "anyOf" | "oneOf" | "allOf" => {
                        if let Some(arr) = v.as_array() {
                            Value::Array(
                                arr.iter()
                                    .map(|item| sanitize_schema_node(item, is_gemini, false))
                                    .collect(),
                            )
                        } else {
                            v.clone()
                        }
                    }
                    _ => v.clone(),
                };
                out.insert(k.clone(), sanitized_child);
            }

            if let Some(cv) = const_val {
                if is_gemini {
                    let s = match cv {
                        Value::String(st) => st,
                        other => other.to_string(),
                    };
                    out.insert("type".into(), json!("string"));
                    out.entry("enum").or_insert_with(|| Value::Array(vec![Value::String(s)]));
                } else {
                    out.entry("enum").or_insert_with(|| Value::Array(vec![cv]));
                }
            }
            if is_gemini {
                if let Some(Value::Array(vals)) = out.get("enum") {
                    let str_vals: Vec<Value> = vals
                        .iter()
                        .map(|v| match v {
                            Value::String(s) => Value::String(s.clone()),
                            other => Value::String(other.to_string()),
                        })
                        .collect();
                    if !str_vals.is_empty() {
                        out.insert("type".into(), json!("string"));
                        out.insert("enum".into(), Value::Array(str_vals));
                    }
                }
            }

            let has_props = out.contains_key("properties");
            let has_required = out.contains_key("required");
            let is_object_type = out
                .get("type")
                .and_then(|v| v.as_str())
                .map(|s| s.eq_ignore_ascii_case("object"))
                .unwrap_or(false);

            if (is_root && !out.contains_key("type"))
                || (!out.contains_key("type") && (has_props || has_required))
            {
                out.insert("type".into(), json!("object"));
            }
            if (is_object_type || out.get("type").and_then(|v| v.as_str()) == Some("object"))
                && !out.contains_key("properties")
            {
                out.insert("properties".into(), Value::Object(serde_json::Map::new()));
            }

            if is_gemini {
                if let Some(Value::Array(req)) = out.get("required") {
                    if let Some(Value::Object(props)) = out.get("properties") {
                        let filtered: Vec<Value> = req
                            .iter()
                            .filter(|r| {
                                r.as_str()
                                    .map(|name| props.contains_key(name))
                                    .unwrap_or(false)
                            })
                            .cloned()
                            .collect();
                        if filtered.is_empty() {
                            out.remove("required");
                        } else {
                            out.insert("required".into(), Value::Array(filtered));
                        }
                    }
                }
            }

            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|item| sanitize_schema_node(item, is_gemini, false))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Sanitizes a JSON Schema object for the target model provider.
///
/// For `"gemini"`, strips unsupported keywords (`additionalProperties`,
/// `$schema`, `default`, etc.), converts `const` into a single-value `enum`,
/// flattens simple nullable unions, and drops `required` entries absent from
/// `properties`. Ensures object schemas always declare `type: "object"` and
/// `properties`.
pub(crate) fn sanitize_tool_schema(schema: &Value, provider_kind: &str) -> Value {
    let is_gemini = provider_kind.trim().eq_ignore_ascii_case("gemini");
    sanitize_schema_node(schema, is_gemini, true)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prune_stale_tool_outputs_preserves_recent_turns_and_trims_old() {
        let big = format!("START-{}END", "x".repeat(600));
        let msgs = vec![
            json!({ "role": "tool", "tool_call_id": "t1", "content": big }),
            json!({
                "role": "user",
                "content": [{ "type": "tool_result", "tool_use_id": "u1", "content": big }]
            }),
            json!({
                "role": "user",
                "parts": [{ "functionResponse": { "name": "read", "response": { "ok": true, "body": big } } }]
            }),
            json!({ "role": "tool", "tool_call_id": "recent", "content": big }),
        ];
        let pruned = prune_stale_tool_outputs(&msgs, 1, 200);
        let old_oai = pruned[0]["content"].as_str().unwrap();
        assert!(old_oai.len() < big.len());
        assert!(old_oai.starts_with("START-"));
        assert!(old_oai.contains("pruned"));
        assert!(old_oai.ends_with("END"));

        let old_ant = pruned[1]["content"][0]["content"].as_str().unwrap();
        assert!(old_ant.len() < big.len());
        assert!(old_ant.contains("pruned"));

        assert_eq!(pruned[2]["parts"][0]["functionResponse"]["response"]["pruned"], true);
        assert_eq!(pruned[2]["parts"][0]["functionResponse"]["response"]["ok"], true);

        // Most recent turn untouched.
        assert_eq!(pruned[3]["content"].as_str().unwrap(), big);
    }

    #[test]
    fn prune_stale_tool_outputs_handles_utf8_safely() {
        let big = "😀日本語".repeat(120);
        let msgs = vec![
            json!({ "role": "tool", "tool_call_id": "u", "content": big }),
            json!({ "role": "user", "content": "keep" }),
        ];
        let pruned = prune_stale_tool_outputs(&msgs, 1, 140);
        let out = pruned[0]["content"].as_str().unwrap();
        assert!(out.contains("pruned"));
        assert!(out.chars().count() <= 140);
    }

    #[test]
    fn budget_vision_history_replaces_oldest_across_all_formats() {
        let fake_b64 = "A".repeat(4096);
        let msgs = vec![
            json!({
                "role": "user",
                "content": [
                    { "type": "text", "text": "Shot 1" },
                    { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{fake_b64}") } }
                ]
            }),
            json!({
                "role": "user",
                "content": [
                    {
                        "type": "tool_result",
                        "tool_use_id": "u1",
                        "content": [
                            { "type": "text", "text": "ok" },
                            { "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": fake_b64 } }
                        ]
                    }
                ]
            }),
            json!({
                "role": "user",
                "parts": [
                    { "inlineData": { "mimeType": "image/webp", "data": fake_b64 } },
                    { "text": "Shot 3" }
                ]
            }),
            json!({
                "role": "user",
                "content": [
                    { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{fake_b64}") } }
                ]
            }),
        ];

        // Keep only newest 2 images (Gemini Shot 3 + OpenAI Shot 4).
        let budgeted = budget_vision_history(&msgs, 2);
        assert_eq!(budgeted[0]["content"][1]["type"], "text");
        assert!(budgeted[0]["content"][1]["text"].as_str().unwrap().contains("image/png"));
        assert_eq!(budgeted[1]["content"][0]["content"][1]["type"], "text");
        assert!(budgeted[1]["content"][0]["content"][1]["text"].as_str().unwrap().contains("image/jpeg"));
        assert!(budgeted[2]["parts"][0].get("inlineData").is_some());
        assert_eq!(budgeted[3]["content"][0]["type"], "image_url");
    }

    #[test]
    fn budget_vision_history_zero_drops_all_and_ignores_http_urls() {
        let msgs = vec![
            json!({
                "role": "user",
                "content": [
                    { "type": "image_url", "image_url": { "url": "https://example.com/a.png" } },
                    { "type": "image_url", "image_url": { "url": "data:image/png;base64,AAAA" } }
                ]
            }),
        ];
        let budgeted = budget_vision_history(&msgs, 0);
        assert_eq!(budgeted[0]["content"][0]["type"], "image_url");
        assert_eq!(budgeted[0]["content"][1]["type"], "text");

        let media = vec![json!({
            "role": "user",
            "parts": [
                { "inlineData": { "mimeType": "audio/wav", "data": "AAAA" } },
                { "inlineData": { "mimeType": "application/pdf", "data": "BBBB" } },
                { "inlineData": { "mimeType": "image/png", "data": "CCCC" } }
            ]
        })];
        let kept = budget_vision_history(&media, 0);
        assert!(kept[0]["parts"][0].get("inlineData").is_some());
        assert!(kept[0]["parts"][1].get("inlineData").is_some());
        assert!(kept[0]["parts"][2].get("text").is_some());
    }

    #[test]
    fn sanitize_tool_schema_cleans_gemini_and_ensures_object_properties() {
        let raw = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "additionalProperties": false,
            "properties": {
                "mode": {
                    "const": "fast",
                    "default": "fast",
                    "additionalProperties": false
                },
                "count": {
                    "anyOf": [{ "type": "INTEGER" }, { "type": "null" }],
                    "description": "Item count"
                },
                "tags": {
                    "type": ["array", "null"],
                    "items": { "type": "STRING" }
                },
                "meta": {
                    "type": "object"
                }
            },
            "required": ["mode", "nonexistent"]
        });

        let gem = sanitize_tool_schema(&raw, "gemini");
        assert!(gem.get("$schema").is_none());
        assert!(gem.get("additionalProperties").is_none());
        assert_eq!(gem["type"], "object");
        assert!(gem["properties"]["mode"].get("const").is_none());
        assert!(gem["properties"]["mode"].get("default").is_none());
        assert_eq!(gem["properties"]["mode"]["enum"], json!(["fast"]));
        assert_eq!(gem["properties"]["mode"]["type"], "string");
        assert!(gem["properties"]["mode"].get("const").is_none());
        let extra = sanitize_tool_schema(&json!({ "properties": { "n": { "const": 42 }, "x": { "oneOf": [{ "type": "string" }, { "type": "number" }] } } }), "gemini");
        assert_eq!(extra["properties"]["n"]["type"], "string");
        assert_eq!(extra["properties"]["n"]["enum"], json!(["42"]));
        assert!(extra["properties"]["x"].get("oneOf").is_none());
        assert_eq!(gem["properties"]["count"]["type"], "integer");
        assert_eq!(gem["properties"]["count"]["nullable"], true);
        assert_eq!(gem["properties"]["count"]["description"], "Item count");
        assert_eq!(gem["properties"]["tags"]["type"], "array");
        assert_eq!(gem["properties"]["tags"]["nullable"], true);
        assert_eq!(gem["properties"]["tags"]["items"]["type"], "string");
        assert_eq!(gem["properties"]["meta"]["properties"], json!({}));
        assert_eq!(gem["required"], json!(["mode"]));

        let oai = sanitize_tool_schema(&raw, "openai");
        assert!(oai.get("$schema").is_none());
        assert_eq!(oai["type"], "object");
        assert_eq!(oai["additionalProperties"], false);
        assert_eq!(oai["properties"]["mode"]["const"], "fast");
        assert_eq!(oai["properties"]["meta"]["properties"], json!({}));
    }
}
