use super::*;

impl LlmService {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn execute_coding_and_pty_tool(
        &self,
        name: &str,
        args: &Value,
        workspace_path: Option<&str>,
        ws_effective: &str,
        perm: crate::permissions::PermissionLevel,
        step_id: &str,
        started: Instant,
    ) -> (Value, Value) {
        let dur = || format!("{}ms", started.elapsed().as_millis());
        match name {
            "apply_patch" => {
                let patch = args.get("patch").and_then(|v| v.as_str()).unwrap_or("");
                let dry_run = args.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(false);
                let app_exe = std::env::current_exe().ok();
                match crate::apply_patch::apply_patch_with_diffs_guarded(
                    patch,
                    workspace_path,
                    perm,
                    dry_run,
                    &self.db.data_dir,
                    app_exe.as_deref(),
                ) {
                    Ok((res, diffs)) => {
                        if !dry_run {
                            for d in &diffs {
                                crate::edit_diffs::record_file_edit(
                                    &self.db,
                                    ws_effective,
                                    &d.abs_path,
                                    d.old_text.as_deref(),
                                    d.new_text.as_deref(),
                                );
                            }
                        }
                        let fc = res["filesChanged"].as_u64().unwrap_or(0);
                        let add = res["added"].as_u64().unwrap_or(0);
                        let rem = res["removed"].as_u64().unwrap_or(0);
                        let single_file = res
                            .get("files")
                            .and_then(|v| v.as_array())
                            .filter(|a| a.len() == 1)
                            .and_then(|a| a[0].get("path").and_then(|p| p.as_str()));
                        let mut step = json!({
                            "id": step_id,
                            "kind": if dry_run { "tool" } else { "edit" },
                            "label": if dry_run { "Previewed patch" } else { "Applied atomic patch" },
                            "detail": format!("{fc} file(s), +{add} -{rem}"),
                            "added": add,
                            "removed": rem,
                            "duration": dur()
                        });
                        if !dry_run {
                            if let (Some(fp), Some(obj)) = (single_file, step.as_object_mut()) {
                                obj.insert("file".into(), json!(fp));
                            }
                        }
                        (res, step)
                    }
                    Err(e) => {
                        let step = json!({
                            "id": step_id,
                            "kind": "edit",
                            "label": "Patch failed (rolled back)",
                            "detail": e.clone(),
                            "duration": dur()
                        });
                        (json!({ "ok": false, "error": e }), step)
                    }
                }
            }
            "find_symbols" => {
                let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
                let target_buf = if raw_path.is_empty() {
                    None
                } else {
                    let p = resolve_ws_path(workspace_path, raw_path);
                    if let Err(reason) = crate::permissions::check_read_path(&p, workspace_path, perm) {
                        return (
                            json!({ "ok": false, "blocked": true, "error": reason }),
                            json!({ "id": step_id, "kind": "tool", "label": "Blocked: find_symbols", "detail": reason, "duration": "0ms" }),
                        );
                    }
                    Some(p)
                };
                let query = args.get("query").and_then(|v| v.as_str());
                let kind = args.get("kind").and_then(|v| v.as_str());
                let max_results = args.get("max_results").and_then(|v| v.as_u64()).unwrap_or(60) as usize;
                let res = crate::code_intel::find_symbols(
                    std::path::Path::new(ws_effective),
                    target_buf.as_deref(),
                    query,
                    kind,
                    max_results,
                );
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": "Indexed symbols",
                    "detail": format!("{}/{} symbol(s)", res["returned"], res["total"]),
                    "duration": dur()
                });
                (res, step)
            }
            "goto_definition" => {
                let symbol = args.get("symbol").and_then(|v| v.as_str()).unwrap_or("");
                let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
                let ctx_file = args.get("context_file").and_then(|v| v.as_str());
                let target_buf = if raw_path.is_empty() {
                    None
                } else {
                    let p = resolve_ws_path(workspace_path, raw_path);
                    if let Err(reason) = crate::permissions::check_read_path(&p, workspace_path, perm) {
                        return (
                            json!({ "ok": false, "blocked": true, "error": reason }),
                            json!({ "id": step_id, "kind": "tool", "label": "Blocked: goto_definition", "detail": reason, "duration": "0ms" }),
                        );
                    }
                    Some(p)
                };
                let max_results = args.get("max_results").and_then(|v| v.as_u64()).unwrap_or(8) as usize;
                let res = crate::code_intel::goto_definition(
                    std::path::Path::new(ws_effective),
                    symbol,
                    target_buf.as_deref(),
                    ctx_file,
                    max_results,
                );
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Definition: {symbol}"),
                    "detail": format!("{} hit(s)", res["total"]),
                    "duration": dur()
                });
                (res, step)
            }
            "find_references" => {
                let symbol = args.get("symbol").and_then(|v| v.as_str()).unwrap_or("");
                let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
                let target_buf = if raw_path.is_empty() {
                    None
                } else {
                    let p = resolve_ws_path(workspace_path, raw_path);
                    if let Err(reason) = crate::permissions::check_read_path(&p, workspace_path, perm) {
                        return (
                            json!({ "ok": false, "blocked": true, "error": reason }),
                            json!({ "id": step_id, "kind": "tool", "label": "Blocked: find_references", "detail": reason, "duration": "0ms" }),
                        );
                    }
                    Some(p)
                };
                let max_results = args.get("max_results").and_then(|v| v.as_u64()).unwrap_or(60) as usize;
                let res = crate::code_intel::find_references(
                    std::path::Path::new(ws_effective),
                    symbol,
                    target_buf.as_deref(),
                    max_results,
                );
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("References: {symbol}"),
                    "detail": format!("{}/{} hit(s)", res["returned"], res["total"]),
                    "duration": dur()
                });
                (res, step)
            }
            "lsp_diagnostics" => {
                let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
                if raw_path.is_empty() {
                    return (
                        json!({ "ok": false, "error": "path is required for lsp_diagnostics." }),
                        json!({ "id": step_id, "kind": "tool", "label": "LSP diagnostics failed", "detail": "Missing path", "duration": "0ms" }),
                    );
                }
                let p = resolve_ws_path(workspace_path, raw_path);
                if let Err(reason) = crate::permissions::check_read_path(&p, workspace_path, perm) {
                    return (
                        json!({ "ok": false, "blocked": true, "error": reason }),
                        json!({ "id": step_id, "kind": "tool", "label": "Blocked: lsp_diagnostics", "detail": reason, "duration": "0ms" }),
                    );
                }
                let timeout_ms = args.get("timeout_ms").and_then(|v| v.as_u64()).unwrap_or(5_000);
                let ws_owned = ws_effective.to_string();
                let res = tokio::task::spawn_blocking(move || {
                    crate::code_intel::lsp_diagnostics(std::path::Path::new(&ws_owned), &p, timeout_ms)
                })
                .await
                .unwrap_or_else(|e| json!({ "ok": false, "error": format!("LSP task error: {e}") }));
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("LSP diagnostics: {raw_path}"),
                    "detail": if res["ok"] == json!(true) {
                        format!("{} diagnostic(s)", res["count"])
                    } else {
                        res["error"].as_str().unwrap_or("Unavailable").to_string()
                    },
                    "duration": dur()
                });
                (res, step)
            }
            "git_checkpoint" => {
                let label = args.get("label").and_then(|v| v.as_str());
                let is_git = crate::edit_diffs::has_git_dir(std::path::Path::new(ws_effective));
                let res = if is_git {
                    crate::git::create_checkpoint(ws_effective, label)
                } else {
                    match crate::shadow_vault::capture_workspace_snapshot(
                        &self.db,
                        ws_effective,
                        "manual",
                        label.unwrap_or("Manual checkpoint"),
                    ) {
                        Some(ck) => json!({ "ok": true, "engine": "zeto-shadow-vault", "id": ck["id"], "checkpoint": ck }),
                        None => json!({ "ok": false, "error": "Workspace directory not found." }),
                    }
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": if is_git { "Created git checkpoint" } else { "Created vault checkpoint" },
                    "detail": res["id"].as_str().unwrap_or_else(|| res["error"].as_str().unwrap_or("")),
                    "duration": dur()
                });
                (res, step)
            }
            "git_list_checkpoints" => {
                let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
                let is_git = crate::edit_diffs::has_git_dir(std::path::Path::new(ws_effective));
                let res = if is_git {
                    crate::git::list_checkpoints(ws_effective, limit)
                } else {
                    let mut v = crate::shadow_vault::list_checkpoints(&self.db, ws_effective);
                    let cnt = v["checkpoints"].as_array().map(|a| a.len()).unwrap_or(0);
                    if let Some(m) = v.as_object_mut() {
                        m.insert("count".into(), json!(cnt));
                    }
                    v
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": if is_git { "Listed git checkpoints" } else { "Listed vault checkpoints" },
                    "detail": format!("{} checkpoint(s)", res["count"].as_u64().unwrap_or(0)),
                    "duration": dur()
                });
                (res, step)
            }
            "git_rewind" => {
                let ck_id = args.get("checkpoint_id").and_then(|v| v.as_str()).unwrap_or("");
                let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("both");
                let dry_run = args.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(false);
                let is_git = crate::edit_diffs::has_git_dir(std::path::Path::new(ws_effective));
                let res = if is_git {
                    crate::git::rewind_checkpoint(ws_effective, ck_id, mode, dry_run)
                } else {
                    match crate::shadow_vault::restore_checkpoint(&self.db, ws_effective, ck_id, dry_run) {
                        Ok(v) => v,
                        Err(e) => json!({ "ok": false, "error": e }),
                    }
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": if dry_run { "Previewed rewind" } else if is_git { "Rewound git checkpoint" } else { "Restored vault checkpoint" },
                    "detail": format!("{ck_id} ({mode})"),
                    "duration": dur()
                });
                (res, step)
            }
            "pty_start" => {
                let shell = args.get("shell").and_then(|v| v.as_str());
                let raw_cwd = args.get("cwd").and_then(|v| v.as_str()).unwrap_or("").trim();
                let cwd_buf = if raw_cwd.is_empty() {
                    std::path::PathBuf::from(ws_effective)
                } else {
                    resolve_ws_path(workspace_path, raw_cwd)
                };
                if perm != crate::permissions::PermissionLevel::Full {
                    if !crate::permissions::is_within_workspace(&cwd_buf, std::path::Path::new(ws_effective)) {
                        let reason = "PTY cwd must stay inside the active workspace in Standard mode.";
                        return (
                            json!({ "ok": false, "blocked": true, "error": reason }),
                            json!({ "id": step_id, "kind": "command", "label": "Blocked: pty_start", "detail": reason, "duration": "0ms" }),
                        );
                    }
                }
                let cols = args.get("cols").and_then(|v| v.as_u64()).unwrap_or(120) as u16;
                let rows = args.get("rows").and_then(|v| v.as_u64()).unwrap_or(32) as u16;
                let label_name = args.get("name").and_then(|v| v.as_str());
                let prefer_conpty = args.get("conpty").and_then(|v| v.as_bool()).unwrap_or(true);
                let cwd_s = cwd_buf.to_string_lossy().to_string();
                match self.pty.start(shell, &cwd_s, cols, rows, label_name, prefer_conpty) {
                    Ok(res) => {
                        let sid = res["sessionId"].as_str().unwrap_or("");
                        let backend = res["backend"].as_str().unwrap_or("");
                        let step = json!({
                            "id": step_id,
                            "kind": "command",
                            "label": format!("Started PTY {sid}"),
                            "detail": format!("{} ({backend})", res["shell"].as_str().unwrap_or("")),
                            "duration": dur()
                        });
                        (res, step)
                    }
                    Err(e) => (
                        json!({ "ok": false, "error": e }),
                        json!({ "id": step_id, "kind": "command", "label": "PTY start failed", "detail": e, "duration": dur() }),
                    ),
                }
            }
            "pty_write" => {
                let sid = args.get("session_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let input = args.get("input").and_then(|v| v.as_str()).map(ToString::to_string);
                let press_enter = args.get("press_enter").and_then(|v| v.as_bool()).unwrap_or(true);
                let interrupt = args.get("interrupt").and_then(|v| v.as_bool()).unwrap_or(false);
                let wait_ms = args.get("wait_ms").and_then(|v| v.as_u64()).unwrap_or(600);
                let raw = args.get("raw").and_then(|v| v.as_bool()).unwrap_or(false);
                let pty = self.pty.clone();
                let sid_c = sid.clone();
                let res = tokio::task::spawn_blocking(move || {
                    pty.write(&sid_c, input.as_deref(), press_enter, interrupt, wait_ms, raw)
                })
                .await
                .unwrap_or_else(|e| Err(format!("PTY task error: {e}")));
                match res {
                    Ok(val) => (
                        val,
                        json!({ "id": step_id, "kind": "command", "label": format!("PTY write {sid}"), "detail": format!("{wait_ms}ms wait"), "duration": dur() }),
                    ),
                    Err(e) => (
                        json!({ "ok": false, "error": e }),
                        json!({ "id": step_id, "kind": "command", "label": "PTY write failed", "detail": e, "duration": dur() }),
                    ),
                }
            }
            "pty_read" => {
                let sid = args.get("session_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let wait_ms = args.get("wait_ms").and_then(|v| v.as_u64()).unwrap_or(300);
                let raw = args.get("raw").and_then(|v| v.as_bool()).unwrap_or(false);
                let pty = self.pty.clone();
                let sid_c = sid.clone();
                let res = tokio::task::spawn_blocking(move || pty.read(&sid_c, wait_ms, raw))
                    .await
                    .unwrap_or_else(|e| Err(format!("PTY task error: {e}")));
                match res {
                    Ok(val) => (
                        val,
                        json!({ "id": step_id, "kind": "command", "label": format!("PTY read {sid}"), "detail": "", "duration": dur() }),
                    ),
                    Err(e) => (
                        json!({ "ok": false, "error": e }),
                        json!({ "id": step_id, "kind": "command", "label": "PTY read failed", "detail": e, "duration": dur() }),
                    ),
                }
            }
            "pty_list" => {
                let res = self.pty.list();
                let step = json!({
                    "id": step_id,
                    "kind": "command",
                    "label": "Listed PTY sessions",
                    "detail": format!("{} active", res["count"].as_u64().unwrap_or(0)),
                    "duration": dur()
                });
                (res, step)
            }
            "pty_close" => {
                let sid = args.get("session_id").and_then(|v| v.as_str()).unwrap_or("");
                match self.pty.close(sid) {
                    Ok(res) => (
                        res,
                        json!({ "id": step_id, "kind": "command", "label": format!("Closed PTY {sid}"), "detail": "", "duration": dur() }),
                    ),
                    Err(e) => (
                        json!({ "ok": false, "error": e }),
                        json!({ "id": step_id, "kind": "command", "label": "PTY close failed", "detail": e, "duration": dur() }),
                    ),
                }
            }
            _ => (
                json!({ "ok": false, "error": format!("Unknown coding/PTY tool: {name}") }),
                json!({ "id": step_id, "kind": "tool", "label": format!("Unknown tool: {name}"), "detail": "", "duration": "0ms" }),
            ),
        }
    }
}

pub(super) fn coding_and_pty_tools() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        (
            "apply_patch",
            "Atomically apply a multi-hunk, multi-file patch (structured '*** Begin Patch' or unified diff '--- a/' / '+++ b/'). All hunks are validated in memory first; failure leaves every file untouched.",
            json!({
                "type": "object",
                "properties": {
                    "patch": { "type": "string", "description": "Patch text in structured '*** Begin Patch' or unified diff format." },
                    "dry_run": { "type": "boolean", "description": "Preview files and +/- line counts without writing (default false)." }
                },
                "required": ["patch"]
            }),
        ),
        (
            "find_symbols",
            "List structural code symbols (functions, structs, enums, traits, classes, interfaces, types, consts) across Rust/TS/JS/Python/Go/C-family files.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Optional file or subfolder path (defaults to workspace)." },
                    "query": { "type": "string", "description": "Optional substring filter on symbol name." },
                    "kind": { "type": "string", "description": "Optional filter: function, struct, enum, trait, class, interface, type, const, module." },
                    "max_results": { "type": "integer", "description": "Max symbols to return (default 60, max 200)." }
                }
            }),
        ),
        (
            "goto_definition",
            "Find ranked symbol definition(s) across the workspace with surrounding source snippets.",
            json!({
                "type": "object",
                "properties": {
                    "symbol": { "type": "string", "description": "Exact symbol name to jump to." },
                    "path": { "type": "string", "description": "Optional search root directory." },
                    "context_file": { "type": "string", "description": "Optional caller file path to rank same-file definitions first." },
                    "max_results": { "type": "integer", "description": "Max definitions to return (default 8, max 20)." }
                },
                "required": ["symbol"]
            }),
        ),
        (
            "find_references",
            "Find word-boundary references to a symbol across workspace code files (tagged definition vs reference).",
            json!({
                "type": "object",
                "properties": {
                    "symbol": { "type": "string", "description": "Exact symbol identifier to search for." },
                    "path": { "type": "string", "description": "Optional search root directory." },
                    "max_results": { "type": "integer", "description": "Max matches to return (default 60, max 200)." }
                },
                "required": ["symbol"]
            }),
        ),
        (
            "lsp_diagnostics",
            "Query an installed Language Server (rust-analyzer, typescript-language-server, pyright-langserver, gopls) via stdio JSON-RPC for file diagnostics.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "File path to diagnose." },
                    "timeout_ms": { "type": "integer", "description": "Max wait in ms (default 5000, max 15000)." }
                },
                "required": ["path"]
            }),
        ),
        (
            "git_checkpoint",
            "Create a non-destructive hidden Git checkpoint (refs/zeto/checkpoints/*) capturing tracked and untracked files without moving HEAD or touching stash/index.",
            json!({
                "type": "object",
                "properties": {
                    "label": { "type": "string", "description": "Short label describing the state before editing." }
                }
            }),
        ),
        (
            "git_list_checkpoints",
            "List saved hidden Git checkpoints for the active workspace.",
            json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": "Max checkpoints to return (default 20, max 50)." }
                }
            }),
        ),
        (
            "git_rewind",
            "Restore files from a saved Git checkpoint (saves an automatic safety checkpoint first unless dry_run=true). Does not move HEAD.",
            json!({
                "type": "object",
                "properties": {
                    "checkpoint_id": { "type": "string", "description": "Checkpoint ID from git_checkpoint or git_list_checkpoints." },
                    "mode": { "type": "string", "enum": ["both", "tracked"], "description": "'both' restores files and removes newer untracked files; 'tracked' preserves newer untracked files (default 'both')." },
                    "dry_run": { "type": "boolean", "description": "Preview files to restore/remove without modifying disk (default false)." }
                },
                "required": ["checkpoint_id"]
            }),
        ),
        (
            "pty_start",
            "Start a persistent interactive shell/PTY session (Windows ConPTY with automatic piped fallback) that preserves cwd, env vars, and REPL state across calls.",
            json!({
                "type": "object",
                "properties": {
                    "shell": { "type": "string", "description": "Executable to launch (defaults to powershell.exe on Windows, $SHELL on Unix)." },
                    "cwd": { "type": "string", "description": "Working directory (defaults to active workspace)." },
                    "name": { "type": "string", "description": "Optional friendly label." },
                    "cols": { "type": "integer", "description": "Terminal columns (default 120)." },
                    "rows": { "type": "integer", "description": "Terminal rows (default 32)." },
                    "conpty": { "type": "boolean", "description": "Prefer Windows ConPTY when available (default true)." }
                }
            }),
        ),
        (
            "pty_write",
            "Send input (or Ctrl-C interrupt) to an active persistent PTY session and return newly produced output.",
            json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string", "description": "PTY sessionId from pty_start." },
                    "input": { "type": "string", "description": "Text or command to send." },
                    "press_enter": { "type": "boolean", "description": "Append CRLF after input (default true)." },
                    "interrupt": { "type": "boolean", "description": "Send Ctrl-C (0x03) before input (default false)." },
                    "wait_ms": { "type": "integer", "description": "Wait up to ms for output to settle (default 600, max 15000)." },
                    "raw": { "type": "boolean", "description": "Keep raw ANSI escape codes (default false)." }
                },
                "required": ["session_id"]
            }),
        ),
        (
            "pty_read",
            "Drain buffered output from a persistent PTY session.",
            json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string", "description": "PTY sessionId from pty_start." },
                    "wait_ms": { "type": "integer", "description": "Wait up to ms for new output (default 300, max 15000)." },
                    "raw": { "type": "boolean", "description": "Keep raw ANSI escape codes (default false)." }
                },
                "required": ["session_id"]
            }),
        ),
        (
            "pty_list",
            "List active persistent PTY sessions with shell, cwd, pid, backend, uptime, and exit status.",
            json!({ "type": "object", "properties": {} }),
        ),
        (
            "pty_close",
            "Terminate and remove a persistent PTY session.",
            json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string", "description": "PTY sessionId to close." }
                },
                "required": ["session_id"]
            }),
        ),
    ]
}
