use super::prompts::CHAT_TITLE_PREFIX;
use serde_json::{json, Value};
use std::time::Duration;

pub(super) fn strip_chat_title_tags(input: &str) -> (String, Option<String>) {
    let mut out = String::with_capacity(input.len());
    let mut found_title: Option<String> = None;
    let mut rest = input;
    while let Some(idx) = rest.find(CHAT_TITLE_PREFIX) {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + CHAT_TITLE_PREFIX.len()..];
        if let Some(end_idx) = after.find("]]") {
            let inner = &after[..end_idx];
            if !inner.contains('\n') && !inner.contains('\r') && inner.len() <= 120 {
                let candidate: String = inner.trim().chars().take(64).collect();
                if found_title.is_none() && !candidate.is_empty() {
                    found_title = Some(candidate);
                }
                let after_tag = &after[end_idx + 2..];
                let trimmed_h = after_tag.trim_start_matches([' ', '\t']);
                rest = if let Some(r) = trimmed_h.strip_prefix("\r\n") {
                    r
                } else if let Some(r) = trimmed_h.strip_prefix('\n') {
                    r
                } else if let Some(r) = trimmed_h.strip_prefix('\r') {
                    r
                } else {
                    after_tag
                };
                continue;
            }
        }
        out.push_str(CHAT_TITLE_PREFIX);
        rest = after;
    }
    out.push_str(rest);
    (out, found_title)
}

pub(super) fn strip_btw_blocks(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find("```") {
        let after_fence = &rest[pos + 3..];
        let is_btw = after_fence
            .as_bytes()
            .get(..3)
            .map(|b| b.eq_ignore_ascii_case(b"btw"))
            .unwrap_or(false)
            && after_fence
                .as_bytes()
                .get(3)
                .map(|b| matches!(*b, b'\n' | b'\r' | b' ' | b'\t'))
                .unwrap_or(false);
        if is_btw {
            if let Some(nl_idx) = after_fence.find('\n') {
                let body_start = &after_fence[nl_idx + 1..];
                if let Some(close_idx) = body_start.find("```") {
                    out.push_str(rest[..pos].trim_end_matches([' ', '\t']));
                    let after_close = &body_start[close_idx + 3..];
                    rest = after_close.trim_start_matches(['\r', '\n']);
                    if !out.is_empty() && !rest.is_empty() && !out.ends_with("\n\n") {
                        if out.ends_with('\n') {
                            out.push('\n');
                        } else {
                            out.push_str("\n\n");
                        }
                    }
                    continue;
                }
            }
        }
        out.push_str(&rest[..pos + 3]);
        rest = after_fence;
    }
    out.push_str(rest);
    out.trim().to_string()
}

pub(super) fn strip_outer_btw_fence(input: &str) -> String {
    let trimmed = input.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        if let Some(nl) = rest.find('\n') {
            let lang = rest[..nl].trim();
            if lang.eq_ignore_ascii_case("btw") {
                let body = rest[nl + 1..].trim_end();
                let inner = body.strip_suffix("```").unwrap_or(body).trim();
                // Extract A:/Answer: if the model still echoed Q:/A: format
                let mut answer_lines: Vec<&str> = Vec::new();
                let mut in_answer = false;
                for line in inner.lines() {
                    let lt = line.trim_start();
                    if !in_answer {
                        if let Some(a) = lt
                            .strip_prefix("A:")
                            .or_else(|| lt.strip_prefix("a:"))
                            .or_else(|| lt.strip_prefix("Answer:"))
                            .or_else(|| lt.strip_prefix("answer:"))
                        {
                            in_answer = true;
                            if !a.trim().is_empty() {
                                answer_lines.push(a.trim());
                            }
                        }
                    } else {
                        answer_lines.push(line);
                    }
                }
                if in_answer {
                    let joined = answer_lines.join("\n").trim().to_string();
                    if !joined.is_empty() {
                        return joined;
                    }
                }
                return inner.to_string();
            }
        }
    }
    trimmed.to_string()
}

fn parse_fixed_digits(bytes: &[u8], start: usize, len: usize) -> Option<u32> {
    if start + len > bytes.len() {
        return None;
    }
    let mut val = 0u32;
    for &b in &bytes[start..start + len] {
        if !b.is_ascii_digit() {
            return None;
        }
        val = val * 10 + (b - b'0') as u32;
    }
    Some(val)
}

/// Returns the byte length of a single leading bracketed timestamp prefix (including trailing
/// spaces/tabs) if present, e.g. `[2026-12-28 16:58] `, `[2026-12-28 16:58:05 JST] `, or `[4:58 PM] `.
pub(super) fn leading_timestamp_prefix_len(input: &str) -> usize {
    let bytes = input.as_bytes();
    let mut start = 0usize;
    while start < bytes.len() && (bytes[start] == b' ' || bytes[start] == b'\t') {
        start += 1;
    }
    if start >= bytes.len() || bytes[start] != b'[' {
        return 0;
    }
    let Some(close_rel) = input[start + 1..].find(']') else {
        return 0;
    };
    if close_rel == 0 || close_rel > 36 {
        return 0;
    }
    let inner = &input[start + 1..start + 1 + close_rel];
    let ib = inner.as_bytes();

    // Form 1: YYYY-MM-DD[ T]HH:MM(:SS)?( TZ)?
    let mut matched = false;
    if ib.len() >= 16
        && parse_fixed_digits(ib, 0, 4).is_some()
        && ib[4] == b'-'
        && parse_fixed_digits(ib, 5, 2).is_some_and(|m| (1..=12).contains(&m))
        && ib[7] == b'-'
        && parse_fixed_digits(ib, 8, 2).is_some_and(|d| (1..=31).contains(&d))
        && (ib[10] == b' ' || ib[10] == b'T')
        && parse_fixed_digits(ib, 11, 2).is_some_and(|h| h <= 23)
        && ib[13] == b':'
        && parse_fixed_digits(ib, 14, 2).is_some_and(|m| m <= 59)
    {
        let mut p = 16usize;
        if p + 3 <= ib.len()
            && ib[p] == b':'
            && parse_fixed_digits(ib, p + 1, 2).is_some_and(|s| s <= 59)
        {
            p += 3;
        }
        if p == ib.len() {
            matched = true;
        } else if ib[p] == b' ' {
            let tz = &inner[p + 1..];
            if (2..=5).contains(&tz.len()) && tz.bytes().all(|b| b.is_ascii_uppercase()) {
                matched = true;
            }
        }
    }

    // Form 2: H:MM(:SS)?( AM|PM)? or HH:MM(:SS)?( AM|PM)?
    if !matched && ib.len() >= 4 {
        let colon = ib.iter().position(|&b| b == b':');
        if let Some(c_idx @ (1 | 2)) = colon {
            if let Some(hour) = parse_fixed_digits(ib, 0, c_idx) {
                if hour <= 23
                    && parse_fixed_digits(ib, c_idx + 1, 2).is_some_and(|m| m <= 59)
                {
                    let mut p = c_idx + 3;
                    if p + 3 <= ib.len()
                        && ib[p] == b':'
                        && parse_fixed_digits(ib, p + 1, 2).is_some_and(|s| s <= 59)
                    {
                        p += 3;
                    }
                    let rest = inner[p..].trim_start();
                    if rest.is_empty()
                        || (rest.eq_ignore_ascii_case("AM") || rest.eq_ignore_ascii_case("PM"))
                            && (1..=12).contains(&hour)
                    {
                        matched = true;
                    }
                }
            }
        }
    }

    if !matched {
        return 0;
    }
    let mut end = start + 1 + close_rel + 1;
    while end < bytes.len() && (bytes[end] == b' ' || bytes[end] == b'\t') {
        end += 1;
    }
    end
}

pub(super) fn strip_leading_timestamp_prefix(input: &str) -> String {
    let mut rest = input;
    loop {
        let n = leading_timestamp_prefix_len(rest);
        if n == 0 {
            break;
        }
        rest = &rest[n..];
    }
    if rest.len() == input.len() {
        input.to_string()
    } else {
        rest.to_string()
    }
}

pub(super) fn sanitize_history_text(input: &str) -> String {
    let (no_title, _) = strip_chat_title_tags(input);
    strip_btw_blocks(&no_title)
}

pub(super) async fn emit_smooth_stream(
    tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    event_name: &str,
    text: &str,
) {
    if text.is_empty() {
        return;
    }
    if text.chars().count() <= 16 {
        let _ = tx.send((event_name.to_string(), json!({ "delta": text })));
        return;
    }
    let mut chunk = String::new();
    let mut char_count = 0usize;
    for ch in text.chars() {
        chunk.push(ch);
        char_count += 1;
        let at_word = ch.is_whitespace() && char_count >= 10;
        if at_word || char_count >= 18 {
            let piece = std::mem::take(&mut chunk);
            let _ = tx.send((event_name.to_string(), json!({ "delta": piece })));
            char_count = 0;
            tokio::time::sleep(Duration::from_millis(12)).await;
        }
    }
    if !chunk.is_empty() {
        let _ = tx.send((event_name.to_string(), json!({ "delta": chunk })));
    }
}

pub(super) struct TitleStreamFilter {
    capture_title: bool,
    pending: String,
    drop_next_newline: bool,
    strip_leading_ts: bool,
    stripped_ts: bool,
    pub(super) title: Option<String>,
    last_emitted_title: String,
}

impl TitleStreamFilter {
    pub(super) fn new(needs_title: bool) -> Self {
        Self {
            capture_title: needs_title,
            pending: String::new(),
            drop_next_newline: false,
            strip_leading_ts: true,
            stripped_ts: false,
            title: None,
            last_emitted_title: String::new(),
        }
    }

    fn consume_leading_newline(&mut self) {
        if !self.drop_next_newline || self.pending.is_empty() {
            return;
        }
        let mut idx = 0;
        let bytes = self.pending.as_bytes();
        while idx < bytes.len() && (bytes[idx] == b' ' || bytes[idx] == b'\t') {
            idx += 1;
        }
        if idx == bytes.len() {
            return;
        }
        if bytes[idx] == b'\r' {
            if idx + 1 < bytes.len() && bytes[idx + 1] == b'\n' {
                self.pending.drain(..idx + 2);
                self.drop_next_newline = false;
            } else if idx + 1 < bytes.len() {
                self.pending.drain(..idx + 1);
                self.drop_next_newline = false;
            }
        } else if bytes[idx] == b'\n' {
            self.pending.drain(..idx + 1);
            self.drop_next_newline = false;
        } else {
            self.drop_next_newline = false;
        }
    }

    pub(super) fn push(
        &mut self,
        delta: &str,
        tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
        full_reply: &mut String,
    ) -> Option<String> {
        if delta.is_empty() {
            return None;
        }
        self.pending.push_str(delta);
        let mut out = String::new();

        loop {
            self.consume_leading_newline();
            if self.pending.is_empty() {
                break;
            }
            if let Some(start) = self.pending.find(CHAT_TITLE_PREFIX) {
                if start > 0 {
                    out.push_str(&self.pending[..start]);
                    self.pending.drain(..start);
                }
                let after = &self.pending[CHAT_TITLE_PREFIX.len()..];
                if let Some(end_idx) = after.find("]]") {
                    let inner = &after[..end_idx];
                    if inner.contains('\n') || inner.contains('\r') || inner.len() > 120 {
                        out.push_str(CHAT_TITLE_PREFIX);
                        self.pending.drain(..CHAT_TITLE_PREFIX.len());
                        continue;
                    }
                    let final_title: String = inner.trim().chars().take(64).collect();
                    if self.capture_title && self.title.is_none() && !final_title.is_empty() {
                        self.title = Some(final_title.clone());
                        if final_title != self.last_emitted_title {
                            self.last_emitted_title = final_title.clone();
                            let _ = tx.send(("title".to_string(), json!({ "title": final_title })));
                        }
                    }
                    let consume_len = CHAT_TITLE_PREFIX.len() + end_idx + 2;
                    self.pending.drain(..consume_len);
                    self.drop_next_newline = true;
                    continue;
                } else if after.len() > 120 || after.contains('\n') || after.contains('\r') {
                    out.push_str(CHAT_TITLE_PREFIX);
                    self.pending.drain(..CHAT_TITLE_PREFIX.len());
                    continue;
                } else {
                    if self.capture_title && self.title.is_none() {
                        let partial = after.trim_start();
                        if !partial.is_empty() && partial != self.last_emitted_title {
                            self.last_emitted_title = partial.to_string();
                            let _ = tx.send(("title".to_string(), json!({ "title": partial })));
                        }
                    }
                    break;
                }
            } else {
                // Keep any trailing partial ASCII prefix of "[[CHAT_TITLE:" (e.g. "[", "[[", "[[CHAT_")
                // or trailing spaces if we're waiting to drop a single newline after a stripped tag.
                if self.drop_next_newline && self.pending.bytes().all(|b| b == b' ' || b == b'\t' || b == b'\r') {
                    break;
                }
                if self.strip_leading_ts {
                    let lead_ws = self.pending.bytes().take_while(|b| *b == b' ' || *b == b'\t').count();
                    let after_ws = &self.pending[lead_ws..];
                    if after_ws.is_empty() {
                        break;
                    }
                    if after_ws.starts_with('[') {
                        if after_ws.contains(']') {
                            let ts_len = leading_timestamp_prefix_len(&self.pending);
                            if ts_len > 0 {
                                self.pending.drain(..ts_len);
                                self.stripped_ts = true;
                                continue;
                            }
                            self.strip_leading_ts = false;
                        } else if after_ws.len() < 40 && !after_ws.contains('\n') && !after_ws.contains('\r') {
                            break;
                        } else {
                            self.strip_leading_ts = false;
                        }
                    } else {
                        if self.stripped_ts && lead_ws > 0 {
                            self.pending.drain(..lead_ws);
                        }
                        self.strip_leading_ts = false;
                    }
                }
                let mut keep = 0usize;
                let max_k = (CHAT_TITLE_PREFIX.len() - 1).min(self.pending.len());
                for k in (1..=max_k).rev() {
                    if self.pending.ends_with(&CHAT_TITLE_PREFIX[..k]) {
                        keep = k;
                        break;
                    }
                }
                let emit_len = self.pending.len() - keep;
                if emit_len > 0 {
                    out.push_str(&self.pending[..emit_len]);
                    self.pending.drain(..emit_len);
                }
                break;
            }
        }

        if out.is_empty() {
            None
        } else {
            full_reply.push_str(&out);
            Some(out)
        }
    }

    pub(super) fn finish(&mut self, full_reply: &mut String) -> Option<String> {
        if self.pending.is_empty() {
            return None;
        }
        let leftover = std::mem::take(&mut self.pending);
        if self.drop_next_newline
            && leftover.bytes().all(|b| b == b' ' || b == b'\t' || b == b'\r' || b == b'\n')
        {
            self.drop_next_newline = false;
            return None;
        }
        let (clean_title, maybe_title) = strip_chat_title_tags(&leftover);
        let clean = if self.strip_leading_ts {
            self.strip_leading_ts = false;
            strip_leading_timestamp_prefix(&clean_title)
        } else {
            clean_title
        };
        if self.capture_title && self.title.is_none() {
            if let Some(t) = maybe_title {
                self.title = Some(t);
            }
        }
        if clean.is_empty() {
            None
        } else {
            full_reply.push_str(&clean);
            Some(clean)
        }
    }
}

const INLINE_TOOL_BLOCK_TAGS: &[(&str, &str)] = &[
    ("<atem:function_calls>", "</atem:function_calls>"),
    ("<antml:function_calls>", "</antml:function_calls>"),
    ("<function_calls>", "</function_calls>"),
    ("<tool_call>", "</tool_call>"),
];

fn extract_xml_attr(tag_attrs: &str, attr_name: &str) -> Option<String> {
    let needle = format!("{attr_name}=\"");
    if let Some(pos) = tag_attrs.find(&needle) {
        let start = pos + needle.len();
        if let Some(end_rel) = tag_attrs[start..].find('"') {
            return Some(tag_attrs[start..start + end_rel].to_string());
        }
    }
    let needle_single = format!("{attr_name}='");
    if let Some(pos) = tag_attrs.find(&needle_single) {
        let start = pos + needle_single.len();
        if let Some(end_rel) = tag_attrs[start..].find('\'') {
            return Some(tag_attrs[start..start + end_rel].to_string());
        }
    }
    None
}

fn coerce_inline_param_value(param_name: &str, raw_val: &str) -> Value {
    let trimmed = raw_val.trim();
    if trimmed == "true" {
        return Value::Bool(true);
    }
    if trimmed == "false" {
        return Value::Bool(false);
    }
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
            return parsed;
        }
    }
    if matches!(
        param_name,
        "start_line"
            | "end_line"
            | "limit"
            | "offset"
            | "duration_seconds"
            | "delay_seconds"
            | "timeout"
            | "timeout_seconds"
            | "max_results"
            | "max_chars"
            | "line"
            | "x"
            | "y"
            | "dx"
            | "dy"
            | "width"
            | "height"
            | "port"
            | "count"
    ) {
        if let Ok(n) = trimmed.parse::<i64>() {
            return json!(n);
        }
    }
    Value::String(raw_val.to_string())
}

fn parse_xml_invokes(block_inner: &str) -> Vec<(String, String)> {
    let mut calls = Vec::new();
    let invoke_variants = [
        ("<atem:invoke ", "</atem:invoke>"),
        ("<antml:invoke ", "</antml:invoke>"),
        ("<invoke ", "</invoke>"),
    ];
    let param_variants = [
        ("<atem:parameter ", "</atem:parameter>"),
        ("<antml:parameter ", "</antml:parameter>"),
        ("<parameter ", "</parameter>"),
    ];

    let mut cursor = 0usize;
    while cursor < block_inner.len() {
        let rest = &block_inner[cursor..];
        let mut earliest: Option<(usize, &str, &str)> = None;
        for &(open_prefix, close_tag) in &invoke_variants {
            if let Some(pos) = rest.find(open_prefix) {
                if earliest.map(|e| pos < e.0).unwrap_or(true) {
                    earliest = Some((pos, open_prefix, close_tag));
                }
            }
        }
        let Some((pos, open_prefix, close_tag)) = earliest else {
            break;
        };
        let attrs_start = cursor + pos + open_prefix.len();
        let Some(gt_rel) = block_inner[attrs_start..].find('>') else {
            break;
        };
        let attrs_end = attrs_start + gt_rel;
        let attrs = &block_inner[attrs_start..attrs_end];
        let body_start = attrs_end + 1;
        let Some(close_rel) = block_inner[body_start..].find(close_tag) else {
            break;
        };
        let body_end = body_start + close_rel;
        let invoke_body = &block_inner[body_start..body_end];
        cursor = body_end + close_tag.len();

        let Some(tool_name) = extract_xml_attr(attrs, "name") else {
            continue;
        };
        let tool_name = tool_name.trim().to_string();
        if tool_name.is_empty() {
            continue;
        }

        let mut args_map = serde_json::Map::new();
        let mut p_cursor = 0usize;
        while p_cursor < invoke_body.len() {
            let p_rest = &invoke_body[p_cursor..];
            let mut p_earliest: Option<(usize, &str, &str)> = None;
            for &(p_open, p_close) in &param_variants {
                if let Some(p_pos) = p_rest.find(p_open) {
                    if p_earliest.map(|e| p_pos < e.0).unwrap_or(true) {
                        p_earliest = Some((p_pos, p_open, p_close));
                    }
                }
            }
            let Some((p_pos, p_open, p_close)) = p_earliest else {
                break;
            };
            let p_attrs_start = p_cursor + p_pos + p_open.len();
            let Some(p_gt_rel) = invoke_body[p_attrs_start..].find('>') else {
                break;
            };
            let p_attrs_end = p_attrs_start + p_gt_rel;
            let p_attrs = &invoke_body[p_attrs_start..p_attrs_end];
            let val_start = p_attrs_end + 1;
            let Some(p_close_rel) = invoke_body[val_start..].find(p_close) else {
                break;
            };
            let val_end = val_start + p_close_rel;
            let raw_val = &invoke_body[val_start..val_end];
            p_cursor = val_end + p_close.len();

            if let Some(param_name) = extract_xml_attr(p_attrs, "name") {
                let pname = param_name.trim();
                if !pname.is_empty() {
                    args_map.insert(pname.to_string(), coerce_inline_param_value(pname, raw_val));
                }
            }
        }

        let args_json = serde_json::to_string(&Value::Object(args_map)).unwrap_or_else(|_| "{}".to_string());
        calls.push((tool_name, args_json));
    }
    calls
}

fn parse_json_tool_call_block(block_inner: &str) -> Option<(String, String)> {
    let trimmed = block_inner.trim();
    let val: Value = serde_json::from_str(trimmed).ok()?;
    let name = val.get("name").and_then(|v| v.as_str())?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let args_val = val.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let args_json = match args_val {
        Value::String(s) => s,
        other => serde_json::to_string(&other).unwrap_or_else(|_| "{}".to_string()),
    };
    Some((name, args_json))
}

pub(super) fn extract_inline_tool_calls(input: &str) -> (String, Vec<(String, String)>) {
    let mut cleaned = String::with_capacity(input.len());
    let mut calls: Vec<(String, String)> = Vec::new();
    let mut cursor = 0usize;

    while cursor < input.len() {
        let rest = &input[cursor..];
        let mut earliest: Option<(usize, &str, &str)> = None;
        for &(open_tag, close_tag) in INLINE_TOOL_BLOCK_TAGS {
            if let Some(pos) = rest.find(open_tag) {
                if earliest.map(|e| pos < e.0).unwrap_or(true) {
                    earliest = Some((pos, open_tag, close_tag));
                }
            }
        }
        let Some((pos, open_tag, close_tag)) = earliest else {
            cleaned.push_str(rest);
            break;
        };
        cleaned.push_str(&rest[..pos]);
        let inner_start = cursor + pos + open_tag.len();
        let Some(close_rel) = input[inner_start..].find(close_tag) else {
            // Unclosed block: leave untouched so we don't drop arbitrary text
            cleaned.push_str(&input[cursor + pos..]);
            break;
        };
        let inner_end = inner_start + close_rel;
        let inner = &input[inner_start..inner_end];
        let block_end = inner_end + close_tag.len();

        let parsed = if open_tag == "<tool_call>" {
            parse_json_tool_call_block(inner).into_iter().collect::<Vec<_>>()
        } else {
            parse_xml_invokes(inner)
        };
        if parsed.is_empty() {
            // Keep unrecognized block intact
            cleaned.push_str(&input[cursor + pos..block_end]);
        } else {
            calls.extend(parsed);
        }
        cursor = block_end;
    }

    if calls.is_empty() {
        return (input.to_string(), calls);
    }
    let trimmed = cleaned.trim().to_string();
    (trimmed, calls)
}

pub(super) struct InlineToolStreamFilter {
    pending: String,
    active_close: Option<&'static str>,
    active_block: String,
    captured_calls: Vec<(String, String)>,
}

impl InlineToolStreamFilter {
    pub(super) fn new() -> Self {
        Self {
            pending: String::new(),
            active_close: None,
            active_block: String::new(),
            captured_calls: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, delta: &str) -> Option<String> {
        if delta.is_empty() {
            return None;
        }
        self.pending.push_str(delta);
        let mut out = String::new();

        loop {
            if let Some(close_tag) = self.active_close {
                if let Some(pos) = self.pending.find(close_tag) {
                    let end = pos + close_tag.len();
                    self.active_block.push_str(&self.pending[..end]);
                    self.pending.drain(..end);
                    let raw_block = std::mem::take(&mut self.active_block);
                    self.active_close = None;
                    let (leftover, calls) = extract_inline_tool_calls(&raw_block);
                    if !calls.is_empty() {
                        self.captured_calls.extend(calls);
                    } else {
                        out.push_str(&leftover);
                    }
                    continue;
                }
                // Hold trailing bytes that might be a partial closing tag
                let pbytes = self.pending.as_bytes();
                let cbytes = close_tag.as_bytes();
                let mut keep = 0usize;
                let max_k = (cbytes.len() - 1).min(pbytes.len());
                for k in (1..=max_k).rev() {
                    if pbytes.ends_with(&cbytes[..k]) {
                        keep = k;
                        break;
                    }
                }
                let mut take_len = pbytes.len() - keep;
                while take_len > 0 && !self.pending.is_char_boundary(take_len) {
                    take_len -= 1;
                }
                if take_len > 0 {
                    self.active_block.push_str(&self.pending[..take_len]);
                    self.pending.drain(..take_len);
                }
                break;
            }

            let mut earliest: Option<(usize, &'static str, &'static str)> = None;
            for &(open_tag, close_tag) in INLINE_TOOL_BLOCK_TAGS {
                if let Some(pos) = self.pending.find(open_tag) {
                    if earliest.map(|e| pos < e.0).unwrap_or(true) {
                        earliest = Some((pos, open_tag, close_tag));
                    }
                }
            }
            if let Some((pos, open_tag, close_tag)) = earliest {
                if pos > 0 {
                    out.push_str(&self.pending[..pos]);
                    self.pending.drain(..pos);
                }
                self.active_block.push_str(&self.pending[..open_tag.len()]);
                self.pending.drain(..open_tag.len());
                self.active_close = Some(close_tag);
                continue;
            }

            // Hold trailing partial ASCII prefix of any inline tool-call opening tag
            let pbytes = self.pending.as_bytes();
            let mut keep = 0usize;
            for &(open_tag, _) in INLINE_TOOL_BLOCK_TAGS {
                let obytes = open_tag.as_bytes();
                let max_k = (obytes.len() - 1).min(pbytes.len());
                for k in (1..=max_k).rev() {
                    if pbytes.ends_with(&obytes[..k]) {
                        if k > keep {
                            keep = k;
                        }
                        break;
                    }
                }
            }
            let mut emit_len = pbytes.len() - keep;
            while emit_len > 0 && !self.pending.is_char_boundary(emit_len) {
                emit_len -= 1;
            }
            if emit_len > 0 {
                out.push_str(&self.pending[..emit_len]);
                self.pending.drain(..emit_len);
            }
            break;
        }

        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    }

    pub(super) fn finish(&mut self) -> (Option<String>, Vec<(String, String)>) {
        let mut leftover = String::new();
        if self.active_close.is_some() {
            self.active_block.push_str(&std::mem::take(&mut self.pending));
            let raw_block = std::mem::take(&mut self.active_block);
            self.active_close = None;
            let (clean, calls) = extract_inline_tool_calls(&raw_block);
            if !calls.is_empty() {
                self.captured_calls.extend(calls);
            } else {
                leftover.push_str(&clean);
            }
        } else if !self.pending.is_empty() {
            leftover.push_str(&std::mem::take(&mut self.pending));
        }
        let calls = std::mem::take(&mut self.captured_calls);
        (if leftover.is_empty() { None } else { Some(leftover) }, calls)
    }
}
