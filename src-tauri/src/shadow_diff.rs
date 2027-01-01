use serde_json::{json, Value};

pub const MAX_DIFF_LINES: usize = 400;
const MAX_MYERS_D: usize = 400;
const MAX_INLINE_SEG_CHARS: usize = 600;

/// Tokenize a line into words, numbers, whitespace runs, and single punctuation chars
/// for crisp inline word-level diff highlighting.
fn tokenize_line(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut chars = s.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        let mut end = start + ch.len_utf8();
        if ch.is_alphanumeric() || ch == '_' {
            while let Some(&(i, nc)) = chars.peek() {
                if nc.is_alphanumeric() || nc == '_' {
                    end = i + nc.len_utf8();
                    chars.next();
                } else {
                    break;
                }
            }
        } else if ch.is_whitespace() {
            while let Some(&(i, nc)) = chars.peek() {
                if nc.is_whitespace() {
                    end = i + nc.len_utf8();
                    chars.next();
                } else {
                    break;
                }
            }
        }
        out.push(&s[start..end]);
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Eq,
    Del,
    Add,
}

/// Pure-Rust Myers O((N+M)D) edit script for arbitrary slices.
/// Returns `None` if edit distance exceeds `max_d` so callers can fall back safely.
fn myers_ops<T: PartialEq>(a: &[T], b: &[T], max_d: usize) -> Option<Vec<Op>> {
    let n = a.len();
    let m = b.len();
    if n == 0 && m == 0 {
        return Some(Vec::new());
    }
    if n == 0 {
        return Some(vec![Op::Add; m]);
    }
    if m == 0 {
        return Some(vec![Op::Del; n]);
    }
    if max_d == 0 {
        return None;
    }

    let max = (n + m).min(max_d);
    let offset = max as isize;
    let mut v = vec![0isize; 2 * max + 1];
    let mut trace: Vec<Vec<isize>> = Vec::with_capacity(max.min(128) + 1);

    let mut found_d: Option<usize> = None;
    for d in 0..=max {
        trace.push(v.clone());
        let di = d as isize;
        let mut k = -di;
        while k <= di {
            let idx = (k + offset) as usize;
            let mut x = if k == -di || (k != di && v[idx - 1] < v[idx + 1]) {
                v[idx + 1]
            } else {
                v[idx - 1] + 1
            };
            let mut y = x - k;
            while (x as usize) < n && (y as usize) < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[idx] = x;
            if x as usize >= n && y as usize >= m {
                found_d = Some(d);
                break;
            }
            k += 2;
        }
        if found_d.is_some() {
            break;
        }
    }

    let d_final = found_d?;
    let mut ops = Vec::with_capacity(n + m);
    let mut x = n as isize;
    let mut y = m as isize;

    for d in (0..=d_final).rev() {
        let prev_v = &trace[d];
        let k = x - y;
        let di = d as isize;
        let idx = (k + offset) as usize;
        let prev_k = if d == 0 {
            0
        } else if k == -di || (k != di && prev_v[idx - 1] < prev_v[idx + 1]) {
            k + 1
        } else {
            k - 1
        };
        let prev_x = if d == 0 { 0 } else { prev_v[(prev_k + offset) as usize] };
        let prev_y = prev_x - prev_k;

        while x > prev_x && y > prev_y {
            ops.push(Op::Eq);
            x -= 1;
            y -= 1;
        }
        if d > 0 {
            if x == prev_x {
                ops.push(Op::Add);
                y -= 1;
            } else {
                ops.push(Op::Del);
                x -= 1;
            }
        }
    }
    ops.reverse();
    Some(ops)
}

fn push_seg(segs: &mut Vec<(Op, String)>, kind: Op, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some((last_k, last_s)) = segs.last_mut() {
        if *last_k == kind {
            last_s.push_str(text);
            return;
        }
    }
    segs.push((kind, text.to_string()));
}

/// Compute inline word-level segments for an adjacent `(old_line, new_line)` pair.
fn inline_word_segs(old_line: &str, new_line: &str) -> (Option<Value>, Option<Value>) {
    if old_line.len() > MAX_INLINE_SEG_CHARS || new_line.len() > MAX_INLINE_SEG_CHARS {
        return (None, None);
    }
    let ta = tokenize_line(old_line);
    let tb = tokenize_line(new_line);
    let Some(ops) = myers_ops(&ta, &tb, 96) else {
        return (None, None);
    };
    let mut del_segs: Vec<(Op, String)> = Vec::new();
    let mut add_segs: Vec<(Op, String)> = Vec::new();
    let mut ia = 0usize;
    let mut ib = 0usize;
    for op in ops {
        match op {
            Op::Eq => {
                push_seg(&mut del_segs, Op::Eq, ta[ia]);
                push_seg(&mut add_segs, Op::Eq, tb[ib]);
                ia += 1;
                ib += 1;
            }
            Op::Del => {
                push_seg(&mut del_segs, Op::Del, ta[ia]);
                ia += 1;
            }
            Op::Add => {
                push_seg(&mut add_segs, Op::Add, tb[ib]);
                ib += 1;
            }
        }
    }
    let to_json = |v: Vec<(Op, String)>| -> Value {
        Value::Array(
            v.into_iter()
                .map(|(k, t)| {
                    json!({
                        "kind": match k { Op::Eq => "ctx", Op::Del => "del", Op::Add => "add" },
                        "text": t,
                    })
                })
                .collect(),
        )
    };
    (Some(to_json(del_segs)), Some(to_json(add_segs)))
}

fn attach_inline_word_diffs(lines: &mut [Value]) {
    let mut i = 0usize;
    while i < lines.len() {
        if lines[i].get("kind").and_then(|v| v.as_str()) != Some("del") {
            i += 1;
            continue;
        }
        let del_start = i;
        while i < lines.len() && lines[i].get("kind").and_then(|v| v.as_str()) == Some("del") {
            i += 1;
        }
        let del_end = i;
        let add_start = i;
        while i < lines.len() && lines[i].get("kind").and_then(|v| v.as_str()) == Some("add") {
            i += 1;
        }
        let add_end = i;
        let pairs = (del_end - del_start).min(add_end - add_start).min(24);
        for p in 0..pairs {
            let old_t = lines[del_start + p]
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let new_t = lines[add_start + p]
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let (d_segs, a_segs) = inline_word_segs(&old_t, &new_t);
            if let (Some(ds), Some(obj)) = (d_segs, lines[del_start + p].as_object_mut()) {
                obj.insert("segs".into(), ds);
            }
            if let (Some(as_), Some(obj)) = (a_segs, lines[add_start + p].as_object_mut()) {
                obj.insert("segs".into(), as_);
            }
        }
    }
}

pub fn format_bytes_short(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.2} MB", n as f64 / (1024.0 * 1024.0))
    }
}

pub fn build_binary_diff_lines(old_size: Option<u64>, new_size: Option<u64>) -> Vec<Value> {
    let msg = match (old_size, new_size) {
        (None, Some(n)) => format!("Binary file added ({})", format_bytes_short(n)),
        (Some(o), None) => format!("Binary file deleted ({})", format_bytes_short(o)),
        (Some(o), Some(n)) => format!(
            "Binary file modified ({} → {})",
            format_bytes_short(o),
            format_bytes_short(n)
        ),
        (None, None) => "Binary file unchanged".to_string(),
    };
    vec![json!({ "kind": "gap", "text": msg })]
}

/// Pure-Rust Myers unified diff with inline word-level segments and gap markers.
/// Returns `(total_added, total_removed, lines)`.
pub fn build_myers_diff_lines(old: Option<&str>, new: Option<&str>) -> (i64, i64, Vec<Value>) {
    match (old, new) {
        (None, None) => (0, 0, Vec::new()),
        (None, Some(new_s)) => {
            let new_lines: Vec<&str> = new_s.lines().collect();
            let total = new_lines.len() as i64;
            let mut lines: Vec<Value> = new_lines
                .into_iter()
                .take(MAX_DIFF_LINES)
                .enumerate()
                .map(|(i, text)| json!({ "newNum": (i as i64) + 1, "kind": "add", "text": text }))
                .collect();
            if total > MAX_DIFF_LINES as i64 {
                lines.push(json!({
                    "kind": "gap",
                    "text": format!("⋯ {} more added lines omitted ⋯", total - MAX_DIFF_LINES as i64),
                }));
            }
            (total, 0, lines)
        }
        (Some(old_s), None) => {
            let old_lines: Vec<&str> = old_s.lines().collect();
            let total = old_lines.len() as i64;
            let mut lines: Vec<Value> = old_lines
                .into_iter()
                .take(MAX_DIFF_LINES)
                .enumerate()
                .map(|(i, text)| json!({ "oldNum": (i as i64) + 1, "kind": "del", "text": text }))
                .collect();
            if total > MAX_DIFF_LINES as i64 {
                lines.push(json!({
                    "kind": "gap",
                    "text": format!("⋯ {} more deleted lines omitted ⋯", total - MAX_DIFF_LINES as i64),
                }));
            }
            (0, total, lines)
        }
        (Some(old_s), Some(new_s)) => {
            let a: Vec<&str> = old_s.lines().collect();
            let b: Vec<&str> = new_s.lines().collect();
            let mut prefix = 0usize;
            while prefix < a.len() && prefix < b.len() && a[prefix] == b[prefix] {
                prefix += 1;
            }
            let mut suffix = 0usize;
            while prefix + suffix < a.len()
                && prefix + suffix < b.len()
                && a[a.len() - 1 - suffix] == b[b.len() - 1 - suffix]
            {
                suffix += 1;
            }
            let a_mid = &a[prefix..a.len() - suffix];
            let b_mid = &b[prefix..b.len() - suffix];

            let mut out: Vec<Value> = Vec::with_capacity(a.len().max(b.len()));
            let mut added: i64 = 0;
            let mut removed: i64 = 0;

            for (i, line) in a.iter().take(prefix).enumerate() {
                out.push(json!({
                    "oldNum": (i as i64) + 1,
                    "newNum": (i as i64) + 1,
                    "kind": "ctx",
                    "text": *line,
                }));
            }

            if let Some(ops) = myers_ops(a_mid, b_mid, MAX_MYERS_D) {
                let mut i = 0usize;
                let mut j = 0usize;
                for op in ops {
                    match op {
                        Op::Eq => {
                            out.push(json!({
                                "oldNum": (prefix + i + 1) as i64,
                                "newNum": (prefix + j + 1) as i64,
                                "kind": "ctx",
                                "text": a_mid[i],
                            }));
                            i += 1;
                            j += 1;
                        }
                        Op::Del => {
                            removed += 1;
                            out.push(json!({
                                "oldNum": (prefix + i + 1) as i64,
                                "kind": "del",
                                "text": a_mid[i],
                            }));
                            i += 1;
                        }
                        Op::Add => {
                            added += 1;
                            out.push(json!({
                                "newNum": (prefix + j + 1) as i64,
                                "kind": "add",
                                "text": b_mid[j],
                            }));
                            j += 1;
                        }
                    }
                }
            } else {
                for (i, line) in a_mid.iter().enumerate() {
                    removed += 1;
                    out.push(json!({
                        "oldNum": (prefix + i + 1) as i64,
                        "kind": "del",
                        "text": *line,
                    }));
                }
                for (j, line) in b_mid.iter().enumerate() {
                    added += 1;
                    out.push(json!({
                        "newNum": (prefix + j + 1) as i64,
                        "kind": "add",
                        "text": *line,
                    }));
                }
            }

            let suf_old_start = a.len() - suffix;
            let suf_new_start = b.len() - suffix;
            for k in 0..suffix {
                out.push(json!({
                    "oldNum": (suf_old_start + k + 1) as i64,
                    "newNum": (suf_new_start + k + 1) as i64,
                    "kind": "ctx",
                    "text": a[suf_old_start + k],
                }));
            }

            if out.len() > MAX_DIFF_LINES {
                let is_chg: Vec<bool> = out
                    .iter()
                    .map(|v| matches!(v.get("kind").and_then(|k| k.as_str()), Some("add" | "del")))
                    .collect();
                if !is_chg.iter().any(|&c| c) {
                    let total_out = out.len();
                    out.truncate(MAX_DIFF_LINES);
                    out.push(json!({
                        "kind": "gap",
                        "text": format!("⋯ {} unchanged lines omitted ⋯", total_out - MAX_DIFF_LINES),
                    }));
                } else {
                    let mut keep = vec![false; out.len()];
                    for (idx, chg) in is_chg.iter().enumerate() {
                        if !chg {
                            continue;
                        }
                        let lo = idx.saturating_sub(3);
                        let hi = (idx + 3).min(out.len() - 1);
                        for k in &mut keep[lo..=hi] {
                            *k = true;
                        }
                    }
                    let total_out = out.len();
                    let mut compact: Vec<Value> = Vec::with_capacity(MAX_DIFF_LINES + 1);
                    let mut skipped = 0usize;
                    let mut truncated = false;
                    for (idx, item) in out.into_iter().enumerate() {
                        if keep[idx] {
                            if skipped > 0 {
                                compact.push(json!({
                                    "kind": "gap",
                                    "text": format!("⋯ {skipped} unchanged line{} omitted ⋯", if skipped == 1 { "" } else { "s" }),
                                }));
                                skipped = 0;
                            }
                            if compact.len() >= MAX_DIFF_LINES {
                                truncated = true;
                                break;
                            }
                            compact.push(item);
                        } else {
                            skipped += 1;
                        }
                    }
                    if truncated {
                        compact.push(json!({
                            "kind": "gap",
                            "text": format!("⋯ diff truncated ({total_out} total lines) ⋯"),
                        }));
                    } else if skipped > 0 {
                        compact.push(json!({
                            "kind": "gap",
                            "text": format!("⋯ {skipped} unchanged line{} omitted ⋯", if skipped == 1 { "" } else { "s" }),
                        }));
                    }
                    out = compact;
                }
            }

            attach_inline_word_diffs(&mut out);
            (added, removed, out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn myers_diff_emits_word_level_segments() {
        let old = "let count = 10;\nkeep();\n";
        let new = "let count = 42;\nkeep();\n";
        let (a, r, lines) = build_myers_diff_lines(Some(old), Some(new));
        assert_eq!((a, r), (1, 1));
        let del = lines.iter().find(|l| l["kind"] == "del").unwrap();
        let add = lines.iter().find(|l| l["kind"] == "add").unwrap();
        let d_segs = del["segs"].as_array().unwrap();
        let a_segs = add["segs"].as_array().unwrap();
        assert!(d_segs.iter().any(|s| s["kind"] == "del" && s["text"] == "10"));
        assert!(a_segs.iter().any(|s| s["kind"] == "add" && s["text"] == "42"));
    }
}
