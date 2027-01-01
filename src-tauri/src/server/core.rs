use super::{err_json, ok_json, AppState};
use crate::db::{now_date_label, now_time_label, ZetoDb};
use crate::{powershell, skills, workflows};
use axum::extract::{Path as AxPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const GROUPIE_SOURCES_DIR: &str = "groupie-sources";
const MAX_GROUPIE_SOURCE_BYTES: usize = 16 * 1024 * 1024;

fn format_size_label(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn sanitize_source_filename(raw: &str) -> Result<String, String> {
    let base = raw
        .trim()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim_end_matches(['.', ' ']);
    if base.is_empty() || base == "." || base == ".." {
        return Err("Invalid source filename.".to_string());
    }
    let clean: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .collect();
    let trimmed = clean.trim().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return Err("Invalid source filename.".to_string());
    }
    Ok(trimmed.chars().take(180).collect())
}

fn strip_windows_verbatim(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

fn unique_dest_in_dir(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let p = Path::new(filename);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or(filename);
    let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
    for idx in 2..=999 {
        let next_name = if ext.is_empty() {
            format!("{stem}-{idx}")
        } else {
            format!("{stem}-{idx}.{ext}")
        };
        let next = dir.join(next_name);
        if !next.exists() {
            return next;
        }
    }
    dir.join(format!("{}-{filename}", uuid::Uuid::new_v4().simple()))
}

fn write_groupie_source_bytes(
    workspace_path: &str,
    raw_name: &str,
    bytes: &[u8],
    data_dir: &Path,
) -> Result<PathBuf, String> {
    if bytes.len() > MAX_GROUPIE_SOURCE_BYTES {
        return Err(format!(
            "Uploaded source file exceeds the {} MB limit.",
            MAX_GROUPIE_SOURCE_BYTES / (1024 * 1024)
        ));
    }
    let ws = workspace_path.trim();
    if ws.is_empty() {
        return Err("Groupie workspace folder is not configured.".to_string());
    }
    let safe_name = sanitize_source_filename(raw_name)?;
    let sources_dir = Path::new(ws).join(GROUPIE_SOURCES_DIR);
    std::fs::create_dir_all(&sources_dir)
        .map_err(|e| format!("Failed to create Groupie sources folder: {}", crate::server::sanitize_error_message(&e.to_string())))?;
    let canon_dir = std::fs::canonicalize(&sources_dir)
        .map_err(|e| format!("Failed to access Groupie sources folder: {}", crate::server::sanitize_error_message(&e.to_string())))?;
    let dest = unique_dest_in_dir(&canon_dir, &safe_name);
    if !dest.starts_with(&canon_dir) {
        return Err("Destination path escaped Groupie sources folder.".to_string());
    }
    let exe = std::env::current_exe().ok();
    crate::self_repo_guard::check_sensitive_target(&dest, data_dir, exe.as_deref())?;
    std::fs::write(&dest, bytes)
        .map_err(|e| format!("Failed to copy source file: {}", crate::server::sanitize_error_message(&e.to_string())))?;
    Ok(strip_windows_verbatim(&dest))
}

fn remove_copied_groupie_file(workspace_path: &str, file_path: &str) {
    let ws = workspace_path.trim();
    let fp = file_path.trim();
    if ws.is_empty() || fp.is_empty() {
        return;
    }
    let Ok(canon_dir) = std::fs::canonicalize(Path::new(ws).join(GROUPIE_SOURCES_DIR)) else {
        return;
    };
    let Ok(canon_file) = std::fs::canonicalize(Path::new(fp)) else {
        return;
    };
    if canon_file.starts_with(&canon_dir) && canon_file.is_file() {
        let _ = std::fs::remove_file(canon_file);
    }
}

fn decode_upload_base64(raw: &str) -> Result<Vec<u8>, String> {
    let trimmed = raw.trim();
    let b64 = match trimmed.split_once(";base64,") {
        Some((_, rest)) => rest,
        None => trimmed,
    };
    let compact: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return Err("Uploaded file content is empty.".to_string());
    }
    if compact.len() > (MAX_GROUPIE_SOURCE_BYTES * 4) / 3 + 16 {
        return Err(format!(
            "Uploaded source file exceeds the {} MB limit.",
            MAX_GROUPIE_SOURCE_BYTES / (1024 * 1024)
        ));
    }
    base64::engine::general_purpose::STANDARD
        .decode(compact.as_bytes())
        .map_err(|_| "Uploaded file data is not valid base64.".to_string())
}

pub(super) async fn health() -> Response {
    ok_json(json!({ "ok": true, "runtime": "zeto-rust", "version": env!("CARGO_PKG_VERSION") }))
}

pub(super) async fn bridge_status() -> Response {
    ok_json(json!({ "ok": true, "connected": false, "latencyMs": 0 }))
}

pub(super) async fn bootstrap(State(st): State<AppState>) -> Response {
    let _ = st.db.apply_chat_retention_policies();
    let groupies = st.db.list_groupies().unwrap_or_default();
    let chats = st.db.list_chats_summary().unwrap_or_default();
    let assistant = st.db.get_assistant().unwrap_or_else(|_| json!({}));
    let providers = st.db.list_providers(false).unwrap_or_default();
    let oauth = st.llm.list_oauth_with_usage().await.unwrap_or_default();
    let automations = st.db.list_automations().unwrap_or_default();
    let goals = st.db.list_goals().unwrap_or_default();
    let plans = st.db.list_plans().unwrap_or_default();
    let tasks = st.db.list_tasks().unwrap_or_default();
    let plugins: Vec<Value> = st
        .db
        .list_plugins()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| !skills::is_native_skill_plugin(p) && !skills::is_mcp_server(p))
        .collect();
    let mcp_servers = skills::list_mcp_servers_summary(&st.db);
    let ps_tabs = powershell::list_tabs(&st.db).unwrap_or_default();
    let settings = st.db.get_ui_settings().unwrap_or_else(|_| json!({}));
    let routing = st.db.get_routing().unwrap_or_else(|_| json!({}));
    let mut account = st.db.get_account().unwrap_or_else(|_| json!({}));
    if super::desktop_auth::load_token_named(super::desktop_auth::DESKTOP_CRED_TARGET).is_none() {
        if let Some(m) = account.as_object_mut() {
            m.insert("signedIn".into(), json!(false));
            m.insert("email".into(), json!(""));
        }
    }

    ok_json(json!({
        "ok": true,
        "groupies": groupies,
        "chats": chats,
        "assistant": assistant,
        "headAgentMemories": assistant.get("memories").cloned().unwrap_or_else(|| json!([])),
        "headState": st.db.get_head_state().unwrap_or_else(|_| json!({ "northStar": "", "decisions": [], "checklist": [], "updatedAt": "" })),
        "apiProviders": providers,
        "oauthConnections": oauth,
        "automations": automations,
        "backgroundRuns": st.llm.list_background_runs(),
        "pendingWakes": st.llm.list_pending_wakes(),
        "goals": goals,
        "plans": plans,
        "tasks": tasks,
        "plugins": plugins,
        "mcpServers": mcp_servers,
        "psTabs": ps_tabs,
        "settings": settings,
        "routing": routing,
        "account": account,
        "homeDir": crate::db::default_home_dir(),
        "modelCapabilities": st.llm.model_capabilities()
    }))
}

// ── Account ──────────────────────────────────────────────────────────────────
pub(super) async fn get_account(State(st): State<AppState>) -> Response {
    match st.db.get_account() {
        Ok(account) => ok_json(json!({
            "ok": true,
            "account": account,
            "billing": super::desktop_auth::build_desktop_billing_snapshot(&st.db)
        })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn check_nickname(
    State(st): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let nick = q.get("nickname").map(|s| s.as_str()).unwrap_or("");
    let acc = st.db.get_account().unwrap_or_else(|_| json!({}));
    let email = acc.get("email").and_then(|v| v.as_str()).unwrap_or("");
    let available = st.db.is_nickname_available(nick, email).unwrap_or(false);
    ok_json(json!({ "ok": true, "available": available }))
}

pub(super) async fn update_nickname(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let nick = body.get("nickname").and_then(|v| v.as_str()).unwrap_or("");
    match st.db.update_nickname(nick) {
        Ok(account) => {
            let saved = account
                .get("nickname")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            ok_json(json!({ "ok": true, "nickname": saved, "account": account }))
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID_NAME", e),
    }
}

pub(super) async fn delete_account(State(st): State<AppState>) -> Response {
    super::desktop_auth::revoke_and_clear_session(&st.db).await;
    match st.db.delete_account() {
        Ok(_) => ok_json(json!({ "ok": true })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

// ── Groupies ─────────────────────────────────────────────────────────────────
pub(super) async fn list_groupies(State(st): State<AppState>) -> Response {
    ok_json(json!({ "ok": true, "groupies": st.db.list_groupies().unwrap_or_default() }))
}

pub(super) async fn create_groupie(State(st): State<AppState>, Json(mut body): Json<Value>) -> Response {
    let id = format!("grp-{}", uuid::Uuid::new_v4().simple());
    if let Some(m) = body.as_object_mut() {
        m.insert("id".into(), json!(id));
        if !m.contains_key("createdAt") {
            m.insert("createdAt".into(), json!(format!("{} · {}", now_date_label(), now_time_label())));
        }
        let is_individual = m.get("memoryType").and_then(|v| v.as_str()) == Some("individual");
        if is_individual || !m.contains_key("sharedMemories") {
            m.insert("sharedMemories".into(), json!([]));
        } else if let Some(arr) = m.get_mut("sharedMemories").and_then(|v| v.as_array_mut()) {
            // Every Groupie's episodic memory always starts fresh.
            arr.retain(|item| {
                ZetoDb::normalize_memory_tier(
                    item.get("tier").and_then(|v| v.as_str()).unwrap_or("preference"),
                ) != "episodic"
            });
        }
        if !m.contains_key("sourceFiles") {
            m.insert("sourceFiles".into(), json!([]));
        }
    }
    match st.db.upsert_groupie(&body) {
        Ok(groupie) => (StatusCode::CREATED, Json(json!({ "ok": true, "groupie": groupie }))).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID", e),
    }
}

pub(super) async fn patch_groupie(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(patch): Json<Value>,
) -> Response {
    let Some(mut cur) = st.db.get_groupie(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Groupie not found.");
    };
    if let (Some(cm), Some(pm)) = (cur.as_object_mut(), patch.as_object()) {
        for (k, v) in pm {
            if k != "id" {
                cm.insert(k.clone(), v.clone());
            }
        }
    }
    match st.db.upsert_groupie(&cur) {
        Ok(groupie) => ok_json(json!({ "ok": true, "groupie": groupie })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn delete_groupie(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let deleted = st.db.delete_groupie(&id).unwrap_or(false);
    ok_json(json!({ "ok": true, "deleted": deleted }))
}

pub(super) async fn add_groupie_memory(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let title = body.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
    let content = body.get("content").and_then(|v| v.as_str()).unwrap_or("").trim();
    if content.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY", "Memory content cannot be empty.");
    }
    let tier = ZetoDb::normalize_memory_tier(
        body.get("tier").and_then(|v| v.as_str()).unwrap_or("preference"),
    );
    let pinned = body.get("pinned").and_then(|v| v.as_bool()).or(Some(true));
    let stamped = crate::llm::stamp_episodic_if_needed(tier, content);
    match st.db.add_groupie_memory_dedup(&id, tier, title, &stamped, pinned) {
        Ok((entry, groupie)) => {
            let mem = entry.unwrap_or_else(|| json!({ "tier": tier, "title": title, "content": stamped }));
            workflows::dispatch_app_event(
                st.db.clone(),
                st.llm.clone(),
                st.events_tx.clone(),
                "memory_saved",
                json!({ "scope": "groupie", "groupieId": id, "memory": mem, "output": stamped }),
            );
            ok_json(json!({
                "ok": true,
                "groupie": groupie,
                "memory": mem,
            }))
        }
        Err(e) if e.contains("not found") => err_json(StatusCode::NOT_FOUND, "NOT_FOUND", e),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn delete_groupie_memory(
    State(st): State<AppState>,
    AxPath((id, mem_id)): AxPath<(String, String)>,
) -> Response {
    let Some(mut cur) = st.db.get_groupie(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Groupie not found.");
    };
    let mems: Vec<Value> = cur
        .get("sharedMemories")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|m| m.get("id").and_then(|v| v.as_str()) != Some(&mem_id))
        .collect();
    if let Some(cm) = cur.as_object_mut() {
        cm.insert("sharedMemories".into(), json!(mems));
    }
    match st.db.upsert_groupie(&cur) {
        Ok(groupie) => ok_json(json!({ "ok": true, "groupie": groupie })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn add_groupie_file(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(mut body): Json<Value>,
) -> Response {
    let Some(mut cur) = st.db.get_groupie(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Groupie not found.");
    };
    let ws = cur
        .get("workspacePath")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let raw_name = body
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let upload_b64 = body
        .get("contentBase64")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    if let Some(m) = body.as_object_mut() {
        m.remove("contentBase64");
    }

    if let Some(b64) = upload_b64 {
        if raw_name.is_empty() {
            return err_json(StatusCode::BAD_REQUEST, "INVALID_INPUT", "Source filename is required.");
        }
        let bytes = match decode_upload_base64(&b64) {
            Ok(b) => b,
            Err(e) => return err_json(StatusCode::BAD_REQUEST, "UPLOAD_ERROR", e),
        };
        let byte_len = bytes.len();
        let data_dir = st.db.data_dir.clone();
        let ws_clone = ws.clone();
        let name_clone = raw_name.clone();
        let copied_path = match tokio::task::spawn_blocking(move || {
            write_groupie_source_bytes(&ws_clone, &name_clone, &bytes, &data_dir)
        })
        .await
        {
            Ok(Ok(p)) => p,
            Ok(Err(e)) => return err_json(StatusCode::BAD_REQUEST, "COPY_ERROR", e),
            Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, "COPY_ERROR", crate::server::sanitize_error_message(&e.to_string())),
        };
        let display_name = copied_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&raw_name)
            .to_string();
        if let Some(m) = body.as_object_mut() {
            m.insert("name".into(), json!(display_name));
            m.insert("path".into(), json!(copied_path.to_string_lossy().to_string()));
            m.insert("copied".into(), json!(true));
            m.insert("sizeBytes".into(), json!(byte_len));
            m.insert("sizeLabel".into(), json!(format_size_label(byte_len)));
            m.entry("kind").or_insert_with(|| json!(if display_name.ends_with(".md") || display_name.ends_with(".txt") { "doc" } else { "code" }));
        }
    } else {
        let manual_path = body.get("path").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let snippet = body.get("snippet").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if !manual_path.is_empty() && Path::new(&manual_path).is_file() {
            if let Some(m) = body.as_object_mut() {
                m.insert("copied".into(), json!(false));
            }
        } else if !snippet.is_empty() && !raw_name.is_empty() && !snippet.starts_with("// Linked source file:") {
            let bytes = snippet.as_bytes().to_vec();
            let byte_len = bytes.len();
            let data_dir = st.db.data_dir.clone();
            let ws_clone = ws.clone();
            let name_clone = raw_name.clone();
            let copied_path = match tokio::task::spawn_blocking(move || {
                write_groupie_source_bytes(&ws_clone, &name_clone, &bytes, &data_dir)
            })
            .await
            {
                Ok(Ok(p)) => p,
                Ok(Err(e)) => return err_json(StatusCode::BAD_REQUEST, "COPY_ERROR", e),
                Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, "COPY_ERROR", crate::server::sanitize_error_message(&e.to_string())),
            };
            if let Some(m) = body.as_object_mut() {
                m.insert("path".into(), json!(copied_path.to_string_lossy().to_string()));
                m.insert("copied".into(), json!(true));
                m.insert("sizeBytes".into(), json!(byte_len));
                m.insert("sizeLabel".into(), json!(format_size_label(byte_len)));
            }
        } else {
            return err_json(
                StatusCode::BAD_REQUEST,
                "FILE_NOT_FOUND",
                "Source file does not exist on disk. Upload the file or provide an existing file path.",
            );
        }
    }

    if let Some(m) = body.as_object_mut() {
        m.entry("id").or_insert_with(|| json!(format!("src-{}", uuid::Uuid::new_v4().simple())));
        m.entry("addedAt").or_insert_with(|| json!(now_date_label()));
    }
    let mut files = cur.get("sourceFiles").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    files.push(body);
    if let Some(cm) = cur.as_object_mut() {
        cm.insert("sourceFiles".into(), json!(files));
    }
    match st.db.upsert_groupie(&cur) {
        Ok(groupie) => ok_json(json!({ "ok": true, "groupie": groupie })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn delete_groupie_file(
    State(st): State<AppState>,
    AxPath((id, file_id)): AxPath<(String, String)>,
) -> Response {
    let Some(mut cur) = st.db.get_groupie(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Groupie not found.");
    };
    let ws = cur
        .get("workspacePath")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let existing = cur
        .get("sourceFiles")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for f in &existing {
        if f.get("id").and_then(Value::as_str) == Some(&file_id)
            && f.get("copied").and_then(Value::as_bool) == Some(true)
        {
            if let Some(fp) = f.get("path").and_then(Value::as_str) {
                remove_copied_groupie_file(&ws, fp);
            }
        }
    }
    let files: Vec<Value> = existing
        .into_iter()
        .filter(|f| f.get("id").and_then(|v| v.as_str()) != Some(&file_id))
        .collect();
    if let Some(cm) = cur.as_object_mut() {
        cm.insert("sourceFiles".into(), json!(files));
    }
    match st.db.upsert_groupie(&cur) {
        Ok(groupie) => ok_json(json!({ "ok": true, "groupie": groupie })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

#[cfg(test)]
mod groupie_source_tests {
    use super::*;

    #[test]
    fn copies_deduplicates_sanitizes_and_cleans_groupie_source_files() {
        let base = std::env::temp_dir().join(format!("zeto-grp-src-{}", uuid::Uuid::new_v4().simple()));
        let ws = base.join("ws");
        let data_dir = base.join("data");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&data_dir).unwrap();

        let p1 = write_groupie_source_bytes(&ws.to_string_lossy(), "../evil/notes.txt", b"hello", &data_dir).unwrap();
        assert!(p1.ends_with("notes.txt"));
        assert!(p1.parent().unwrap().ends_with(GROUPIE_SOURCES_DIR));
        assert_eq!(std::fs::read(&p1).unwrap(), b"hello");

        let p2 = write_groupie_source_bytes(&ws.to_string_lossy(), "notes.txt", b"world", &data_dir).unwrap();
        assert_ne!(p1, p2);
        assert!(p2.ends_with("notes-2.txt"));
        assert_eq!(std::fs::read(&p2).unwrap(), b"world");

        remove_copied_groupie_file(&ws.to_string_lossy(), &p1.to_string_lossy());
        assert!(!p1.exists());
        assert!(p2.exists());

        let _ = std::fs::remove_dir_all(base);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn health_version_agrees_with_release_metadata() {
        let body = axum::body::to_bytes(health().await.into_body(), 4096)
            .await
            .expect("health body");
        let health: Value = serde_json::from_slice(&body).expect("health json");
        let version = env!("CARGO_PKG_VERSION");
        assert_eq!(health["version"], version);

        for (name, raw) in [
            ("tauri.conf.json", include_str!("../../tauri.conf.json")),
            ("package.json", include_str!("../../../package.json")),
        ] {
            let metadata: Value = serde_json::from_str(raw).expect(name);
            assert_eq!(metadata["version"], version, "{name}");
        }
        let cli = include_str!("../../../zeto-cli/Cargo.toml");
        assert!(
            cli.lines().any(|line| line.trim() == format!("version = \"{version}\"")),
            "zeto-cli/Cargo.toml"
        );
    }
}
