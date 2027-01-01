use super::{err_json, ok_json, AppState};
use crate::permissions::{check_write_path, PermissionLevel};
use crate::{docs, git, powershell, skills};
use axum::extract::{Path as AxPath, Query, State};
use axum::http::{header, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::convert::Infallible;
use std::fs;
use std::path::PathBuf;
use tokio_stream::wrappers::UnboundedReceiverStream;

// ── PowerShell ───────────────────────────────────────────────────────────────
pub(super) async fn ps_list(State(st): State<AppState>) -> Response {
    let tabs = powershell::list_tabs(&st.db).unwrap_or_default();
    let info = powershell::detect_shell();
    ok_json(json!({ "ok": true, "tabs": tabs, "shellInfo": { "exe": info.exe, "version": info.version } }))
}

pub(super) async fn ps_create(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let title = body.get("title").and_then(|v| v.as_str());
    let cwd = body.get("cwd").and_then(|v| v.as_str());
    match powershell::create_tab(&st.db, title, cwd) {
        Ok(tab) => (
            StatusCode::CREATED,
            Json(json!({ "ok": true, "tab": tab, "tabs": powershell::list_tabs(&st.db).unwrap_or_default() })),
        )
            .into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "PS_ERROR", e),
    }
}

pub(super) async fn ps_delete(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let deleted = st.db.delete_ps_tab(&id).unwrap_or(false);
    ok_json(json!({ "ok": true, "deleted": deleted, "tabs": powershell::list_tabs(&st.db).unwrap_or_default() }))
}

pub(super) async fn ps_clear(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    match powershell::clear_tab(&st.db, &id) {
        Ok(Some(tab)) => ok_json(json!({ "ok": true, "tab": tab })),
        _ => err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "PowerShell tab not found."),
    }
}

pub(super) async fn ps_run(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let tab_id = body.get("tabId").and_then(|v| v.as_str());
    let cmd = body.get("command").and_then(|v| v.as_str()).unwrap_or("");
    let cwd = body.get("cwd").and_then(|v| v.as_str());
    let chat_id_opt = body
        .get("chatId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let (perm, ws) = if let Some(cid) = chat_id_opt {
        let Some(chat_ctx) = st.db.get_chat(cid).ok().flatten() else {
            return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Owning chat not found.");
        };
        let p = chat_ctx
            .get("permissionLevel")
            .and_then(|v| v.as_str())
            .unwrap_or("standard")
            .to_string();
        let w = chat_ctx
            .get("workspacePath")
            .and_then(|v| v.as_str())
            .map(ToString::to_string)
            .or_else(|| cwd.map(ToString::to_string));
        (p, w)
    } else {
        // Without a verified chatId, never trust caller-supplied "full" permission escalation;
        // enforce at most standard unless explicitly marked as an interactive local terminal tab.
        let interactive = body.get("interactiveTab").and_then(|v| v.as_bool()).unwrap_or(false);
        let req_perm = body.get("permissionLevel").and_then(|v| v.as_str()).unwrap_or("standard");
        let parsed = PermissionLevel::parse(req_perm);
        let p = if interactive {
            parsed.as_str().to_string()
        } else if parsed == PermissionLevel::Full {
            PermissionLevel::Standard.as_str().to_string()
        } else {
            parsed.as_str().to_string()
        };
        let w = body
            .get("workspacePath")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .or_else(|| cwd.map(str::trim).filter(|s| !s.is_empty()).map(ToString::to_string));
        if w.is_none() && p != "full" {
            return err_json(
                StatusCode::FORBIDDEN,
                "WORKSPACE_REQUIRED",
                "workspacePath or cwd is required when chatId is omitted.",
            );
        }
        (p, w)
    };
    let timeout = body.get("timeoutMs").and_then(|v| v.as_u64()).unwrap_or(45_000);
    match powershell::run_command(&st.db, tab_id, cmd, cwd, &perm, ws.as_deref(), timeout).await {
        Ok(res) => ok_json(res),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "PS_ERROR", e),
    }
}

// ── Git & Filesystem ─────────────────────────────────────────────────────────
pub(super) async fn git_status(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = q.get("workspacePath").map(|s| s.as_str()).unwrap_or(".").to_string();
    let db = st.db.clone();
    let res = tokio::task::spawn_blocking(move || {
        let mut status = git::get_status_and_diff(&ws);
        if !status.get("isGitRepo").and_then(|v| v.as_bool()).unwrap_or(false) {
            let (tracked, added, removed) = crate::edit_diffs::get_tracked_diff_files(&db, &ws);
            let stats = crate::shadow_vault::get_vault_stats(&db, &ws);
            if let Some(obj) = status.as_object_mut() {
                let count = tracked.len();
                obj.insert("changedFiles".into(), json!(tracked));
                obj.insert("diffSource".into(), json!("tracked"));
                obj.insert("vaultStats".into(), stats);
                obj.insert("totals".into(), json!({ "files": count, "added": added, "removed": removed }));
            }
        } else if let Some(obj) = status.as_object_mut() {
            obj.insert("diffSource".into(), json!("git"));
        }
        status
    })
    .await
    .unwrap_or_else(|e| json!({ "ok": false, "error": e.to_string() }));
    ok_json(res)
}

fn check_vault_write_perm(st: &AppState, body: &Value) -> Result<(), Response> {
    let perm = body
        .get("chatId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|cid| st.db.get_chat(cid).ok().flatten())
        .and_then(|c| c.get("permissionLevel").and_then(|v| v.as_str()).map(ToString::to_string))
        .or_else(|| body.get("permissionLevel").and_then(|v| v.as_str()).map(ToString::to_string))
        .unwrap_or_else(|| "standard".to_string());
    if perm.eq_ignore_ascii_case("sandbox") {
        return Err(err_json(StatusCode::FORBIDDEN, "PERMISSION_DENIED", "Blocked in Sandbox mode."));
    }
    Ok(())
}

pub(super) async fn vault_list_checkpoints(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = q.get("workspacePath").map(|s| s.trim()).unwrap_or("").to_string();
    if ws.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "WORKSPACE_REQUIRED", "workspacePath is required.");
    }
    let db = st.db.clone();
    match tokio::task::spawn_blocking(move || crate::shadow_vault::list_checkpoints(&db, &ws)).await {
        Ok(v) => ok_json(v),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "VAULT_ERROR", e.to_string()),
    }
}

pub(super) async fn vault_create_checkpoint(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    if let Err(resp) = check_vault_write_perm(&st, &body) { return resp; }
    let ws = body.get("workspacePath").and_then(|v| v.as_str()).map(str::trim).unwrap_or("").to_string();
    if ws.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "WORKSPACE_REQUIRED", "workspacePath is required.");
    }
    if crate::edit_diffs::has_git_dir(std::path::Path::new(&ws)) {
        return err_json(StatusCode::BAD_REQUEST, "IS_GIT_REPO", "Use Git checkpoints for Git repositories.");
    }
    let label = body.get("label").and_then(|v| v.as_str()).unwrap_or("Manual checkpoint").to_string();
    let db = st.db.clone();
    match tokio::task::spawn_blocking(move || crate::shadow_vault::capture_workspace_snapshot(&db, &ws, "manual", &label)).await {
        Ok(Some(ck)) => ok_json(json!({ "ok": true, "checkpoint": ck })),
        Ok(None) => err_json(StatusCode::BAD_REQUEST, "CHECKPOINT_FAILED", "Workspace directory not found."),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "VAULT_ERROR", e.to_string()),
    }
}

pub(super) async fn vault_diff_checkpoint(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = q.get("workspacePath").map(|s| s.trim()).unwrap_or("").to_string();
    let ckpt_id = q.get("checkpointId").map(|s| s.trim()).unwrap_or("").to_string();
    if ws.is_empty() || ckpt_id.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "INVALID_PARAMS", "workspacePath and checkpointId are required.");
    }
    if !std::path::Path::new(&ws).is_dir() {
        return err_json(StatusCode::BAD_REQUEST, "NOT_FOUND", "Workspace directory not found.");
    }
    let db = st.db.clone();
    match tokio::task::spawn_blocking(move || crate::shadow_vault::diff_checkpoint_vs_current(&db, &ws, &ckpt_id)).await {
        Ok(Ok(v)) => ok_json(v),
        Ok(Err(e)) => err_json(StatusCode::NOT_FOUND, "NOT_FOUND", e),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "VAULT_ERROR", e.to_string()),
    }
}

pub(super) async fn vault_restore_checkpoint(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    if let Err(resp) = check_vault_write_perm(&st, &body) { return resp; }
    let ws = body.get("workspacePath").and_then(|v| v.as_str()).map(str::trim).unwrap_or("").to_string();
    let ckpt_id = body.get("checkpointId").and_then(|v| v.as_str()).map(str::trim).unwrap_or("").to_string();
    let dry_run = body.get("dryRun").and_then(|v| v.as_bool()).unwrap_or(false);
    if ws.is_empty() || ckpt_id.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "INVALID_PARAMS", "workspacePath and checkpointId are required.");
    }
    if crate::edit_diffs::has_git_dir(std::path::Path::new(&ws)) {
        return err_json(StatusCode::BAD_REQUEST, "IS_GIT_REPO", "Use Git rewind for Git repositories.");
    }
    let db = st.db.clone();
    match tokio::task::spawn_blocking(move || crate::shadow_vault::restore_checkpoint(&db, &ws, &ckpt_id, dry_run)).await {
        Ok(Ok(v)) => ok_json(v),
        Ok(Err(e)) => err_json(StatusCode::BAD_REQUEST, "RESTORE_FAILED", e),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "VAULT_ERROR", e.to_string()),
    }
}

pub(super) async fn vault_restore_file(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    if let Err(resp) = check_vault_write_perm(&st, &body) { return resp; }
    let ws = body.get("workspacePath").and_then(|v| v.as_str()).map(str::trim).unwrap_or("").to_string();
    let fp = body.get("filePath").and_then(|v| v.as_str()).map(str::trim).unwrap_or("").to_string();
    let ckpt_id = body.get("checkpointId").and_then(|v| v.as_str()).map(ToString::to_string);
    if ws.is_empty() || fp.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "INVALID_PARAMS", "workspacePath and filePath are required.");
    }
    if crate::edit_diffs::has_git_dir(std::path::Path::new(&ws)) {
        return err_json(StatusCode::BAD_REQUEST, "IS_GIT_REPO", "Use Git checkout for Git repositories.");
    }
    let db = st.db.clone();
    match tokio::task::spawn_blocking(move || crate::shadow_vault::restore_single_file(&db, &ws, &fp, ckpt_id.as_deref())).await {
        Ok(Ok(v)) => ok_json(v),
        Ok(Err(e)) => err_json(StatusCode::BAD_REQUEST, "RESTORE_FAILED", e),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "VAULT_ERROR", e.to_string()),
    }
}

pub(super) async fn vault_stats(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = q.get("workspacePath").map(|s| s.trim()).unwrap_or("").to_string();
    if ws.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "WORKSPACE_REQUIRED", "workspacePath is required.");
    }
    let db = st.db.clone();
    match tokio::task::spawn_blocking(move || crate::shadow_vault::get_vault_stats(&db, &ws)).await {
        Ok(v) => ok_json(v),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "VAULT_ERROR", e.to_string()),
    }
}

pub(super) async fn git_clear_tracked(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let ws = body.get("workspacePath").and_then(|v| v.as_str()).map(str::trim).unwrap_or("").to_string();
    if ws.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "WORKSPACE_REQUIRED", "workspacePath is required.");
    }
    if crate::edit_diffs::has_git_dir(std::path::Path::new(&ws)) {
        return ok_json(git::get_status_and_diff(&ws));
    }
    let db = st.db.clone();
    let stats = match tokio::task::spawn_blocking(move || {
        crate::edit_diffs::clear_tracked_diffs(&db, &ws)?;
        Ok::<_, String>(crate::shadow_vault::get_vault_stats(&db, &ws))
    })
    .await
    {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
        Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e.to_string()),
    };
    ok_json(json!({
        "ok": true,
        "isGitRepo": false,
        "diffSource": "tracked",
        "workspacePath": body.get("workspacePath").and_then(|v| v.as_str()).unwrap_or(""),
        "branch": "main",
        "branches": ["main"],
        "ahead": 0,
        "behind": 0,
        "changedFiles": [],
        "vaultStats": stats,
        "totals": { "files": 0, "added": 0, "removed": 0 },
    }))
}

pub(super) async fn git_branches(Query(q): Query<HashMap<String, String>>) -> Response {
    let ws = q.get("workspacePath").map(|s| s.as_str()).unwrap_or(".");
    ok_json(git::list_branches(ws))
}

pub(super) async fn git_stage(Json(body): Json<Value>) -> Response {
    let ws = body.get("workspacePath").and_then(|v| v.as_str()).unwrap_or(".");
    let file = body.get("filePath").and_then(|v| v.as_str()).unwrap_or("");
    let unstage = if let Some(u) = body.get("unstage").and_then(|v| v.as_bool()) {
        u
    } else if let Some(staged) = body.get("staged").and_then(|v| v.as_bool()) {
        !staged
    } else {
        false
    };
    let res = git::stage_file(ws, file, unstage);
    if !res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let msg = res.get("stderr").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("Failed to update staged state.");
        return err_json(StatusCode::BAD_REQUEST, "GIT_STAGE_FAILED", msg);
    }
    ok_json(git::get_status_and_diff(ws))
}

pub(super) async fn git_commit(Json(body): Json<Value>) -> Response {
    let ws = body.get("workspacePath").and_then(|v| v.as_str()).unwrap_or(".");
    let msg = body.get("message").and_then(|v| v.as_str()).unwrap_or("Update");
    let all = body.get("stageAll").and_then(|v| v.as_bool()).unwrap_or(false);
    let res = git::commit_changes(ws, msg, all);
    if !res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let err = res
            .get("stderr")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| res.get("stdout").and_then(|v| v.as_str()).filter(|s| !s.is_empty()))
            .unwrap_or("Git commit failed.");
        return err_json(StatusCode::BAD_REQUEST, "GIT_COMMIT_FAILED", err);
    }
    let status = git::get_status_and_diff(ws);
    let stdout = res.get("stdout").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let commit_hash = stdout
        .split_whitespace()
        .nth(1)
        .map(|s| s.trim_matches(|c| c == '[' || c == ']').to_string())
        .unwrap_or_else(|| "HEAD".to_string());
    ok_json(json!({
        "ok": true,
        "commitHash": commit_hash,
        "summary": stdout,
        "status": status,
    }))
}

pub(super) async fn git_checkout(Json(body): Json<Value>) -> Response {
    let ws = body.get("workspacePath").and_then(|v| v.as_str()).unwrap_or(".");
    let br = body.get("branch").and_then(|v| v.as_str()).unwrap_or("main");
    let create = body.get("create").and_then(|v| v.as_bool()).unwrap_or(false);
    let res = git::checkout_branch(ws, br, create);
    if !res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let err = res.get("stderr").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("Git checkout failed.");
        return err_json(StatusCode::BAD_REQUEST, "GIT_CHECKOUT_FAILED", err);
    }
    ok_json(git::get_status_and_diff(ws))
}

pub(super) async fn git_open(Json(body): Json<Value>) -> Response {
    let target = body.get("workspacePath").or_else(|| body.get("path")).and_then(|v| v.as_str()).unwrap_or(".");
    let app = body
        .get("app")
        .or_else(|| body.get("target"))
        .and_then(|v| v.as_str())
        .unwrap_or("explorer");
    let res = git::open_workspace_external(target, app);
    if !res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let err = res.get("error").and_then(|v| v.as_str()).unwrap_or("Failed to open workspace.");
        return err_json(StatusCode::BAD_REQUEST, "OPEN_FAILED", err);
    }
    let label = if app == "vscode" || app == "code" { "VS Code" } else { "Explorer" };
    ok_json(json!({
        "ok": true,
        "app": app,
        "opened": target,
        "workspacePath": target,
        "message": format!("Opened {target} in {label}."),
    }))
}

pub(super) async fn fs_list(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let dir = q.get("path").map(|s| s.as_str()).unwrap_or(".");
    let ws = q
        .get("workspacePath")
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            q.get("chatId")
                .and_then(|cid| st.db.get_chat(cid).ok().flatten())
                .and_then(|c| c.get("workspacePath").and_then(|v| v.as_str()).map(ToString::to_string))
        });
    let Some(ws_str) = ws else {
        return err_json(StatusCode::FORBIDDEN, "WORKSPACE_REQUIRED", "workspacePath or chatId is required for fs/list.");
    };
    if let Err(reason) = crate::permissions::check_read_path(std::path::Path::new(dir), Some(&ws_str), PermissionLevel::Standard) {
        return err_json(StatusCode::FORBIDDEN, "PERMISSION_DENIED", reason);
    }
    let mut entries = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for ent in rd.flatten().take(250) {
            let path = ent.path();
            let name = ent.file_name().to_string_lossy().to_string();
            let is_dir = path.is_dir();
            let size = ent.metadata().map(|m| m.len()).unwrap_or(0);
            let ext = if is_dir {
                String::new()
            } else {
                path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
            };
            entries.push(json!({
                "name": name,
                "path": path.to_string_lossy().to_string(),
                "isDir": is_dir,
                "size": size,
                "ext": ext
            }));
        }
    }
    entries.sort_by(|a, b| {
        let da = a.get("isDir").and_then(|v| v.as_bool()).unwrap_or(false);
        let db = b.get("isDir").and_then(|v| v.as_bool()).unwrap_or(false);
        db.cmp(&da).then_with(|| {
            let na = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let nb = b.get("name").and_then(|v| v.as_str()).unwrap_or("");
            na.to_lowercase().cmp(&nb.to_lowercase())
        })
    });
    let parent_path = std::path::Path::new(dir)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .filter(|p| !p.is_empty() && p != dir);
    ok_json(json!({ "ok": true, "path": dir, "parentPath": parent_path, "entries": entries }))
}

fn file_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub(super) async fn fs_read(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let p = q.get("path").map(|s| s.as_str()).unwrap_or("");
    let ws = q
        .get("workspacePath")
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            q.get("chatId")
                .and_then(|cid| st.db.get_chat(cid).ok().flatten())
                .and_then(|c| c.get("workspacePath").and_then(|v| v.as_str()).map(ToString::to_string))
        });
    let Some(ws_str) = ws else {
        return err_json(StatusCode::FORBIDDEN, "WORKSPACE_REQUIRED", "workspacePath or chatId is required for fs/read.");
    };
    if let Err(reason) = crate::permissions::check_read_path(std::path::Path::new(p), Some(&ws_str), PermissionLevel::Standard) {
        return err_json(StatusCode::FORBIDDEN, "PERMISSION_DENIED", reason);
    }
    match fs::read(p) {
        Ok(bytes) => {
            let version = file_sha256_hex(&bytes);
            match String::from_utf8(bytes) {
                Ok(content) => ok_json(json!({ "ok": true, "path": p, "content": content, "version": version })),
                Err(e) => err_json(StatusCode::UNSUPPORTED_MEDIA_TYPE, "BINARY_FILE", format!("File is not valid UTF-8: {e}")),
            }
        }
        Err(e) => err_json(StatusCode::NOT_FOUND, "READ_ERROR", e.to_string()),
    }
}

pub(super) async fn fs_write(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let p = body.get("path").and_then(|v| v.as_str()).unwrap_or("");
    let content = body.get("content").and_then(|v| v.as_str()).unwrap_or("");
    let expected_version = body
        .get("expectedVersion")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let force = body.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
    let chat_ctx = body
        .get("chatId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|cid| st.db.get_chat(cid).ok().flatten());
    let (perm, ws) = if let Some(chat) = chat_ctx {
        let cp = PermissionLevel::parse(
            chat.get("permissionLevel").and_then(|v| v.as_str()).unwrap_or("standard"),
        );
        let cw = chat
            .get("workspacePath")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        (cp, cw)
    } else {
        let req_p = PermissionLevel::parse(
            body.get("permissionLevel")
                .and_then(|v| v.as_str())
                .unwrap_or("standard"),
        );
        let clamped = if req_p == PermissionLevel::Full {
            PermissionLevel::Standard
        } else {
            req_p
        };
        let cw = body
            .get("workspacePath")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        (clamped, cw)
    };
    let Some(ws_str) = ws else {
        return err_json(StatusCode::FORBIDDEN, "WORKSPACE_REQUIRED", "workspacePath or chatId is required for fs/write.");
    };
    let target_path = std::path::Path::new(p);
    if let Err(reason) = check_write_path(target_path, Some(&ws_str), perm) {
        return err_json(StatusCode::FORBIDDEN, "PERMISSION_DENIED", reason);
    }
    if !force {
        if let Some(exp) = expected_version {
            match fs::read(target_path) {
                Ok(cur_bytes) => {
                    let cur_ver = file_sha256_hex(&cur_bytes);
                    if cur_ver != exp {
                        let cur_content = String::from_utf8(cur_bytes).ok();
                        return (
                            StatusCode::CONFLICT,
                            Json(json!({
                                "ok": false,
                                "code": "FILE_CONFLICT",
                                "error": "This file changed on disk since you opened it. Reload the latest version or overwrite intentionally.",
                                "currentVersion": cur_ver,
                                "currentContent": cur_content,
                                "deletedOnDisk": false,
                                "details": {
                                    "currentVersion": cur_ver,
                                    "currentContent": cur_content,
                                    "deletedOnDisk": false,
                                },
                            })),
                        )
                            .into_response();
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return (
                        StatusCode::CONFLICT,
                        Json(json!({
                            "ok": false,
                            "code": "FILE_CONFLICT",
                            "error": "This file was deleted on disk since you opened it. Save again with Overwrite to recreate it.",
                            "deletedOnDisk": true,
                            "details": {
                                "deletedOnDisk": true,
                            },
                        })),
                    )
                        .into_response();
                }
                Err(e) => {
                    return err_json(StatusCode::INTERNAL_SERVER_ERROR, "READ_ERROR", e.to_string());
                }
            }
        }
    }
    let old_snap = crate::edit_diffs::read_existing_file_snapshot(target_path);
    match fs::write(target_path, content) {
        Ok(_) => {
            let new_version = file_sha256_hex(content.as_bytes());
            if let Ok(ref prev_opt) = old_snap {
                crate::edit_diffs::record_file_edit_bytes(
                    &st.db,
                    &ws_str,
                    target_path,
                    prev_opt.as_deref(),
                    Some(content.as_bytes()),
                );
            }
            ok_json(json!({ "ok": true, "path": p, "saved": true, "version": new_version }))
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "WRITE_ERROR", e.to_string()),
    }
}

pub(super) async fn generate_doc(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let kind = body
        .get("kind")
        .or_else(|| body.get("format"))
        .and_then(|v| v.as_str())
        .unwrap_or("pdf");
    let title = body.get("title").and_then(|v| v.as_str()).unwrap_or("Zeto Document");
    let raw_content = body.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let content = if !raw_content.trim().is_empty() {
        raw_content
    } else if let Some(sections) = body.get("sections").and_then(|v| v.as_array()) {
        sections
            .iter()
            .filter_map(|s| {
                let h = s.get("heading").and_then(|v| v.as_str()).unwrap_or("").trim();
                let b = s.get("body").and_then(|v| v.as_str()).unwrap_or("").trim();
                let bullets: Vec<String> = s
                    .get("bullets")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(|t| format!("- {t}")))
                            .collect()
                    })
                    .unwrap_or_default();
                let mut parts = Vec::new();
                if !h.is_empty() { parts.push(format!("## {h}")); }
                if !b.is_empty() { parts.push(b.to_string()); }
                if !bullets.is_empty() { parts.push(bullets.join("\n")); }
                if parts.is_empty() { None } else { Some(parts.join("\n\n")) }
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    } else {
        String::new()
    };
    match docs::generate_document(&st.db.artifacts_dir(), kind, title, &content) {
        Ok(res) => ok_json(res),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DOC_ERROR", e),
    }
}

pub(super) async fn serve_doc(State(st): State<AppState>, AxPath(filename): AxPath<String>) -> Response {
    let safe_name = PathBuf::from(&filename)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let full = {
        let p = st.db.artifacts_dir().join(&safe_name);
        if p.exists() {
            p
        } else {
            skills::temp_screenshots_dir().join(&safe_name)
        }
    };
    match fs::read(&full) {
        Ok(bytes) => {
            let lower = safe_name.to_lowercase();
            let (ct, csp, disp) = if lower.ends_with(".pdf") {
                ("application/pdf", "default-src 'none'; frame-ancestors 'self' http://127.0.0.1:* http://localhost:* http://tauri.localhost https://tauri.localhost", "inline")
            } else if lower.ends_with(".html") || lower.ends_with(".htm") {
                ("text/html; charset=utf-8", "sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:;", "attachment")
            } else if lower.ends_with(".svg") {
                ("image/svg+xml", "default-src 'none'; style-src 'unsafe-inline'", "attachment")
            } else if lower.ends_with(".png") {
                ("image/png", "default-src 'none'", "inline")
            } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                ("image/jpeg", "default-src 'none'", "inline")
            } else if lower.ends_with(".webp") {
                ("image/webp", "default-src 'none'", "inline")
            } else if lower.ends_with(".gif") {
                ("image/gif", "default-src 'none'", "inline")
            } else if lower.ends_with(".csv") {
                ("text/csv; charset=utf-8", "default-src 'none'", "attachment")
            } else {
                ("application/octet-stream", "default-src 'none'", "attachment")
            };
            (
                [
                    (header::CONTENT_TYPE, ct),
                    (header::CONTENT_SECURITY_POLICY, csp),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                    (header::CONTENT_DISPOSITION, disp),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Document not found."),
    }
}

pub(super) async fn upload_image(State(_st): State<AppState>, Json(body): Json<Value>) -> Response {
    let data_url = body.get("dataUrl").and_then(|v| v.as_str()).unwrap_or("").trim();
    if data_url.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY", "dataUrl is required.");
    }
    let (ext, b64_part) = if let Some(comma) = data_url.find(',') {
        let header_part = data_url[..comma].to_lowercase();
        let ext = if header_part.contains("image/jpeg") || header_part.contains("image/jpg") {
            "jpg"
        } else if header_part.contains("image/webp") {
            "webp"
        } else if header_part.contains("image/gif") {
            "gif"
        } else {
            "png"
        };
        (ext, &data_url[comma + 1..])
    } else {
        ("png", data_url)
    };
    let bytes = match base64::engine::general_purpose::STANDARD.decode(b64_part.trim()) {
        Ok(b) if !b.is_empty() => b,
        _ => return err_json(StatusCode::BAD_REQUEST, "INVALID_IMAGE", "Invalid base64 image data."),
    };
    let filename = format!("paste-{}-{}.{ext}", chrono::Utc::now().timestamp_millis(), &uuid::Uuid::new_v4().simple().to_string()[..6]);
    let full = skills::temp_screenshots_dir().join(&filename);
    if let Err(e) = fs::write(&full, &bytes) {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "WRITE_ERROR", e.to_string());
    }
    skills::prune_temp_screenshots();
    ok_json(json!({
        "ok": true,
        "filename": filename,
        "filePath": full.to_string_lossy().to_string(),
        "url": format!("/api/docs/{filename}"),
        "sizeBytes": bytes.len()
    }))
}

pub(super) async fn web_search_get(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let query = q.get("q").or_else(|| q.get("query")).map(String::as_str).unwrap_or("").trim();
    if query.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY_QUERY", "Missing query parameter `q`.");
    }
    let limit = q
        .get("limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(8);
    let fetch_top = q
        .get("deep")
        .or_else(|| q.get("fetchTop"))
        .map(|s| matches!(s.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);
    match crate::web_search::run_search(&st.llm.http, query, limit, fetch_top).await {
        Ok(res) => ok_json(res),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "SEARCH_ERROR", e),
    }
}

pub(super) async fn web_search_post(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let query = body.get("query").or_else(|| body.get("q")).and_then(|v| v.as_str()).unwrap_or("").trim();
    if query.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY_QUERY", "Missing `query` field.");
    }
    let limit = body.get("limit").and_then(|v| v.as_u64()).unwrap_or(8) as usize;
    let fetch_top = body
        .get("fetchTop")
        .or_else(|| body.get("fetch_top"))
        .or_else(|| body.get("deep"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    match crate::web_search::run_search(&st.llm.http, query, limit, fetch_top).await {
        Ok(res) => ok_json(res),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "SEARCH_ERROR", e),
    }
}

pub(super) async fn browser_state(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let tab_id = q.get("tabId").map(|s| s.as_str());
    ok_json(st.browser.state_json_for_tab(tab_id))
}

pub(super) async fn browser_navigate(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let url = body.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
    if url.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "MISSING_URL", "url is required.");
    }
    let tab_id = body.get("tabId").and_then(|v| v.as_str());
    let headless = body.get("headless").and_then(|v| v.as_bool());
    match st.browser.navigate_tab(tab_id, url, headless).await {
        Ok(state) => ok_json(state),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "BROWSER_ERROR", e),
    }
}

pub(super) async fn browser_action(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    match st.browser.action_internal(&body).await {
        Ok(state) => ok_json(state),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "BROWSER_ERROR", e),
    }
}

pub(super) async fn browser_dom(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let tab_id = q.get("tabId").map(|s| s.as_str());
    let max_el = q
        .get("maxElements")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(45)
        .clamp(5, 120);
    match st.browser.read_tab_dom(tab_id, max_el).await {
        Ok(dom) => ok_json(dom),
        Err(e) => ok_json(json!({
            "ok": false,
            "running": false,
            "url": "",
            "title": "",
            "interactiveCount": 0,
            "elements": [],
            "error": e
        })),
    }
}

pub(super) async fn browser_network(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let tab_id = q.get("tabId").map(|s| s.as_str());
    let limit = q
        .get("limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(120);
    ok_json(st.browser.network_and_console(tab_id, limit))
}

pub(super) async fn browser_snapshot(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let tab_id = q.get("tabId").map(|s| s.as_str());
    let max_refs = q
        .get("maxRefs")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(80)
        .clamp(10, 200);
    match st.browser.snapshot_ax_tree(tab_id, max_refs).await {
        Ok(snap) => ok_json(snap),
        Err(e) => ok_json(json!({
            "ok": false,
            "running": false,
            "url": "",
            "title": "",
            "refCount": 0,
            "snapshot": "",
            "refs": [],
            "error": e
        })),
    }
}

pub(super) async fn browser_discover(State(st): State<AppState>) -> Response {
    ok_json(st.browser.discover_local_browsers().await)
}

pub(super) async fn browser_launch_local(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let browser = body.get("browser").and_then(|v| v.as_str());
    let port = body.get("port").and_then(|v| v.as_u64()).map(|n| n as u16);
    let url = body.get("url").and_then(|v| v.as_str());
    let headless = body.get("headless").and_then(|v| v.as_bool()).unwrap_or(false);
    let attach = body.get("attach").and_then(|v| v.as_bool()).unwrap_or(true);
    match st.browser.launch_local_browser(browser, port, url, headless, attach).await {
        Ok(res) => ok_json(res),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "BROWSER_LAUNCH_ERROR", e),
    }
}

pub(super) async fn browser_stream(
    State(st): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let tab_id = q.get("tabId").cloned().filter(|s| !s.is_empty());
    let fps = q
        .get("fps")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(10)
        .clamp(1, 15);
    let min_interval = std::time::Duration::from_millis((1000 / fps).max(66));

    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Result<Event, Infallible>>();
    let browser = st.browser.clone();

    tokio::spawn(async move {
        let _ = browser.ensure_monitor_for_tab(tab_id.as_deref()).await;
        let mut frame_rx = browser.subscribe_frames();
        let mut last_sent_seq: u64;

        // Emit immediate initial state snapshot
        let initial = browser.state_json_for_tab(tab_id.as_deref());
        let init_seq = initial.get("frameSeq").and_then(|v| v.as_u64()).unwrap_or(0);
        if tx.send(Ok(Event::default().event("frame").data(initial.to_string()))).is_err() {
            return;
        }
        last_sent_seq = init_seq;

        loop {
            tokio::select! {
                changed = frame_rx.changed() => {
                    if changed.is_err() {
                        break;
                    }
                    let state = browser.state_json_for_tab(tab_id.as_deref());
                    let seq = state.get("frameSeq").and_then(|v| v.as_u64()).unwrap_or(0);
                    if seq != last_sent_seq {
                        last_sent_seq = seq;
                        if tx.send(Ok(Event::default().event("frame").data(state.to_string()))).is_err() {
                            break;
                        }
                        tokio::time::sleep(min_interval).await;
                    }
                }
                _ = tokio::time::sleep(std::time::Duration::from_secs(5)) => {
                    let state = browser.state_json_for_tab(tab_id.as_deref());
                    if tx.send(Ok(Event::default().event("state").data(state.to_string()))).is_err() {
                        break;
                    }
                }
            }
        }
    });

    Sse::new(UnboundedReceiverStream::new(rx)).keep_alive(KeepAlive::default())
}

pub(super) async fn browser_config(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let headless = body.get("headless").and_then(|v| v.as_bool());
    let agent_control = body.get("agentControl").and_then(|v| v.as_bool());
    let mode = body.get("mode").and_then(|v| v.as_str());
    let cdp_url = if body.get("cdpUrl").is_some() {
        Some(body.get("cdpUrl").and_then(|v| v.as_str()))
    } else {
        None
    };
    let cdp_port = if body.get("cdpPort").is_some() {
        Some(body.get("cdpPort").and_then(|v| v.as_u64()).map(|n| n as u16))
    } else {
        None
    };
    if let Some(active_url) = body.get("activeUrl").and_then(|v| v.as_str()) {
        st.browser.set_preferred_url(Some(active_url.to_string()));
    }
    ok_json(st.browser.configure_ext(headless, agent_control, mode, cdp_url, cdp_port).await)
}

pub(super) async fn browser_close(State(st): State<AppState>, body: Option<Json<Value>>) -> Response {
    if let Some(Json(v)) = body {
        if let Some(tid) = v.get("tabId").and_then(|s| s.as_str()).filter(|s| !s.is_empty()) {
            return ok_json(st.browser.close_tab(tid).await);
        }
    }
    ok_json(st.browser.close().await)
}

pub(super) async fn computer_windows() -> Response {
    ok_json(skills::list_windows())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::BrowserService;
    use crate::db::ZetoDb;
    use crate::llm::LlmService;
    use axum::body::to_bytes;

    #[tokio::test]
    async fn fs_write_detects_stale_version_conflict_and_allows_force() {
        let dir = std::env::temp_dir().join(format!("zeto-fs-conf-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("synthetic.txt");
        fs::write(&file, "v1 initial").unwrap();
        let db = ZetoDb::open(Some(dir.join("db"))).unwrap();
        let browser = BrowserService::new(&dir, &dir);
        let (tx, _) = tokio::sync::broadcast::channel(8);
        let st = AppState {
            llm: LlmService::new(db.clone(), browser.clone(), tx.clone()),
            db,
            browser,
            events_tx: tx,
            api_token: "test".into(),
            api_port: 0,
        };
        let ws = dir.to_string_lossy().to_string();
        let fp = file.to_string_lossy().to_string();
        let mut q = HashMap::new();
        q.insert("path".into(), fp.clone());
        q.insert("workspacePath".into(), ws.clone());
        let r1 = fs_read(State(st.clone()), Query(q)).await;
        assert_eq!(r1.status(), StatusCode::OK);
        let b1: Value = serde_json::from_slice(&to_bytes(r1.into_body(), 65536).await.unwrap()).unwrap();
        let v1 = b1["version"].as_str().unwrap().to_string();

        fs::write(&file, "v2 agent edit").unwrap();
        let conflict = fs_write(State(st.clone()), Json(json!({
            "path": fp, "workspacePath": ws, "permissionLevel": "standard",
            "content": "stale overwrite", "expectedVersion": v1
        }))).await;
        assert_eq!(conflict.status(), StatusCode::CONFLICT);
        assert_eq!(fs::read_to_string(&file).unwrap(), "v2 agent edit");
        let cb: Value = serde_json::from_slice(&to_bytes(conflict.into_body(), 65536).await.unwrap()).unwrap();
        assert_eq!(cb["code"], "FILE_CONFLICT");

        let ok = fs_write(State(st), Json(json!({
            "path": fp, "workspacePath": ws, "permissionLevel": "standard",
            "content": "forced save", "expectedVersion": v1, "force": true
        }))).await;
        assert_eq!(ok.status(), StatusCode::OK);
        assert_eq!(fs::read_to_string(&file).unwrap(), "forced save");
        let _ = fs::remove_dir_all(dir);
    }
}

pub(super) async fn computer_screenshot(State(st): State<AppState>) -> Response {
    ok_json(skills::capture_desktop_screenshot(&st.db.artifacts_dir()))
}

pub(super) async fn trigger_voice_typing() -> Response {
    let triggered = tokio::task::spawn_blocking(skills::trigger_voice_typing)
        .await
        .unwrap_or(false);
    ok_json(json!({ "ok": triggered, "triggered": triggered }))
}