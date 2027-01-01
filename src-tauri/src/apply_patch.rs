use crate::permissions::{self, PermissionLevel};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
enum PatchOpKind {
    Add { content: String },
    Delete,
    Update {
        move_to: Option<String>,
        hunks: Vec<PatchHunk>,
    },
}

#[derive(Debug, Clone)]
struct PatchFileOp {
    path: String,
    kind: PatchOpKind,
}

#[derive(Debug, Clone)]
struct PatchHunk {
    header: Option<String>,
    lines: Vec<HunkLine>,
}

#[derive(Debug, Clone)]
enum HunkLine {
    Context(String),
    Remove(String),
    Add(String),
}

#[derive(Debug, Clone)]
struct PreparedWrite {
    rel_path: String,
    abs_path: PathBuf,
    op_label: &'static str,
    new_bytes: Option<Vec<u8>>, // None = delete
    backup_bytes: Option<Vec<u8>>,
    delete_original_abs: Option<PathBuf>,
    delete_original_backup: Option<Vec<u8>>,
    added: usize,
    removed: usize,
}

fn resolve_target(workspace: Option<&str>, raw: &str) -> PathBuf {
    let p = Path::new(raw.trim());
    if p.is_absolute() {
        p.to_path_buf()
    } else if let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) {
        Path::new(ws).join(p)
    } else {
        p.to_path_buf()
    }
}

fn strip_diff_prefix(raw: &str) -> String {
    let t = raw.trim().trim_matches('"');
    let t = t.split('\t').next().unwrap_or(t).trim();
    if let Some(rest) = t.strip_prefix("a/") {
        rest.to_string()
    } else if let Some(rest) = t.strip_prefix("b/") {
        rest.to_string()
    } else {
        t.to_string()
    }
}

fn parse_structured_patch(input: &str) -> Result<Vec<PatchFileOp>, String> {
    let lines: Vec<&str> = input.lines().collect();
    let mut i = 0usize;
    while i < lines.len() && lines[i].trim().is_empty() {
        i += 1;
    }
    if i >= lines.len() || lines[i].trim() != "*** Begin Patch" {
        return Err("Structured patch must start with '*** Begin Patch'.".to_string());
    }
    i += 1;

    let mut ops: Vec<PatchFileOp> = Vec::new();
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed == "*** End Patch" {
            return Ok(ops);
        }
        if trimmed.is_empty() {
            i += 1;
            continue;
        }
        if let Some(path) = trimmed.strip_prefix("*** Add File:") {
            let path = path.trim().to_string();
            if path.is_empty() {
                return Err("Empty path in '*** Add File:'.".to_string());
            }
            i += 1;
            let mut added_lines: Vec<String> = Vec::new();
            while i < lines.len() && !lines[i].trim_start().starts_with("*** ") {
                let l = lines[i];
                if let Some(rest) = l.strip_prefix('+') {
                    added_lines.push(rest.to_string());
                } else {
                    return Err(format!(
                        "Expected '+' prefix inside '*** Add File: {path}', got: {l}"
                    ));
                }
                i += 1;
            }
            let content = if added_lines.is_empty() {
                String::new()
            } else {
                format!("{}\n", added_lines.join("\n"))
            };
            ops.push(PatchFileOp {
                path,
                kind: PatchOpKind::Add { content },
            });
            continue;
        }
        if let Some(path) = trimmed.strip_prefix("*** Delete File:") {
            let path = path.trim().to_string();
            if path.is_empty() {
                return Err("Empty path in '*** Delete File:'.".to_string());
            }
            ops.push(PatchFileOp {
                path,
                kind: PatchOpKind::Delete,
            });
            i += 1;
            continue;
        }
        if let Some(path) = trimmed.strip_prefix("*** Update File:") {
            let path = path.trim().to_string();
            if path.is_empty() {
                return Err("Empty path in '*** Update File:'.".to_string());
            }
            i += 1;
            let mut move_to: Option<String> = None;
            if i < lines.len() {
                if let Some(dest) = lines[i].trim().strip_prefix("*** Move to:") {
                    let d = dest.trim();
                    if !d.is_empty() {
                        move_to = Some(d.to_string());
                    }
                    i += 1;
                }
            }
            let mut hunks: Vec<PatchHunk> = Vec::new();
            let mut cur_hunk: Option<PatchHunk> = None;
            while i < lines.len() && !lines[i].trim_start().starts_with("*** ") {
                let l = lines[i];
                if l.trim_start().starts_with("@@") {
                    if let Some(h) = cur_hunk.take() {
                        if !h.lines.is_empty() {
                            hunks.push(h);
                        }
                    }
                    cur_hunk = Some(PatchHunk {
                        header: Some(l.trim().to_string()),
                        lines: Vec::new(),
                    });
                } else if l.starts_with("\\ No newline at end of file") {
                    // ignore marker
                } else if let Some(rest) = l.strip_prefix(' ') {
                    cur_hunk
                        .get_or_insert_with(|| PatchHunk {
                            header: None,
                            lines: Vec::new(),
                        })
                        .lines
                        .push(HunkLine::Context(rest.to_string()));
                } else if let Some(rest) = l.strip_prefix('-') {
                    cur_hunk
                        .get_or_insert_with(|| PatchHunk {
                            header: None,
                            lines: Vec::new(),
                        })
                        .lines
                        .push(HunkLine::Remove(rest.to_string()));
                } else if let Some(rest) = l.strip_prefix('+') {
                    cur_hunk
                        .get_or_insert_with(|| PatchHunk {
                            header: None,
                            lines: Vec::new(),
                        })
                        .lines
                        .push(HunkLine::Add(rest.to_string()));
                } else if l.is_empty() && cur_hunk.is_some() {
                    cur_hunk
                        .as_mut()
                        .unwrap()
                        .lines
                        .push(HunkLine::Context(String::new()));
                } else {
                    return Err(format!(
                        "Unexpected line inside '*** Update File: {path}': {l}"
                    ));
                }
                i += 1;
            }
            if let Some(h) = cur_hunk.take() {
                if !h.lines.is_empty() {
                    hunks.push(h);
                }
            }
            if hunks.is_empty() && move_to.is_none() {
                return Err(format!("No hunks found for '*** Update File: {path}'."));
            }
            ops.push(PatchFileOp {
                path,
                kind: PatchOpKind::Update { move_to, hunks },
            });
            continue;
        }
        return Err(format!("Unknown patch directive: {trimmed}"));
    }

    Err("Missing '*** End Patch' marker.".to_string())
}

fn parse_unified_diff(input: &str) -> Result<Vec<PatchFileOp>, String> {
    let lines: Vec<&str> = input.lines().collect();
    let mut i = 0usize;
    let mut ops: Vec<PatchFileOp> = Vec::new();

    while i < lines.len() {
        let l = lines[i];
        if l.starts_with("--- ") {
            let old_raw = strip_diff_prefix(&l[4..]);
            i += 1;
            if i >= lines.len() || !lines[i].starts_with("+++ ") {
                return Err(format!("Expected '+++ ' after '--- {old_raw}'."));
            }
            let new_raw = strip_diff_prefix(&lines[i][4..]);
            i += 1;
            let mut hunks: Vec<PatchHunk> = Vec::new();
            while i < lines.len() && lines[i].starts_with("@@") {
                let header = lines[i].trim().to_string();
                i += 1;
                let mut hlines: Vec<HunkLine> = Vec::new();
                while i < lines.len()
                    && !lines[i].starts_with("@@")
                    && !lines[i].starts_with("--- ")
                    && !lines[i].starts_with("diff --git ")
                {
                    let hl = lines[i];
                    if hl.starts_with("\\ No newline at end of file") {
                        // ignore
                    } else if let Some(rest) = hl.strip_prefix(' ') {
                        hlines.push(HunkLine::Context(rest.to_string()));
                    } else if let Some(rest) = hl.strip_prefix('-') {
                        hlines.push(HunkLine::Remove(rest.to_string()));
                    } else if let Some(rest) = hl.strip_prefix('+') {
                        hlines.push(HunkLine::Add(rest.to_string()));
                    } else if hl.is_empty() {
                        hlines.push(HunkLine::Context(String::new()));
                    } else {
                        break;
                    }
                    i += 1;
                }
                if !hlines.is_empty() {
                    hunks.push(PatchHunk {
                        header: Some(header),
                        lines: hlines,
                    });
                }
            }
            if old_raw == "/dev/null" {
                let mut added: Vec<String> = Vec::new();
                for h in hunks {
                    for hl in h.lines {
                        if let HunkLine::Add(s) = hl {
                            added.push(s);
                        }
                    }
                }
                let content = if added.is_empty() {
                    String::new()
                } else {
                    format!("{}\n", added.join("\n"))
                };
                ops.push(PatchFileOp {
                    path: new_raw,
                    kind: PatchOpKind::Add { content },
                });
            } else if new_raw == "/dev/null" {
                ops.push(PatchFileOp {
                    path: old_raw,
                    kind: PatchOpKind::Delete,
                });
            } else {
                if hunks.is_empty() {
                    return Err(format!("No hunks found for '{new_raw}'."));
                }
                let move_to = if old_raw != new_raw {
                    Some(new_raw)
                } else {
                    None
                };
                ops.push(PatchFileOp {
                    path: old_raw,
                    kind: PatchOpKind::Update { move_to, hunks },
                });
            }
            continue;
        }
        i += 1;
    }

    if ops.is_empty() {
        return Err("No valid patch operations found. Use structured '*** Begin Patch' or unified diff ('--- a/' / '+++ b/').".to_string());
    }
    Ok(ops)
}

fn find_hunk_position(
    file_lines: &[String],
    pattern: &[String],
    search_from: usize,
) -> Result<usize, String> {
    if pattern.is_empty() {
        return Ok(search_from.min(file_lines.len()));
    }
    if pattern.len() > file_lines.len() {
        return Err("Hunk context is longer than the target file.".to_string());
    }
    let last_start = file_lines.len() - pattern.len();

    // 1. Exact match from search_from onward
    for pos in search_from.min(last_start + 1)..=last_start {
        if file_lines[pos..pos + pattern.len()] == *pattern {
            return Ok(pos);
        }
    }
    // 2. Exact match anywhere (unique check)
    let exact_all: Vec<usize> = (0..=last_start)
        .filter(|&pos| file_lines[pos..pos + pattern.len()] == *pattern)
        .collect();
    if exact_all.len() == 1 {
        return Ok(exact_all[0]);
    }
    if exact_all.len() > 1 {
        return Err(format!(
            "Ambiguous hunk: matched {} locations in file. Include more context lines.",
            exact_all.len()
        ));
    }

    // 3. Trailing-whitespace-tolerant match (unique check)
    let trimmed_all: Vec<usize> = (0..=last_start)
        .filter(|&pos| {
            file_lines[pos..pos + pattern.len()]
                .iter()
                .zip(pattern.iter())
                .all(|(a, b)| a.trim_end() == b.trim_end())
        })
        .collect();
    if trimmed_all.len() == 1 {
        return Ok(trimmed_all[0]);
    }
    if trimmed_all.len() > 1 {
        return Err(format!(
            "Ambiguous hunk (whitespace-tolerant): matched {} locations.",
            trimmed_all.len()
        ));
    }

    let preview = pattern
        .iter()
        .take(3)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" | ");
    Err(format!("Hunk did not match target file near: {preview}"))
}

fn apply_hunks_in_memory(
    path: &str,
    raw_bytes: &[u8],
    hunks: &[PatchHunk],
) -> Result<(Vec<u8>, usize, usize), String> {
    let raw_str = String::from_utf8(raw_bytes.to_vec())
        .map_err(|_| format!("Cannot patch non-UTF-8 file: {path}"))?;
    let uses_crlf = raw_str.contains("\r\n");
    let had_trailing_nl = raw_str.ends_with('\n');

    let mut file_lines: Vec<String> = raw_str
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect();
    if had_trailing_nl && file_lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        file_lines.pop();
    }

    let mut search_from = 0usize;
    let mut total_added = 0usize;
    let mut total_removed = 0usize;

    for (h_idx, hunk) in hunks.iter().enumerate() {
        let mut old_block: Vec<String> = Vec::new();
        let mut new_block: Vec<String> = Vec::new();
        for hl in &hunk.lines {
            match hl {
                HunkLine::Context(s) => {
                    old_block.push(s.clone());
                    new_block.push(s.clone());
                }
                HunkLine::Remove(s) => {
                    old_block.push(s.clone());
                    total_removed += 1;
                }
                HunkLine::Add(s) => {
                    new_block.push(s.clone());
                    total_added += 1;
                }
            }
        }
        let pos = find_hunk_position(&file_lines, &old_block, search_from).map_err(|e| {
            let hdr = hunk.header.as_deref().unwrap_or("@@");
            format!("{path} hunk #{} ({hdr}): {e}", h_idx + 1)
        })?;
        let end = pos + old_block.len();
        file_lines.splice(pos..end, new_block.iter().cloned());
        search_from = pos + new_block.len();
    }

    let sep = if uses_crlf { "\r\n" } else { "\n" };
    let mut out = file_lines.join(sep);
    if had_trailing_nl || !out.is_empty() {
        out.push_str(sep);
    }
    Ok((out.into_bytes(), total_added, total_removed))
}

fn rollback_writes(applied: &[PreparedWrite], created_dirs: &[PathBuf]) {
    for pw in applied.iter().rev() {
        match &pw.backup_bytes {
            Some(prev) => {
                let _ = std::fs::write(&pw.abs_path, prev);
            }
            None => {
                let _ = std::fs::remove_file(&pw.abs_path);
            }
        }
        if let Some(orig) = &pw.delete_original_abs {
            if let Some(prev) = &pw.delete_original_backup {
                let _ = std::fs::write(orig, prev);
            }
        }
    }
    for dir in created_dirs.iter().rev() {
        let _ = std::fs::remove_dir(dir);
    }
}

fn same_abs_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().replace('\\', "/").to_lowercase()
            == b.to_string_lossy().replace('\\', "/").to_lowercase()
    } else {
        a == b
    }
}

pub struct AppliedFileDiff {
    pub abs_path: PathBuf,
    pub old_text: Option<String>,
    pub new_text: Option<String>,
}

pub fn apply_patch(
    patch_text: &str,
    workspace_path: Option<&str>,
    perm: PermissionLevel,
    dry_run: bool,
) -> Result<Value, String> {
    let exe = std::env::current_exe().ok();
    apply_patch_with_diffs_guarded(
        patch_text,
        workspace_path,
        perm,
        dry_run,
        &crate::db::resolve_data_dir(),
        exe.as_deref(),
    )
    .map(|(v, _)| v)
}

pub fn apply_patch_with_diffs(
    patch_text: &str,
    workspace_path: Option<&str>,
    perm: PermissionLevel,
    dry_run: bool,
) -> Result<(Value, Vec<AppliedFileDiff>), String> {
    let exe = std::env::current_exe().ok();
    apply_patch_with_diffs_guarded(
        patch_text,
        workspace_path,
        perm,
        dry_run,
        &crate::db::resolve_data_dir(),
        exe.as_deref(),
    )
}

pub fn apply_patch_with_diffs_guarded(
    patch_text: &str,
    workspace_path: Option<&str>,
    perm: PermissionLevel,
    dry_run: bool,
    data_dir: &Path,
    app_exe: Option<&Path>,
) -> Result<(Value, Vec<AppliedFileDiff>), String> {
    let trimmed = patch_text.trim();
    if trimmed.is_empty() {
        return Err("patch text is required.".to_string());
    }
    let ops = if trimmed.contains("*** Begin Patch") {
        parse_structured_patch(trimmed)?
    } else {
        parse_unified_diff(trimmed)?
    };

    // Deduplicate/stage in memory so multiple ops touching the same file compose cleanly.
    let mut virtual_fs: HashMap<PathBuf, Option<Vec<u8>>> = HashMap::new();
    let mut prepared: Vec<PreparedWrite> = Vec::new();

    for op in &ops {
        let src_abs = resolve_target(workspace_path, &op.path);
        permissions::check_write_path(&src_abs, workspace_path, perm)?;
        crate::self_repo_guard::check_sensitive_target(&src_abs, data_dir, app_exe)?;

        match &op.kind {
            PatchOpKind::Add { content } => {
                let prev = match virtual_fs.get(&src_abs) {
                    Some(v) => v.clone(),
                    None => std::fs::read(&src_abs).ok(),
                };
                let new_bytes = content.as_bytes().to_vec();
                let added = content.lines().count();
                virtual_fs.insert(src_abs.clone(), Some(new_bytes.clone()));
                prepared.push(PreparedWrite {
                    rel_path: op.path.clone(),
                    abs_path: src_abs,
                    op_label: "add",
                    new_bytes: Some(new_bytes),
                    backup_bytes: prev,
                    delete_original_abs: None,
                    delete_original_backup: None,
                    added,
                    removed: 0,
                });
            }
            PatchOpKind::Delete => {
                let existing = match virtual_fs.get(&src_abs) {
                    Some(Some(b)) => b.clone(),
                    Some(None) => return Err(format!("Cannot delete '{}': already deleted.", op.path)),
                    None => std::fs::read(&src_abs)
                        .map_err(|e| format!("Cannot delete '{}': {e}", op.path))?,
                };
                let removed = String::from_utf8_lossy(&existing).lines().count();
                virtual_fs.insert(src_abs.clone(), None);
                prepared.push(PreparedWrite {
                    rel_path: op.path.clone(),
                    abs_path: src_abs,
                    op_label: "delete",
                    new_bytes: None,
                    backup_bytes: Some(existing),
                    delete_original_abs: None,
                    delete_original_backup: None,
                    added: 0,
                    removed,
                });
            }
            PatchOpKind::Update { move_to, hunks } => {
                let existing = match virtual_fs.get(&src_abs) {
                    Some(Some(b)) => b.clone(),
                    Some(None) => return Err(format!("Cannot update '{}': file was deleted.", op.path)),
                    None => std::fs::read(&src_abs)
                        .map_err(|e| format!("Cannot read '{}': {e}", op.path))?,
                };
                let (new_bytes, added, removed) = if hunks.is_empty() {
                    (existing.clone(), 0, 0)
                } else {
                    apply_hunks_in_memory(&op.path, &existing, hunks)?
                };
                if let Some(dest_rel) = move_to {
                    let dest_abs = resolve_target(workspace_path, dest_rel);
                    permissions::check_write_path(&dest_abs, workspace_path, perm)?;
                    crate::self_repo_guard::check_sensitive_target(&dest_abs, data_dir, app_exe)?;
                    let dest_backup = match virtual_fs.get(&dest_abs) {
                        Some(v) => v.clone(),
                        None => std::fs::read(&dest_abs).ok(),
                    };
                    virtual_fs.insert(src_abs.clone(), None);
                    virtual_fs.insert(dest_abs.clone(), Some(new_bytes.clone()));
                    prepared.push(PreparedWrite {
                        rel_path: dest_rel.clone(),
                        abs_path: dest_abs,
                        op_label: "move",
                        new_bytes: Some(new_bytes),
                        backup_bytes: dest_backup,
                        delete_original_abs: Some(src_abs),
                        delete_original_backup: Some(existing),
                        added,
                        removed,
                    });
                } else {
                    virtual_fs.insert(src_abs.clone(), Some(new_bytes.clone()));
                    prepared.push(PreparedWrite {
                        rel_path: op.path.clone(),
                        abs_path: src_abs,
                        op_label: "update",
                        new_bytes: Some(new_bytes),
                        backup_bytes: Some(existing),
                        delete_original_abs: None,
                        delete_original_backup: None,
                        added,
                        removed,
                    });
                }
            }
        }
    }

    let total_added: usize = prepared.iter().map(|p| p.added).sum();
    let total_removed: usize = prepared.iter().map(|p| p.removed).sum();
    let summary_files: Vec<Value> = prepared
        .iter()
        .map(|p| {
            json!({
                "path": p.rel_path,
                "operation": p.op_label,
                "added": p.added,
                "removed": p.removed,
            })
        })
        .collect();

    if dry_run {
        return Ok((
            json!({
                "ok": true,
                "dryRun": true,
                "filesChanged": summary_files.len(),
                "added": total_added,
                "removed": total_removed,
                "files": summary_files,
            }),
            Vec::new(),
        ));
    }

    let mut applied: Vec<PreparedWrite> = Vec::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    for pw in prepared {
        let step_res: Result<(), String> = (|| {
            match &pw.new_bytes {
                Some(bytes) => {
                    if let Some(parent) = pw.abs_path.parent() {
                        let mut missing = Vec::new();
                        let mut cur = parent;
                        while !cur.exists() {
                            missing.push(cur.to_path_buf());
                            let Some(up) = cur.parent() else { break };
                            cur = up;
                        }
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("mkdir failed for '{}': {e}", pw.rel_path))?;
                        for d in missing.into_iter().rev() {
                            if !created_dirs.contains(&d) {
                                created_dirs.push(d);
                            }
                        }
                    }
                    std::fs::write(&pw.abs_path, bytes)
                        .map_err(|e| format!("write failed for '{}': {e}", pw.rel_path))?;
                }
                None => {
                    std::fs::remove_file(&pw.abs_path)
                        .map_err(|e| format!("delete failed for '{}': {e}", pw.rel_path))?;
                }
            }
            if let Some(orig) = &pw.delete_original_abs {
                if !same_abs_path(orig, &pw.abs_path) && orig.exists() {
                    std::fs::remove_file(orig)
                        .map_err(|e| format!("remove old path failed: {e}"))?;
                }
            }
            Ok(())
        })();
        if let Err(err) = step_res {
            rollback_writes(&applied, &created_dirs);
            return Err(format!("Patch rolled back atomically: {err}"));
        }
        applied.push(pw);
    }

    let mut diffs: Vec<AppliedFileDiff> = Vec::with_capacity(applied.len());
    for pw in applied {
        if let Some(orig) = pw.delete_original_abs {
            if !same_abs_path(&orig, &pw.abs_path) {
                diffs.push(AppliedFileDiff {
                    abs_path: orig,
                    old_text: pw
                        .delete_original_backup
                        .and_then(|b| String::from_utf8(b).ok()),
                    new_text: None,
                });
            }
        }
        diffs.push(AppliedFileDiff {
            abs_path: pw.abs_path,
            old_text: pw.backup_bytes.and_then(|b| String::from_utf8(b).ok()),
            new_text: pw.new_bytes.and_then(|b| String::from_utf8(b).ok()),
        });
    }

    Ok((
        json!({
            "ok": true,
            "dryRun": false,
            "filesChanged": summary_files.len(),
            "added": total_added,
            "removed": total_removed,
            "files": summary_files,
        }),
        diffs,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_ws(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zeto-patch-{tag}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn structured_multi_hunk_atomic_add_update_move_delete() {
        let ws = temp_ws("structured");
        let ws_str = ws.to_string_lossy().to_string();
        std::fs::write(ws.join("a.txt"), "line1\r\nline2\r\nline3\r\nline4\r\nline5\r\n").unwrap();
        std::fs::write(ws.join("old.txt"), "remove me\n").unwrap();

        let patch = "\
*** Begin Patch
*** Update File: a.txt
@@
 line1
-line2
+line2_updated
 line3
@@
 line4
-line5
+line5_updated
*** Add File: sub/new.txt
+hello world
+second line
*** Delete File: old.txt
*** End Patch";

        let dry = apply_patch(patch, Some(&ws_str), PermissionLevel::Standard, true).unwrap();
        assert_eq!(dry["dryRun"], json!(true));
        assert_eq!(dry["filesChanged"], json!(3));
        assert!(ws.join("old.txt").exists());

        let res = apply_patch(patch, Some(&ws_str), PermissionLevel::Standard, false).unwrap();
        assert_eq!(res["ok"], json!(true));
        assert_eq!(res["added"], json!(4));
        assert_eq!(res["removed"], json!(3));

        // CRLF preserved!
        let a_after = std::fs::read_to_string(ws.join("a.txt")).unwrap();
        assert_eq!(a_after, "line1\r\nline2_updated\r\nline3\r\nline4\r\nline5_updated\r\n");
        assert_eq!(std::fs::read_to_string(ws.join("sub/new.txt")).unwrap(), "hello world\nsecond line\n");
        assert!(!ws.join("old.txt").exists());

        let _ = std::fs::remove_dir_all(ws);
    }

    #[test]
    fn atomic_failure_leaves_all_files_untouched() {
        let ws = temp_ws("atomic");
        let ws_str = ws.to_string_lossy().to_string();
        std::fs::write(ws.join("one.txt"), "alpha\nbeta\n").unwrap();
        std::fs::write(ws.join("two.txt"), "gamma\ndelta\n").unwrap();

        let bad = "\
*** Begin Patch
*** Update File: one.txt
@@
-alpha
+ALPHA
*** Update File: two.txt
@@
-NO_SUCH_LINE
+DELTA
*** End Patch";

        assert!(apply_patch(bad, Some(&ws_str), PermissionLevel::Standard, false).is_err());
        assert_eq!(std::fs::read_to_string(ws.join("one.txt")).unwrap(), "alpha\nbeta\n");
        assert_eq!(std::fs::read_to_string(ws.join("two.txt")).unwrap(), "gamma\ndelta\n");
        let _ = std::fs::remove_dir_all(ws);
    }

    #[test]
    fn unified_diff_and_workspace_escape_blocked() {
        let ws = temp_ws("udiff");
        let ws_str = ws.to_string_lossy().to_string();
        std::fs::write(ws.join("main.rs"), "fn main() {\n    println!(\"hi\");\n}\n").unwrap();

        let udiff = "\
--- a/main.rs
+++ b/main.rs
@@ -1,3 +1,3 @@
 fn main() {
-    println!(\"hi\");
+    println!(\"hello\");
 }";
        let res = apply_patch(udiff, Some(&ws_str), PermissionLevel::Standard, false).unwrap();
        assert_eq!(res["ok"], json!(true));
        assert!(std::fs::read_to_string(ws.join("main.rs")).unwrap().contains("hello"));

        let escape = "*** Begin Patch\n*** Add File: ../evil.txt\n+nope\n*** End Patch";
        assert!(apply_patch(escape, Some(&ws_str), PermissionLevel::Standard, false).is_err());

        let data_dir = temp_ws("datadir");
        let db_file = data_dir.join("zeto.redb");
        std::fs::write(&db_file, b"db").unwrap();
        let attack = format!(
            "*** Begin Patch\n*** Delete File: {}\n*** End Patch",
            db_file.display()
        );
        assert!(apply_patch_with_diffs_guarded(
            &attack,
            Some(&ws_str),
            PermissionLevel::Full,
            false,
            &data_dir,
            None,
        )
        .is_err());
        assert!(db_file.exists());
        let _ = std::fs::remove_dir_all(data_dir);
        let _ = std::fs::remove_dir_all(ws);
    }
}
