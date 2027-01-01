use super::*;

impl LlmService {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn execute_fs_and_system_tool(
        &self,
        name: &str,
        args: &Value,
        workspace_path: Option<&str>,
        ws_effective: &str,
        perm: crate::permissions::PermissionLevel,
        permission_level: &str,
        browser_enabled: bool,
        computer_enabled: bool,
        step_id: &str,
        started: Instant,
    ) -> (Value, Value) {
        match name {
            "list_files" => {
                let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let dir = resolve_ws_path(workspace_path, rel);
                if let Err(reason) = crate::permissions::check_read_path(&dir, Some(ws_effective), perm) {
                    let result = json!({ "ok": false, "blocked": true, "permissionLevel": perm.as_str(), "path": dir.to_string_lossy(), "error": reason });
                    let step = json!({ "id": step_id, "kind": "tool", "label": format!("Blocked: list_files ({})", dir.to_string_lossy()), "detail": reason, "duration": "0ms" });
                    return (result, step);
                }
                let result = match std::fs::read_dir(&dir) {
                    Ok(rd) => {
                        let mut entries: Vec<String> = Vec::new();
                        for entry in rd.flatten().take(120) {
                            let fname = entry.file_name().to_string_lossy().to_string();
                            if fname == "node_modules" || fname == ".git" || fname == "target" {
                                entries.push(format!("[DIR]  {fname}/"));
                                continue;
                            }
                            let ftype = entry.file_type().ok();
                            let meta = entry.metadata().ok();
                            #[cfg(windows)]
                            let is_junction = {
                                use std::os::windows::fs::MetadataExt;
                                std::fs::symlink_metadata(entry.path())
                                    .ok()
                                    .map(|sm| (sm.file_attributes() & 0x0400) != 0)
                                    .unwrap_or(false)
                            };
                            #[cfg(not(windows))]
                            let is_junction = false;
                            if ftype.as_ref().map(|t| t.is_dir()).unwrap_or(false)
                                || meta.as_ref().map(|m| m.is_dir()).unwrap_or(false)
                            {
                                entries.push(format!("[DIR]  {fname}/"));
                            } else if is_junction || ftype.as_ref().map(|t| t.is_symlink()).unwrap_or(false) {
                                entries.push(format!("[LINK] {fname}/"));
                            } else {
                                let sz = meta.map(|m| m.len()).unwrap_or(0);
                                entries.push(format!("[FILE] {fname} ({sz} bytes)"));
                            }
                        }
                        entries.sort();
                        json!({ "ok": true, "path": dir.to_string_lossy(), "count": entries.len(), "entries": entries })
                    }
                    Err(e) => json!({ "ok": false, "path": dir.to_string_lossy(), "error": e.to_string() }),
                };
                let dur = format!("{}ms", started.elapsed().as_millis());
                let count = result.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Listed files in {}", dir.to_string_lossy()),
                    "detail": format!("{count} items"),
                    "duration": dur
                });
                (result, step)
            }
            "glob_files" => {
                let pattern = args.get("pattern").and_then(|v| v.as_str()).unwrap_or("").trim();
                let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let max_results = args.get("max_results").and_then(|v| v.as_u64()).unwrap_or(100).clamp(1, 200) as usize;
                let root = resolve_ws_path(workspace_path, rel);
                if let Err(reason) = crate::permissions::check_read_path(&root, Some(ws_effective), perm) {
                    let result = json!({ "ok": false, "blocked": true, "permissionLevel": perm.as_str(), "path": root.to_string_lossy(), "error": reason });
                    let step = json!({ "id": step_id, "kind": "tool", "label": format!("Blocked: glob_files ({rel})"), "detail": reason, "duration": "0ms" });
                    return (result, step);
                }
                let result = if pattern.is_empty() {
                    json!({ "ok": false, "error": "Provide a non-empty glob `pattern` (e.g. '**/*.rs', '*.tsx')." })
                } else {
                    const SKIP_DIRS: &[&str] = &[
                        ".git", "node_modules", "target", "dist", "build", ".next", ".turbo",
                        "ZetTarget", "venv", ".venv", "site-packages", "__pycache__", "AppData",
                        ".cargo", ".rustup",
                    ];
                    let norm_pat = pattern.replace('\\', "/");
                    let match_name_only = !norm_pat.contains('/');
                    let mut stack = vec![root.clone()];
                    let mut files: Vec<String> = Vec::new();
                    let mut scanned = 0usize;
                    let mut truncated = false;
                    while let Some(cur) = stack.pop() {
                        if files.len() >= max_results || scanned >= 8_000 {
                            truncated = true;
                            break;
                        }
                        let Ok(meta) = std::fs::symlink_metadata(&cur) else { continue };
                        if meta.file_type().is_symlink() && crate::permissions::check_read_path(&cur, Some(ws_effective), perm).is_err() {
                            continue;
                        }
                        if meta.is_dir() {
                            if cur != root && cur.join("pyvenv.cfg").is_file() {
                                continue;
                            }
                            if let Ok(rd) = std::fs::read_dir(&cur) {
                                for ent in rd.flatten() {
                                    let p = ent.path();
                                    let fname = ent.file_name().to_string_lossy().to_string();
                                    if p.is_dir()
                                        && (SKIP_DIRS.contains(&fname.as_str())
                                            || p.join("pyvenv.cfg").is_file())
                                    {
                                        continue;
                                    }
                                    stack.push(p);
                                }
                            }
                        } else if meta.is_file() {
                            scanned += 1;
                            let rel_str = cur.strip_prefix(&root).unwrap_or(&cur).to_string_lossy().replace('\\', "/");
                            let fname = cur.file_name().and_then(|s| s.to_str()).unwrap_or("");
                            let target = if match_name_only { fname } else { rel_str.as_str() };
                            let pat_check = norm_pat.strip_prefix("**/").unwrap_or(&norm_pat);
                            let matched = hooks::matches_tool(&norm_pat, target)
                                || (norm_pat.starts_with("**/") && (hooks::matches_tool(pat_check, fname) || hooks::matches_tool(pat_check, &rel_str)));
                            if matched {
                                files.push(rel_str);
                            }
                        }
                    }
                    files.sort();
                    json!({
                        "ok": true,
                        "pattern": pattern,
                        "path": root.to_string_lossy(),
                        "count": files.len(),
                        "filesScanned": scanned,
                        "elapsedMs": started.elapsed().as_millis() as u64,
                        "truncated": truncated,
                        "files": files
                    })
                };
                let count = result.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Glob `{}`", pattern.chars().take(50).collect::<String>()),
                    "detail": format!("{count} file{}", if count == 1 { "" } else { "s" }),
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "read_file" => {
                let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let file_path = resolve_ws_path(workspace_path, raw_path);
                if let Err(reason) = crate::permissions::check_read_path(&file_path, Some(ws_effective), perm) {
                    let result = json!({ "ok": false, "blocked": true, "permissionLevel": perm.as_str(), "path": file_path.to_string_lossy(), "error": reason });
                    let step = json!({ "id": step_id, "kind": "tool", "label": format!("Blocked: read_file ({raw_path})"), "detail": reason, "duration": "0ms" });
                    return (result, step);
                }
                let start_line = args.get("start_line").and_then(|v| v.as_u64()).unwrap_or(1).max(1) as usize;
                let end_line = args.get("end_line").and_then(|v| v.as_u64()).map(|n| n as usize);
                let result = match std::fs::read_to_string(&file_path) {
                    Ok(text) => {
                        let lines: Vec<&str> = text.lines().collect();
                        let total = lines.len();
                        let end = end_line.unwrap_or(total).min(total).min(start_line.saturating_add(300));
                        let mut snippet = String::new();
                        for (idx, line) in lines.iter().enumerate() {
                            let ln = idx + 1;
                            if ln >= start_line && ln <= end {
                                snippet.push_str(&format!("{ln}: {line}\n"));
                                if snippet.len() > 20_000 {
                                    snippet.push_str("... [truncated]\n");
                                    break;
                                }
                            }
                        }
                        json!({ "ok": true, "path": file_path.to_string_lossy(), "totalLines": total, "content": snippet })
                    }
                    Err(e) => json!({ "ok": false, "path": file_path.to_string_lossy(), "error": e.to_string() }),
                };
                let dur = format!("{}ms", started.elapsed().as_millis());
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Read {}", raw_path),
                    "detail": file_path.to_string_lossy(),
                    "duration": dur
                });
                (result, step)
            }
            "write_file" => {
                let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
                let file_path = resolve_ws_path(workspace_path, raw_path);
                if let Err(reason) = crate::permissions::check_write_path(&file_path, Some(ws_effective), perm) {
                    let result = json!({ "ok": false, "blocked": true, "permissionLevel": perm.as_str(), "path": file_path.to_string_lossy(), "error": reason });
                    let step = json!({ "id": step_id, "kind": "tool", "label": format!("Blocked: write_file ({raw_path})"), "detail": reason, "duration": "0ms" });
                    return (result, step);
                }
                let app_exe = std::env::current_exe().ok();
                if let Err(reason) = crate::self_repo_guard::check_sensitive_target(&file_path, &self.db.data_dir, app_exe.as_deref()) {
                    let result = json!({ "ok": false, "blocked": true, "permissionLevel": perm.as_str(), "path": file_path.to_string_lossy(), "error": reason });
                    let step = json!({ "id": step_id, "kind": "tool", "label": format!("Blocked: write_file ({raw_path})"), "detail": reason, "duration": "0ms" });
                    return (result, step);
                }
                let old_snap = crate::edit_diffs::read_existing_file_snapshot(&file_path);
                let old_text = old_snap
                    .as_ref()
                    .ok()
                    .and_then(|o| o.as_deref())
                    .and_then(|b| std::str::from_utf8(b).ok());
                let (added, removed) =
                    crate::edit_diffs::diff_line_counts(old_text, Some(content));
                let result = if permission_level.eq_ignore_ascii_case("sandbox") {
                    json!({ "ok": false, "error": "Blocked in Sandbox mode. Switch permission to Standard or Full to write files." })
                } else {
                    if let Some(parent) = file_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    match std::fs::write(&file_path, content) {
                        Ok(()) => {
                            if let Ok(ref prev_opt) = old_snap {
                                crate::edit_diffs::record_file_edit_bytes(
                                    &self.db,
                                    ws_effective,
                                    &file_path,
                                    prev_opt.as_deref(),
                                    Some(content.as_bytes()),
                                );
                            }
                            let norm_path = if cfg!(windows) {
                                file_path.to_string_lossy().replace('/', "\\")
                            } else {
                                file_path.to_string_lossy().to_string()
                            };
                            json!({ "ok": true, "path": norm_path, "bytesWritten": content.len(), "added": added, "removed": removed })
                        }
                        Err(e) => json!({ "ok": false, "error": e.to_string() }),
                    }
                };
                let dur = format!("{}ms", started.elapsed().as_millis());
                let ok = result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let step = if ok {
                    json!({
                        "id": step_id,
                        "kind": "edit",
                        "label": format!("Edited {}", raw_path),
                        "file": raw_path,
                        "added": added,
                        "removed": removed,
                        "detail": format!("+{added} -{removed} lines · {} bytes", content.len()),
                        "duration": dur
                    })
                } else {
                    json!({
                        "id": step_id,
                        "kind": "tool",
                        "label": format!("write_file failed: {}", raw_path),
                        "detail": result.get("error").and_then(|v| v.as_str()).unwrap_or("Write failed"),
                        "duration": dur
                    })
                };
                (result, step)
            }
            "delete_file" => {
                let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
                if raw_path.is_empty() {
                    return (
                        json!({ "ok": false, "error": "Provide a file path to delete." }),
                        json!({ "id": step_id, "kind": "tool", "label": "delete_file failed", "detail": "Missing path", "duration": "0ms" }),
                    );
                }
                let file_path = resolve_ws_path(workspace_path, raw_path);
                if let Err(reason) = crate::permissions::check_write_path(&file_path, Some(ws_effective), perm) {
                    return (
                        json!({ "ok": false, "blocked": true, "permissionLevel": perm.as_str(), "path": file_path.to_string_lossy(), "error": reason }),
                        json!({ "id": step_id, "kind": "tool", "label": format!("Blocked: delete_file ({raw_path})"), "detail": reason, "duration": "0ms" }),
                    );
                }
                let app_exe = std::env::current_exe().ok();
                if let Err(reason) = crate::self_repo_guard::check_sensitive_target(&file_path, &self.db.data_dir, app_exe.as_deref()) {
                    return (
                        json!({ "ok": false, "blocked": true, "permissionLevel": perm.as_str(), "path": file_path.to_string_lossy(), "error": reason }),
                        json!({ "id": step_id, "kind": "tool", "label": format!("Blocked: delete_file ({raw_path})"), "detail": reason, "duration": "0ms" }),
                    );
                }
                let dur = format!("{}ms", started.elapsed().as_millis());
                let res = match std::fs::symlink_metadata(&file_path) {
                    Ok(meta) if meta.is_dir() => match std::fs::remove_dir(&file_path) {
                        Ok(()) => (
                            json!({ "ok": true, "deleted": true, "kind": "dir", "path": file_path.to_string_lossy() }),
                            json!({ "id": step_id, "kind": "tool", "label": format!("Deleted folder {raw_path}"), "detail": file_path.to_string_lossy(), "duration": dur }),
                        ),
                        Err(e) => (
                            json!({ "ok": false, "deleted": false, "path": file_path.to_string_lossy(), "error": format!("Failed to remove directory (only empty directories are deleted): {e}") }),
                            json!({ "id": step_id, "kind": "tool", "label": format!("delete_file failed ({raw_path})"), "detail": e.to_string(), "duration": dur }),
                        ),
                    },
                    Ok(meta) => {
                        let old_bytes = if meta.len() <= crate::edit_diffs::MAX_VAULT_BYTES {
                            std::fs::read(&file_path).ok()
                        } else {
                            None
                        };
                        match std::fs::remove_file(&file_path) {
                            Ok(()) => {
                                crate::edit_diffs::record_file_edit_bytes(
                                    &self.db,
                                    ws_effective,
                                    &file_path,
                                    old_bytes.as_deref(),
                                    None,
                                );
                                let del_lines = old_bytes
                                    .as_deref()
                                    .and_then(|b| std::str::from_utf8(b).ok())
                                    .map(|s| s.lines().count())
                                    .unwrap_or(0);
                                (
                                    json!({ "ok": true, "deleted": true, "kind": "file", "path": file_path.to_string_lossy() }),
                                    json!({ "id": step_id, "kind": "edit", "label": format!("Deleted {raw_path}"), "file": raw_path, "added": 0, "removed": del_lines, "duration": dur }),
                                )
                            }
                            Err(e) => (
                                json!({ "ok": false, "deleted": false, "path": file_path.to_string_lossy(), "error": format!("Failed to delete file: {e}") }),
                                json!({ "id": step_id, "kind": "tool", "label": format!("delete_file failed ({raw_path})"), "detail": e.to_string(), "duration": dur }),
                            ),
                        }
                    },
                    Err(e) => (
                        json!({ "ok": false, "deleted": false, "path": file_path.to_string_lossy(), "error": format!("Path not found or inaccessible: {e}") }),
                        json!({ "id": step_id, "kind": "tool", "label": format!("delete_file failed ({raw_path})"), "detail": e.to_string(), "duration": dur }),
                    ),
                };
                return res;
            }
            "edit_file" => {
                let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let target_raw = args
                    .get("target")
                    .or_else(|| args.get("old_string"))
                    .or_else(|| args.get("old_text"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let replacement_raw = args
                    .get("replacement")
                    .or_else(|| args.get("new_string"))
                    .or_else(|| args.get("new_text"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let replace_all = args.get("replace_all").and_then(|v| v.as_bool()).unwrap_or(false);
                let file_path = resolve_ws_path(workspace_path, raw_path);
                if let Err(reason) = crate::permissions::check_write_path(&file_path, Some(ws_effective), perm) {
                    let result = json!({ "ok": false, "blocked": true, "permissionLevel": perm.as_str(), "path": file_path.to_string_lossy(), "error": reason });
                    let step = json!({ "id": step_id, "kind": "tool", "label": format!("Blocked: edit_file ({raw_path})"), "detail": reason, "duration": "0ms" });
                    return (result, step);
                }
                let app_exe = std::env::current_exe().ok();
                if let Err(reason) = crate::self_repo_guard::check_sensitive_target(&file_path, &self.db.data_dir, app_exe.as_deref()) {
                    let result = json!({ "ok": false, "blocked": true, "permissionLevel": perm.as_str(), "path": file_path.to_string_lossy(), "error": reason });
                    let step = json!({ "id": step_id, "kind": "tool", "label": format!("Blocked: edit_file ({raw_path})"), "detail": reason, "duration": "0ms" });
                    return (result, step);
                }
                let mut added = 0usize;
                let mut removed = 0usize;
                let detail: String;
                let result = if target_raw.is_empty() {
                    detail = "Empty target".to_string();
                    json!({ "ok": false, "error": "Provide a non-empty `target` string to replace." })
                } else {
                    match std::fs::read_to_string(&file_path) {
                        Ok(text) => {
                            let (needle, repl) = if text.contains(target_raw) {
                                (target_raw.to_string(), replacement_raw.to_string())
                            } else if text.contains("\r\n") && !target_raw.contains("\r\n") {
                                (target_raw.replace('\n', "\r\n"), replacement_raw.replace('\n', "\r\n"))
                            } else {
                                (target_raw.to_string(), replacement_raw.to_string())
                            };
                            let count = text.matches(&needle).count();
                            if count == 0 {
                                detail = "Target not found".to_string();
                                json!({ "ok": false, "path": file_path.to_string_lossy(), "error": "Target text not found in file." })
                            } else if count > 1 && !replace_all {
                                detail = format!("Ambiguous ({count} matches)");
                                json!({ "ok": false, "path": file_path.to_string_lossy(), "matches": count, "error": format!("Target text matched {count} times; provide more surrounding context or set replace_all=true.") })
                            } else {
                                let updated = if replace_all {
                                    text.replace(&needle, &repl)
                                } else {
                                    text.replacen(&needle, &repl, 1)
                                };
                                let applied = if replace_all { count } else { 1 };
                                let (diff_add, diff_rem) =
                                    crate::edit_diffs::diff_line_counts(Some(&text), Some(&updated));
                                added = diff_add;
                                removed = diff_rem;
                                if added == 0 && removed == 0 && needle != repl {
                                    added = applied;
                                    removed = applied;
                                }
                                match std::fs::write(&file_path, &updated) {
                                    Ok(()) => {
                                        crate::edit_diffs::record_file_edit(
                                            &self.db,
                                            ws_effective,
                                            &file_path,
                                            Some(&text),
                                            Some(&updated),
                                        );
                                        let norm_path = if cfg!(windows) {
                                            file_path.to_string_lossy().replace('/', "\\")
                                        } else {
                                            file_path.to_string_lossy().to_string()
                                        };
                                        detail = format!("+{added} -{removed} lines · {applied} replacement{}", if applied == 1 { "" } else { "s" });
                                        json!({ "ok": true, "path": norm_path, "replacements": applied, "added": added, "removed": removed, "bytesWritten": updated.len() })
                                    }
                                    Err(e) => {
                                        detail = e.to_string();
                                        json!({ "ok": false, "error": e.to_string() })
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            detail = e.to_string();
                            json!({ "ok": false, "path": file_path.to_string_lossy(), "error": e.to_string() })
                        }
                    }
                };
                let ok = result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let step = json!({
                    "id": step_id,
                    "kind": if ok { "edit" } else { "tool" },
                    "label": if ok { format!("Edited {raw_path}") } else { format!("Edit failed: {raw_path}") },
                    "file": raw_path,
                    "added": added,
                    "removed": removed,
                    "detail": detail,
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "grep_search" => {
                let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let use_regex = args.get("regex").and_then(|v| v.as_bool()).unwrap_or(false);
                let case_insensitive = args.get("case_insensitive").and_then(|v| v.as_bool()).unwrap_or(false);
                let glob_filter = args.get("glob").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
                let max_results = args.get("max_results").and_then(|v| v.as_u64()).unwrap_or(50).clamp(1, 200) as usize;
                let root = resolve_ws_path(workspace_path, rel);
                if let Err(reason) = crate::permissions::check_read_path(&root, Some(ws_effective), perm) {
                    let result = json!({ "ok": false, "blocked": true, "permissionLevel": perm.as_str(), "path": root.to_string_lossy(), "error": reason });
                    let step = json!({ "id": step_id, "kind": "tool", "label": format!("Blocked: grep_search ({rel})"), "detail": reason, "duration": "0ms" });
                    return (result, step);
                }
                let result = if query.is_empty() {
                    json!({ "ok": false, "error": "Provide a non-empty `query` string." })
                } else {
                    let compiled_re = if use_regex {
                        regex::RegexBuilder::new(query).case_insensitive(case_insensitive).build()
                    } else {
                        regex::RegexBuilder::new(&regex::escape(query)).case_insensitive(case_insensitive).build()
                    };
                    match compiled_re {
                        Err(e) => json!({ "ok": false, "error": format!("Invalid pattern: {e}") }),
                        Ok(re) => {
                            let mut matches: Vec<Value> = Vec::new();
                            let mut stack: Vec<std::path::PathBuf> = vec![root.clone()];
                            let mut scanned = 0usize;
                            let mut truncated = false;
                            let ws_path = std::path::Path::new(ws_effective);
                            const SKIP_DIRS: &[&str] = &[".git", "node_modules", "target", "dist", "build", ".next", ".turbo", "ZetTarget"];
                            const MAX_FILES: usize = 4_000;
                            const MAX_BYTES: u64 = 1_048_576;
                            while let Some(cur) = stack.pop() {
                                if matches.len() >= max_results || scanned >= MAX_FILES {
                                    truncated = true;
                                    break;
                                }
                                let Ok(meta) = std::fs::symlink_metadata(&cur) else { continue };
                                if meta.file_type().is_symlink() && crate::permissions::check_read_path(&cur, Some(ws_effective), perm).is_err() {
                                    continue;
                                }
                                if meta.is_dir() {
                                    if let Ok(rd) = std::fs::read_dir(&cur) {
                                        for ent in rd.flatten() {
                                            let p = ent.path();
                                            let fname = ent.file_name().to_string_lossy().to_string();
                                            if p.is_dir() && SKIP_DIRS.contains(&fname.as_str()) {
                                                continue;
                                            }
                                            stack.push(p);
                                        }
                                    }
                                } else if meta.is_file() {
                                    if meta.len() > MAX_BYTES {
                                        continue;
                                    }
                                    if let Some(gf) = glob_filter {
                                        let fname = cur.file_name().and_then(|s| s.to_str()).unwrap_or("");
                                        if !hooks::matches_tool(gf, fname) {
                                            continue;
                                        }
                                    }
                                    scanned += 1;
                                    let Ok(bytes) = std::fs::read(&cur) else { continue };
                                    let probe_len = bytes.len().min(4096);
                                    if bytes[..probe_len].contains(&0) {
                                        continue;
                                    }
                                    let Ok(text) = std::str::from_utf8(&bytes) else { continue };
                                    if !re.is_match(text) {
                                        continue;
                                    }
                                    let disp = cur.strip_prefix(ws_path).unwrap_or(&cur).to_string_lossy().replace('\\', "/");
                                    for (idx, line) in text.lines().enumerate() {
                                        if re.is_match(line) {
                                            let preview: String = line.trim_end().chars().take(240).collect();
                                            matches.push(json!({ "file": disp, "line": idx + 1, "text": preview }));
                                            if matches.len() >= max_results {
                                                truncated = true;
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                            json!({
                                "ok": true,
                                "query": query,
                                "path": root.to_string_lossy(),
                                "filesScanned": scanned,
                                "matchCount": matches.len(),
                                "truncated": truncated,
                                "matches": matches
                            })
                        }
                    }
                };
                let mc = result.get("matchCount").and_then(|v| v.as_u64()).unwrap_or(0);
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Searched for `{}`", query.chars().take(50).collect::<String>()),
                    "detail": format!("{mc} match{}", if mc == 1 { "" } else { "es" }),
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "run_powershell" => {
                let command = args.get("command").and_then(|v| v.as_str()).unwrap_or("");
                let cwd_arg = args.get("cwd").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty());
                let effective_cwd = cwd_arg.or(workspace_path);
                let track_vault = !permission_level.eq_ignore_ascii_case("sandbox")
                    && !crate::edit_diffs::has_git_dir(std::path::Path::new(ws_effective));
                if track_vault {
                    let db_pre = self.db.clone();
                    let ws_pre = ws_effective.to_string();
                    let _ = tokio::task::spawn_blocking(move || {
                        crate::shadow_vault::ensure_initialized(&db_pre, &ws_pre);
                    })
                    .await;
                }
                let result = match powershell::run_command(
                    &self.db,
                    None,
                    command,
                    effective_cwd,
                    permission_level,
                    workspace_path,
                    30_000,
                )
                .await
                {
                    Ok(v) => v,
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let dur = format!("{}ms", started.elapsed().as_millis());
                let stdout = result.get("stdout").and_then(|v| v.as_str()).unwrap_or("");
                let stderr = result.get("stderr").and_then(|v| v.as_str()).unwrap_or("");
                let exit_code = result.get("exitCode").and_then(|v| v.as_i64()).unwrap_or(0);
                let out_preview = if !stdout.trim().is_empty() {
                    stdout.lines().take(4).collect::<Vec<_>>().join(" · ")
                } else if !stderr.trim().is_empty() {
                    stderr.lines().take(2).collect::<Vec<_>>().join(" · ")
                } else if let Some(err) = result.get("error").and_then(|v| v.as_str()) {
                    err.to_string()
                } else {
                    format!("exit {exit_code}")
                };
                let was_blocked = result.get("blocked").and_then(|v| v.as_bool()).unwrap_or(false);
                let vault_snap = if track_vault && !was_blocked {
                    let db_post = self.db.clone();
                    let ws_post = ws_effective.to_string();
                    let cmd_lbl = command.chars().take(72).collect::<String>();
                    tokio::task::spawn_blocking(move || {
                        crate::shadow_vault::capture_workspace_snapshot(&db_post, &ws_post, "command", &cmd_lbl)
                    })
                    .await
                    .ok()
                    .flatten()
                } else {
                    None
                };
                let trimmed_result = json!({
                    "ok": result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false),
                    "blocked": was_blocked,
                    "permissionLevel": perm.as_str(),
                    "exitCode": exit_code,
                    "stdout": stdout.chars().take(12_000).collect::<String>(),
                    "stderr": stderr.chars().take(4_000).collect::<String>(),
                    "error": result.get("reason").or_else(|| result.get("error")).cloned().unwrap_or(Value::Null),
                    "durationMs": started.elapsed().as_millis() as u64
                });
                let mut step = json!({
                    "id": step_id,
                    "kind": if was_blocked { "tool" } else { "command" },
                    "label": if was_blocked {
                        format!("Blocked: `{}`", command.chars().take(68).collect::<String>())
                    } else {
                        format!("Ran `{}`", command.chars().take(72).collect::<String>())
                    },
                    "command": command,
                    "detail": result.get("reason").and_then(|v| v.as_str()).unwrap_or(&out_preview),
                    "duration": dur
                });
                if let (Some(_), Some(obj)) = (vault_snap, step.as_object_mut()) {
                    obj.insert("vaultChanged".into(), json!(true));
                }
                (trimmed_result, step)
            }
            "create_document" => {
                let format = args.get("format").and_then(|v| v.as_str()).unwrap_or("pdf");
                let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled");
                let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
                let result = match docs::generate_document(&self.db.artifacts_dir(), format, title, content) {
                    Ok(doc) => json!({ "ok": true, "document": doc }),
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let dur = format!("{}ms", started.elapsed().as_millis());
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Created {} document: {}", format.to_uppercase(), title),
                    "detail": result.pointer("/document/filePath").and_then(|v| v.as_str()).unwrap_or(""),
                    "duration": dur
                });
                (result, step)
            }
            "read_screen_elements" => {
                if !computer_enabled && !browser_enabled {
                    let result = json!({ "ok": false, "error": "Computer Use & Browser skills are disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "tool", "label": "Screen reader disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                if computer_enabled {
                    crate::desktop_overlay::show_pc_control(None, None, "Reading screen elements", false);
                }
                let win_title = args.get("window_title").and_then(|v| v.as_str());
                let result = skills::read_screen_elements(win_title);
                let dur = format!("{}ms", started.elapsed().as_millis());
                let count = result.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
                let found_win = result.get("windowTitle").and_then(|v| v.as_str()).unwrap_or("");
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": if found_win.is_empty() { "Read screen elements".to_string() } else { format!("Read UI elements in {found_win}") },
                    "detail": if count > 0 { format!("{count} elements") } else { result.get("error").and_then(|v| v.as_str()).unwrap_or("0 elements").to_string() },
                    "duration": dur
                });
                (result, step)
            }
            "list_windows" => {
                if !computer_enabled {
                    let result = json!({ "ok": false, "error": "Computer Use skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "tool", "label": "Computer Use disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                crate::desktop_overlay::show_pc_control(None, None, "Listing open windows", false);
                let result = skills::list_windows();
                let dur = format!("{}ms", started.elapsed().as_millis());
                let count = result.get("windows").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": "Listed open desktop windows",
                    "detail": format!("{count} windows"),
                    "duration": dur
                });
                (result, step)
            }
            "capture_desktop_screenshot" => {
                if !computer_enabled {
                    let result = json!({ "ok": false, "error": "Computer Use skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "tool", "label": "Computer Use disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                crate::desktop_overlay::set_hidden_for_capture(true);
                tokio::time::sleep(std::time::Duration::from_millis(45)).await;
                let result = skills::capture_desktop_screenshot(&self.db.artifacts_dir());
                crate::desktop_overlay::set_hidden_for_capture(false);
                crate::desktop_overlay::show_pc_control(None, None, "Inspecting desktop", false);
                let dur = format!("{}ms", started.elapsed().as_millis());
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": "Captured desktop screenshot",
                    "detail": result.get("filePath").and_then(|v| v.as_str()).unwrap_or(""),
                    "duration": dur
                });
                (result, step)
            }
            "computer_action" => {
                if !computer_enabled {
                    let result = json!({ "ok": false, "error": "Computer Use skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "tool", "label": "Computer Use disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
                let x = args.get("x").and_then(|v| v.as_i64()).map(|n| n as i32);
                let y = args.get("y").and_then(|v| v.as_i64()).map(|n| n as i32);
                let text = args.get("text").and_then(|v| v.as_str());
                let window_title = args.get("window_title").and_then(|v| v.as_str());
                let is_click = matches!(action, "click" | "double_click" | "right_click");
                let overlay_cap = match action {
                    "click" => format!("Clicking ({}, {})", x.unwrap_or(0), y.unwrap_or(0)),
                    "double_click" => format!("Double-clicking ({}, {})", x.unwrap_or(0), y.unwrap_or(0)),
                    "right_click" => format!("Right-clicking ({}, {})", x.unwrap_or(0), y.unwrap_or(0)),
                    "type" => "Typing text".to_string(),
                    "hotkey" => format!("Pressing {}", text.unwrap_or("keys")),
                    "focus_window" => format!("Focusing {}", window_title.or(text).unwrap_or("window")),
                    other => format!("Action: {other}"),
                };
                crate::desktop_overlay::show_pc_control(x, y, &overlay_cap, is_click);
                let result = skills::computer_action(action, x, y, text, window_title, permission_level);
                let dur = format!("{}ms", started.elapsed().as_millis());
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Computer action: {action}"),
                    "detail": if result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) { "Completed" } else { result.get("error").and_then(|v| v.as_str()).unwrap_or("Failed") },
                    "duration": dur
                });
                (result, step)
            }
            "web_search" => {
                let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(8) as usize;
                let fetch_top = args.get("fetch_top").and_then(|v| v.as_bool()).unwrap_or(false);
                let cache_key = format!("ws:{query}:{limit}:{fetch_top}");
                if let Some(cached) = crate::tool_cache::get_web_cached(&cache_key) {
                    let count = cached.get("results").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                    let step = json!({
                        "id": step_id,
                        "kind": "tool",
                        "label": format!("Web search (cached): {query}"),
                        "detail": format!("{count} ranked results · cached"),
                        "duration": "0ms",
                        "ephemeralContext": true
                    });
                    return (cached, step);
                }
                match crate::web_search::run_search(&self.http, &query, limit, fetch_top).await {
                    Ok(mut res) => {
                        if let Some(obj) = res.as_object_mut() {
                            obj.insert("contextScope".into(), json!("turn_only"));
                            obj.insert(
                                "note".into(),
                                json!("These search results are temporary for this turn only and are released from context once you finish replying. Include any needed facts, dates, and URLs in your answer."),
                            );
                        }
                        crate::tool_cache::put_web_cached(cache_key, &res);
                        let count = res.get("results").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                        let excerpts = res.get("excerptsCount").and_then(|v| v.as_u64()).unwrap_or(0);
                        let ms = res.get("elapsedMs").and_then(|v| v.as_u64()).unwrap_or(0);
                        let detail = if fetch_top {
                            format!("{count} ranked results · {excerpts} excerpt(s) ({ms}ms)")
                        } else {
                            format!("{count} ranked results ({ms}ms)")
                        };
                        let step = json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": format!("Web search: {query}"),
                            "detail": detail,
                            "duration": format!("{ms}ms"),
                            "ephemeralContext": true
                        });
                        (res, step)
                    }
                    Err(e) => {
                        let result = json!({ "ok": false, "error": e });
                        let step = json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": format!("Web search failed: {query}"),
                            "detail": e,
                            "duration": format!("{}ms", started.elapsed().as_millis())
                        });
                        (result, step)
                    }
                }
            }
            _ => unreachable!(),
        }
    }
}
