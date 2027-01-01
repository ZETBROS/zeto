pub(crate) mod account_billing;
mod assistant;
mod assistant_call;
mod assistant_turn;
mod chats;
mod connectors;
mod core;
mod crash_api;
pub(crate) mod desktop_auth;
mod desktop_auth_cred;
pub(crate) mod desktop_models;
mod mcp_skills;
mod memory_fmt;
mod messages;
mod org;
pub(crate) mod org_plugins_mcp;
pub(crate) mod org_workspace;
pub(crate) mod org_finance;
pub(crate) mod org_governance;
pub(crate) mod org_settings;
pub(crate) mod org_requests;
pub(crate) mod org_handoff;
mod providers;
mod system_ops;
mod tools_fs_git;
mod usage;
mod workflows;

use crate::browser::BrowserService;
use crate::db::ZetoDb;
use crate::llm::LlmService;
use crate::skills;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use base64::Engine;
use rand::RngCore;
use serde_json::{json, Value};
use tower_http::cors::{AllowOrigin, CorsLayer};

use self::account_billing::{get_billing_api, patch_auto_topup_api, sync_zetbros_account_api};
use self::desktop_auth::{
    cancel_desktop_login_api, desktop_login_status_api, get_desktop_models_api,
    logout_desktop_account_api, start_desktop_login_api,
};
use self::desktop_models::patch_selected_models_api;
use self::assistant::{
    add_assistant_memory, clear_assistant_context, decide_assistant_approval,
    delete_assistant_memory, edit_assistant_memory, get_assistant, get_assistant_state,
    get_tts_status, install_tts, patch_assistant, speak_tts, stop_assistant_sub_agent,
};
use self::assistant_turn::{
    answer_assistant_question, enqueue_assistant_btw, send_assistant_message,
    send_assistant_message_stream, stop_assistant_turn,
};
use self::chats::{
    add_chat_memory, answer_chat_question, create_chat, delete_chat, delete_chat_memory,
    enqueue_chat_btw, fork_chat, get_chat_by_id, get_chat_memories, get_skill_memory_index,
    get_skill_memory_pending, list_chats, patch_chat, save_chat_snapshot_override,
    search_sessions_api, trigger_chat_reflection,
};
use self::connectors::{
    create_connector_api, delete_connector_api, discord_webhook_receive, line_webhook_receive,
    list_connectors_api, mattermost_webhook_receive, mobile_command_api, mobile_status_api,
    slack_webhook_receive, start_connector_api, stop_connector_api, test_connector_api,
    update_connector_api,
};
use self::core::{
    add_groupie_file, add_groupie_memory, bootstrap, bridge_status, check_nickname, create_groupie,
    delete_account, delete_groupie, delete_groupie_file, delete_groupie_memory, get_account,
    health, list_groupies, patch_groupie, update_nickname,
};
use self::mcp_skills::{
    call_mcp_server_tool_api, connect_mcp_server_api, create_goal, create_mcp_server_api,
    create_plan, create_plugin, create_skill_api, create_task, delete_goal, delete_mcp_server_api,
    delete_plan, delete_plugin, delete_skill_api, delete_task, disconnect_mcp_server_api,
    import_mcp_servers_api, list_goals, list_mcp_pool_api, list_plans, list_plugins,
    list_skills_api, list_tasks, patch_goal, patch_plan, patch_plugin, patch_task,
    reset_mcp_pool_api, update_mcp_server_api,
};
use self::messages::{send_chat_message, send_chat_message_stream};
use self::providers::{
    create_provider, delete_provider, disconnect_oauth, fetch_provider_models, list_oauth,
    manual_oauth, oauth_callback, patch_provider, patch_routing, patch_ui_settings, start_oauth,
    test_provider,
};
use self::tools_fs_git::{
    browser_action, browser_close, browser_config, browser_discover, browser_dom,
    browser_launch_local, browser_navigate, browser_network, browser_snapshot, browser_state,
    browser_stream, computer_screenshot, computer_windows, fs_list, fs_read, fs_write,
    generate_doc, git_branches, git_checkout, git_clear_tracked, git_commit, git_open, git_stage, git_status,
    ps_clear, ps_create, ps_delete, ps_list, ps_run, serve_doc, trigger_voice_typing,
    upload_image, vault_create_checkpoint, vault_diff_checkpoint, vault_list_checkpoints,
    vault_restore_checkpoint, vault_restore_file, vault_stats, web_search_get, web_search_post,
};
use self::workflows::{
    ack_pending_wake, clear_workflow_executions_api, create_automation, create_credential_api,
    create_hook, create_workflow_api, delete_automation, delete_credential_api, delete_hook,
    delete_workflow_api, list_automations, list_background_runs, list_credentials_api, list_hooks,
    list_workflow_executions_api, list_workflows_api, patch_automation, patch_hook, replace_hooks,
    run_automation_now, run_workflow_api, schedule_preview_api, spawn_app_event_listener,
    spawn_schedule_ticker, stop_background_run_api, stop_workflow_api, stream_global_events,
    trigger_workflow_webhook_get, trigger_workflow_webhook_post, update_credential_api,
    update_workflow_api,
};

pub const ASSISTANT_CHAT_ID: &str = "head-assistant";

#[derive(Clone)]
pub struct AppState {
    pub db: ZetoDb,
    pub llm: LlmService,
    pub browser: BrowserService,
    pub events_tx: tokio::sync::broadcast::Sender<Value>,
    pub api_token: String,
    pub api_port: u16,
}

pub fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn constant_time_str_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn is_public_api_path(path: &str) -> bool {
    path == "/api/health"
        || path == "/api/oauth/callback"
        || path.starts_with("/api/webhooks/")
        || (path.starts_with("/api/connectors/") && path.ends_with("/webhook"))
        || path.starts_with("/api/mobile/")
}

fn allows_query_token(method: &Method, path: &str) -> bool {
    if *method != Method::GET {
        return false;
    }
    if path == "/api/events" || path == "/api/browser/stream" {
        return true;
    }
    if path.starts_with("/api/docs/") {
        let lower = path.to_ascii_lowercase();
        // Never allow active/scriptable document types to carry the session token in the URL.
        return !lower.ends_with(".html") && !lower.ends_with(".htm") && !lower.ends_with(".svg");
    }
    false
}

fn extract_query_token(query: Option<&str>) -> Option<String> {
    let q = query?;
    for pair in q.split('&') {
        if let Some(val) = pair.strip_prefix("token=") {
            return urlencoding::decode(val)
                .ok()
                .map(|cow| cow.into_owned())
                .or_else(|| Some(val.to_string()));
        }
    }
    None
}

async fn require_api_auth(
    State(st): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    if req.method() == Method::OPTIONS {
        return next.run(req).await;
    }
    let path = req.uri().path();
    if !path.starts_with("/api/") || is_public_api_path(path) {
        return next.run(req).await;
    }

    let expected = st.api_token.trim();
    if expected.is_empty() {
        return err_json(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "Local API session token is not initialized.",
        );
    }

    let bearer_ok = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer ").or_else(|| h.strip_prefix("bearer ")))
        .map(|tok| constant_time_str_eq(tok.trim(), expected))
        .unwrap_or(false);

    if bearer_ok {
        return next.run(req).await;
    }

    if allows_query_token(req.method(), path) {
        if let Some(qtok) = extract_query_token(req.uri().query()) {
            if constant_time_str_eq(qtok.trim(), expected) {
                return next.run(req).await;
            }
        }
    }

    err_json(
        StatusCode::UNAUTHORIZED,
        "UNAUTHORIZED",
        "Missing or invalid local API session token.",
    )
}

fn build_cors_layer() -> CorsLayer {
    #[allow(unused_mut)]
    let mut origins: Vec<HeaderValue> = vec![
        HeaderValue::from_static("http://tauri.localhost"),
        HeaderValue::from_static("https://tauri.localhost"),
        HeaderValue::from_static("tauri://localhost"),
    ];
    #[cfg(debug_assertions)]
    {
        origins.push(HeaderValue::from_static("http://127.0.0.1:4200"));
        origins.push(HeaderValue::from_static("http://localhost:4200"));
    }
    CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, header::ACCEPT])
}

pub(super) fn ok_json(v: Value) -> Response {
    (StatusCode::OK, Json(v)).into_response()
}

/// Strips raw OS/errno numeric suffixes such as `(os error 2)` or `(errno 13)`
/// so API error messages show the plain human-readable reason only.
pub(crate) fn sanitize_error_message(raw: &str) -> String {
    let mut s = raw.to_string();
    loop {
        let lower = s.to_ascii_lowercase();
        let mut removed = false;
        for marker in ["(os error ", "(errno ", "[os error ", "[errno "] {
            if let Some(start) = lower.find(marker) {
                let close = if marker.starts_with('(') { ')' } else { ']' };
                if let Some(rel_end) = lower[start..].find(close) {
                    let end = start + rel_end + 1;
                    let inner = &lower[start + marker.len()..end - 1];
                    if !inner.trim().is_empty() && inner.trim().bytes().all(|b| b.is_ascii_digit()) {
                        s.replace_range(start..end, " ");
                        removed = true;
                        break;
                    }
                }
            }
        }
        if !removed {
            break;
        }
    }
    let cleaned = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = cleaned
        .replace(" .", ".")
        .replace(" ,", ",")
        .replace(" :", ":")
        .replace(" ;", ";")
        .trim()
        .to_string();
    if cleaned.is_empty() {
        "An unexpected error occurred.".to_string()
    } else {
        cleaned
    }
}

pub(super) fn err_json(status: StatusCode, code: &str, msg: impl Into<String>) -> Response {
    let cleaned = sanitize_error_message(&msg.into());
    (
        status,
        Json(json!({ "ok": false, "code": code, "error": cleaned })),
    )
        .into_response()
}

#[cfg(test)]
mod error_sanitize_tests {
    use super::sanitize_error_message;

    #[test]
    fn strips_raw_os_and_errno_codes() {
        assert_eq!(
            sanitize_error_message("The system cannot find the file specified. (os error 2)"),
            "The system cannot find the file specified."
        );
        assert_eq!(
            sanitize_error_message("Access denied (OS error 5)"),
            "Access denied"
        );
        assert_eq!(
            sanitize_error_message("Failed [errno 13]: permission denied"),
            "Failed: permission denied"
        );
        assert_eq!(sanitize_error_message("(os error 2)"), "An unexpected error occurred.");
    }
}

pub fn build_router(state: AppState) -> Router {
    let _ = crate::skill_memory::ensure_layout(&state.db.data_dir);
    crate::tool_cache::init_emergency_pause(&state.db);
    let cors = build_cors_layer();

    Router::new()
        .route("/api/health", get(health))
        .route("/api/events", get(stream_global_events))
        .route("/api/runs", get(list_background_runs))
        .route("/api/runs/{id}/stop", post(stop_background_run_api))
        .route("/api/wakes/{id}/ack", post(ack_pending_wake))
        .route("/api/harness-bridge/status", get(bridge_status))
        .route("/api/bootstrap", get(bootstrap))
        // Account & Billing
        .route("/api/account", get(get_account))
        .route("/api/account/check-nickname", get(check_nickname))
        .route("/api/account/nickname", patch(update_nickname))
        .route("/api/account/delete", post(delete_account))
        .route("/api/account/zetbros/login/start", post(start_desktop_login_api))
        .route("/api/account/zetbros/login/cancel", post(cancel_desktop_login_api))
        .route("/api/account/zetbros/login/status", get(desktop_login_status_api))
        .route("/api/account/zetbros/logout", post(logout_desktop_account_api))
        .route("/api/account/zetbros/models", get(get_desktop_models_api))
        .route("/api/account/zetbros/models/selection", patch(patch_selected_models_api))
        .route("/api/account/zetbros/sync", post(sync_zetbros_account_api))
        .route("/api/billing", get(get_billing_api))
        .route("/api/billing/auto-topup", patch(patch_auto_topup_api))
        // Groupies
        .route("/api/groupies", get(list_groupies).post(create_groupie))
        .route("/api/groupies/{id}", patch(patch_groupie).delete(delete_groupie))
        .route("/api/groupies/{id}/memories", post(add_groupie_memory))
        .route("/api/groupies/{id}/memories/{mem_id}", delete(delete_groupie_memory))
        .route("/api/groupies/{id}/files", post(add_groupie_file))
        .route("/api/groupies/{id}/files/{file_id}", delete(delete_groupie_file))
        // Chats
        .route("/api/chats", get(list_chats).post(create_chat))
        .route("/api/chats/{id}", get(get_chat_by_id).patch(patch_chat).delete(delete_chat))
        .route("/api/chats/{id}/memories", get(get_chat_memories).post(add_chat_memory))
        .route("/api/chats/{id}/memories/{mem_id}", delete(delete_chat_memory))
        .route("/api/sessions/search", get(search_sessions_api))
        .route("/api/skill-memory/index", get(get_skill_memory_index))
        .route("/api/skill-memory/pending", get(get_skill_memory_pending))
        .route("/api/skill-memory/reflect/{chat_id}", post(trigger_chat_reflection))
        .route("/api/skill-memory/chats/{chat_id}/snapshot-override", post(save_chat_snapshot_override))
        .route("/api/learn-mode", get(chats::get_learn_mode_api))
        .route("/api/learn-mode/settings", put(chats::put_learn_mode_settings_api))
        .route("/api/learn-mode/run", post(chats::run_learn_mode_now_api))
        .route("/api/learn-mode/reviews/{id}/approve", post(chats::approve_learn_review_api))
        .route("/api/learn-mode/reviews/{id}/reject", post(chats::reject_learn_review_api))
        .route("/api/chats/{id}/messages", post(send_chat_message))
        .route("/api/chats/{id}/messages/stream", post(send_chat_message_stream))
        .route("/api/chats/{id}/compact", post(chats::compact_chat_api))
        .route("/api/chats/{id}/btw", post(enqueue_chat_btw))
        .route("/api/chats/{id}/questions/{question_id}/answer", post(answer_chat_question))
        .route("/api/chats/{id}/fork", post(fork_chat))
        // Assistant
        .route("/api/assistant", get(get_assistant).patch(patch_assistant))
        .route("/api/assistant/tts/status", get(get_tts_status))
        .route("/api/assistant/tts/install", post(install_tts))
        .route("/api/assistant/tts/speak", post(speak_tts))
        .route("/api/system/voice-typing", post(trigger_voice_typing))
        .route("/api/system/pause", get(system_ops::get_pause_status_api).post(system_ops::pause_system_api))
        .route("/api/system/resume", post(system_ops::resume_system_api))
        .route("/api/system/backup", get(system_ops::export_backup_api))
        .route("/api/system/backup/import", post(system_ops::import_backup_api))
        .route("/api/system/prompt-size", get(system_ops::get_prompt_size_api))
        .route("/api/skills/scan", post(system_ops::scan_skill_api))
        .route(
            "/api/crash-reports",
            get(crash_api::list_crash_reports_api)
                .post(crash_api::create_crash_report_api)
                .delete(crash_api::clear_crash_reports_api),
        )
        .route(
            "/api/crash-reports/config",
            put(crash_api::update_crash_config_api).patch(crash_api::update_crash_config_api),
        )
        .route("/api/crash-reports/send", post(crash_api::send_crash_reports_api))
        .route("/api/crash-reports/test", post(crash_api::send_test_crash_report_api))
        .route("/api/crash-reports/bug", post(crash_api::create_user_bug_report_api))
        .route("/api/crash-reports/open-folder", post(crash_api::open_bug_reports_folder_api))
        .route("/api/diagnostics", get(crash_api::diagnostics_api))
        .route("/api/assistant/state", get(get_assistant_state))
        .route("/api/assistant/clear-context", post(clear_assistant_context))
        .route("/api/assistant/stop", post(stop_assistant_turn))
        .route("/api/assistant/sub-agents/{agent_id}/stop", post(stop_assistant_sub_agent))
        .route("/api/assistant/approvals/{message_id}", post(decide_assistant_approval))
        .route("/api/assistant/messages", post(send_assistant_message))
        .route("/api/assistant/messages/stream", post(send_assistant_message_stream))
        .route("/api/assistant/call/start", post(assistant_call::start_assistant_call))
        .route("/api/assistant/call/stream", post(assistant_call::stream_assistant_call_turn))
        .route("/api/assistant/call/end", post(assistant_call::end_assistant_call))
        .route("/api/assistant/btw", post(enqueue_assistant_btw))
        .route("/api/assistant/questions/{question_id}/answer", post(answer_assistant_question))
        .route("/api/assistant/memories", post(add_assistant_memory))
        .route("/api/assistant/memories/edit", post(edit_assistant_memory))
        .route("/api/assistant/memories/{mem_id}", delete(delete_assistant_memory))
        // Settings & Providers
        .route("/api/hooks", get(list_hooks).post(create_hook).put(replace_hooks))
        .route("/api/hooks/{id}", patch(patch_hook).delete(delete_hook))
        .route("/api/settings", patch(patch_ui_settings))
        .route("/api/settings/ui", patch(patch_ui_settings))
        .route("/api/settings/usage", get(usage::get_usage_api))
        .route("/api/settings/routing", patch(patch_routing))
        .route("/api/settings/providers", post(create_provider))
        .route("/api/settings/providers/{id}", patch(patch_provider).delete(delete_provider))
        .route("/api/settings/providers/{id}/test", post(test_provider))
        .route("/api/settings/providers/{id}/fetch-models", post(fetch_provider_models))
        // OAuth
        .route("/api/oauth/connections", get(list_oauth))
        .route("/api/oauth/{id}/start", post(start_oauth))
        .route("/api/oauth/{id}/disconnect", post(disconnect_oauth))
        .route("/api/oauth/{id}/manual", post(manual_oauth))
        .route("/api/oauth/{id}/complete", post(manual_oauth))
        .route("/api/oauth/callback", get(oauth_callback))
        // PowerShell
        .route("/api/powershell/tabs", get(ps_list).post(ps_create))
        .route("/api/powershell/tabs/{id}", delete(ps_delete))
        .route("/api/powershell/tabs/{id}/clear", post(ps_clear))
        .route("/api/powershell/run", post(ps_run))
        // Git & Filesystem
        .route("/api/git/status", get(git_status))
        .route("/api/git/tracked/clear", post(git_clear_tracked))
        .route("/api/vault/checkpoints", get(vault_list_checkpoints).post(vault_create_checkpoint))
        .route("/api/vault/diff", get(vault_diff_checkpoint))
        .route("/api/vault/restore", post(vault_restore_checkpoint))
        .route("/api/vault/restore-file", post(vault_restore_file))
        .route("/api/vault/stats", get(vault_stats))
        .route("/api/git/branches", get(git_branches))
        .route("/api/git/stage", post(git_stage))
        .route("/api/git/commit", post(git_commit))
        .route("/api/git/checkout", post(git_checkout))
        .route("/api/git/open", post(git_open))
        .route("/api/git/open-external", post(git_open))
        .route("/api/fs/list", get(fs_list))
        .route("/api/fs/read", get(fs_read))
        .route("/api/fs/write", post(fs_write))
        // Automations, Plugins, Docs, Computer Use
        .route("/api/automations", get(list_automations).post(create_automation))
        .route("/api/automations/{id}", patch(patch_automation).delete(delete_automation))
        .route("/api/automations/{id}/run", post(run_automation_now))
        .route("/api/workflows", get(list_workflows_api).post(create_workflow_api))
        .route("/api/workflows/schedule-preview", get(schedule_preview_api))
        .route(
            "/api/workflows/{id}",
            axum::routing::put(update_workflow_api)
                .patch(update_workflow_api)
                .delete(delete_workflow_api),
        )
        .route("/api/workflows/{id}/run", post(run_workflow_api))
        .route("/api/workflows/{id}/stop", post(stop_workflow_api))
        .route(
            "/api/workflows/{id}/executions",
            get(list_workflow_executions_api).delete(clear_workflow_executions_api),
        )
        .route(
            "/api/webhooks/{id}",
            get(trigger_workflow_webhook_get).post(trigger_workflow_webhook_post),
        )
        .route("/api/credentials", get(list_credentials_api).post(create_credential_api))
        .route(
            "/api/credentials/{id}",
            axum::routing::put(update_credential_api)
                .patch(update_credential_api)
                .delete(delete_credential_api),
        )
        .route("/api/goals", get(list_goals).post(create_goal))
        .route("/api/goals/{id}", patch(patch_goal).delete(delete_goal))
        .route("/api/plans", get(list_plans).post(create_plan))
        .route("/api/plans/{id}", patch(patch_plan).delete(delete_plan))
        .route("/api/tasks", get(list_tasks).post(create_task))
        .route("/api/tasks/{id}", patch(patch_task).delete(delete_task))
        .route("/api/plugins", get(list_plugins).post(create_plugin))
        .route("/api/plugins/install", post(create_plugin))
        .route("/api/plugins/{id}", patch(patch_plugin).delete(delete_plugin))
        .route("/api/skills", get(list_skills_api).post(create_skill_api))
        .route("/api/skills/{id}", delete(delete_skill_api))
        .route("/api/mcp/servers", get(list_plugins).post(create_mcp_server_api))
        .route("/api/mcp/import", post(import_mcp_servers_api))
        .route(
            "/api/mcp/servers/{id}",
            axum::routing::put(update_mcp_server_api)
                .patch(update_mcp_server_api)
                .delete(delete_mcp_server_api),
        )
        .route("/api/mcp/servers/{id}/connect", post(connect_mcp_server_api))
        .route("/api/mcp/servers/{id}/disconnect", post(disconnect_mcp_server_api))
        .route("/api/mcp/servers/{id}/call", post(call_mcp_server_tool_api))
        .route("/api/mcp/pool", get(list_mcp_pool_api))
        .route("/api/mcp/pool/reset", post(reset_mcp_pool_api))
        .route("/api/docs/generate", post(generate_doc))
        .route("/api/docs/create", post(generate_doc))
        .route("/api/docs/{filename}", get(serve_doc))
        .route("/api/uploads", post(upload_image))
        .route("/api/web-search", get(web_search_get).post(web_search_post))
        .route("/api/browser/state", get(browser_state))
        .route("/api/browser/stream", get(browser_stream))
        .route("/api/browser/navigate", post(browser_navigate))
        .route("/api/browser/action", post(browser_action))
        .route("/api/browser/dom", get(browser_dom))
        .route("/api/browser/snapshot", get(browser_snapshot))
        .route("/api/browser/network", get(browser_network))
        .route("/api/browser/discover", get(browser_discover))
        .route("/api/browser/launch-local", post(browser_launch_local))
        .route("/api/browser/config", post(browser_config))
        .route("/api/browser/close", post(browser_close))
        .route("/api/computer/windows", get(computer_windows))
        .route("/api/computer/screenshot", post(computer_screenshot))
        // Messaging Connectors & Mobile Companion (Android / iOS)
        .route("/api/connectors", get(list_connectors_api).post(create_connector_api))
        .route(
            "/api/connectors/{id}",
            axum::routing::put(update_connector_api)
                .patch(update_connector_api)
                .delete(delete_connector_api),
        )
        .route("/api/connectors/{id}/start", post(start_connector_api))
        .route("/api/connectors/{id}/stop", post(stop_connector_api))
        .route("/api/connectors/{id}/test", post(test_connector_api))
        .route("/api/connectors/slack/{id}/webhook", post(slack_webhook_receive))
        .route("/api/connectors/discord/{id}/webhook", post(discord_webhook_receive))
        .route("/api/connectors/line/{id}/webhook", post(line_webhook_receive))
        .route("/api/connectors/mattermost/{id}/webhook", post(mattermost_webhook_receive))
        .route("/api/mobile/status", get(mobile_status_api))
        .route("/api/mobile/command", post(mobile_command_api))
        // My Org & WGO (What's Going On)
        .route("/api/org", get(org::get_org_api).put(org::put_org_api))
        .route("/api/org/plugins-mcp", get(org_plugins_mcp::get_org_plugins_mcp_api).put(org_plugins_mcp::put_org_plugins_mcp_api))
        .route("/api/org/settings", get(org_settings::get_org_settings_api).put(org_settings::put_org_settings_api))
        .route("/api/org/rulebook", get(org_workspace::get_org_rulebook_api).put(org_workspace::put_org_rulebook_api))
        .route("/api/org/ceo-chat", get(org::get_ceo_chat_api))
        .route("/api/org/ceo-requests", get(org_requests::list_ceo_requests_api))
        .route(
            "/api/org/tasks",
            get(org_handoff::list_org_tasks_api).post(org_handoff::assign_org_task_api),
        )
        .route(
            "/api/org/tasks/{id}/status",
            post(org_handoff::update_org_task_api),
        )
        .route(
            "/api/kanban",
            get(crate::kanban::list_kanban_api).post(crate::kanban::create_kanban_api),
        )
        .route(
            "/api/kanban/{id}",
            patch(crate::kanban::patch_kanban_api).delete(crate::kanban::delete_kanban_api),
        )
        .route("/api/kanban/{id}/move", post(crate::kanban::move_kanban_api))
        .route(
            "/api/system/disk-cleanup",
            get(system_ops::scan_disk_cleanup_api).post(system_ops::run_disk_cleanup_api),
        )
        .route("/api/system/cron-resilience", get(system_ops::get_cron_resilience_api))
        .route("/api/skills/audit", get(system_ops::get_skill_audit_state_api))
        .route("/api/org/brief", post(org::brief_ceo_api))
        .route("/api/org/wgo", get(org_governance::get_wgo_api))
        .route(
            "/api/org/finance",
            get(org_finance::get_finance_api).post(org_finance::create_finance_api),
        )
        .route(
            "/api/org/finance/categories",
            post(org_finance::create_finance_category_api),
        )
        .route(
            "/api/org/finance/{id}",
            axum::routing::delete(org_finance::delete_finance_api),
        )
        .route(
            "/api/org/proposals",
            get(org_governance::list_proposals_api).post(org_governance::create_proposal_api),
        )
        .route(
            "/api/org/proposals/{id}/decide",
            post(org_governance::decide_proposal_api),
        )
        .layer(DefaultBodyLimit::max(24 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), require_api_auth))
        .layer(cors)
        .with_state(state)
}

pub async fn start_embedded_server(
    db: ZetoDb,
    preferred_port: Option<u16>,
    api_token: String,
    ready_tx: std::sync::mpsc::SyncSender<Result<u16, String>>,
) {
    skills::prune_temp_screenshots();
    let bind_port = preferred_port.unwrap_or(0);
    let addr = format!("127.0.0.1:{bind_port}");
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) => {
            let _ = ready_tx.send(Err(format!("Failed to bind local API on {addr}: {e}")));
            return;
        }
    };
    let bound_port = match listener.local_addr() {
        Ok(sa) => sa.port(),
        Err(e) => {
            let _ = ready_tx.send(Err(format!("Failed to resolve bound local API port: {e}")));
            return;
        }
    };

    let browser = BrowserService::new(
        db.artifacts_dir().parent().unwrap_or(&db.artifacts_dir()),
        &db.artifacts_dir(),
    );
    let (events_tx, _) = tokio::sync::broadcast::channel(128);
    let llm = LlmService::new(db.clone(), browser.clone(), events_tx.clone());
    let state = AppState {
        db,
        llm,
        browser,
        events_tx,
        api_token,
        api_port: bound_port,
    };
    spawn_schedule_ticker(state.clone());
    spawn_app_event_listener(state.clone());
    crate::learn_mode::spawn_learn_mode_ticker(
        state.db.clone(),
        state.llm.clone(),
        state.events_tx.clone(),
    );
    crate::connectors::auto_start_enabled_connectors(
        state.db.clone(),
        state.llm.clone(),
        state.events_tx.clone(),
    );
    crate::server::desktop_models::spawn_desktop_sync_ticker(
        state.db.clone(),
        state.events_tx.clone(),
    );
    crate::crash_report::spawn_pending_crash_upload(state.db.clone());
    let app = build_router(state);

    let _ = ready_tx.send(Ok(bound_port));
    let _ = axum::serve(listener, app).await;
}

#[cfg(test)]
mod tests {
    use super::memory_fmt::format_memories_list_block;
    use super::*;
    use std::fs;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn api_auth_and_cors_block_unauthenticated_and_untrusted_origins() {
        let dir = std::env::temp_dir().join(format!("zeto-srv-test-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");
        let token = generate_session_token();
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<u16, String>>(1);
        let tok_clone = token.clone();

        let server_handle = tokio::spawn(async move {
            start_embedded_server(db, None, tok_clone, ready_tx).await;
        });

        let port = tokio::task::spawn_blocking(move || {
            ready_rx.recv_timeout(std::time::Duration::from_secs(5))
        })
        .await
        .expect("join ready wait")
        .expect("server ready channel")
        .expect("server bind");
        assert!(port > 0);

        let client = reqwest::Client::new();
        let base = format!("http://127.0.0.1:{port}");

        // 1. /api/health is public
        let r_health = client.get(format!("{base}/api/health")).send().await.unwrap();
        assert_eq!(r_health.status(), 200);

        // 2. Protected routes reject missing or invalid token with 401
        let r_unauth = client.get(format!("{base}/api/bootstrap")).send().await.unwrap();
        assert_eq!(r_unauth.status(), 401);

        let r_ps_unauth = client
            .post(format!("{base}/api/powershell/run"))
            .json(&json!({ "command": "echo hi" }))
            .send()
            .await
            .unwrap();
        assert_eq!(r_ps_unauth.status(), 401);

        // Query token is rejected on non-SSE/non-doc endpoints
        let r_ps_qtok = client
            .post(format!("{base}/api/powershell/run?token={token}"))
            .json(&json!({ "command": "echo hi" }))
            .send()
            .await
            .unwrap();
        assert_eq!(r_ps_qtok.status(), 401);

        // 3. Valid Bearer token succeeds
        let r_auth = client
            .get(format!("{base}/api/bootstrap"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap();
        assert_eq!(r_auth.status(), 200);

        // 4. Webhooks bypass local session token and hit their own gate (404 for unknown id)
        let r_wh = client
            .post(format!("{base}/api/webhooks/nonexistent"))
            .send()
            .await
            .unwrap();
        assert_eq!(r_wh.status(), 404);

        // 5. Untrusted Origin does NOT receive Access-Control-Allow-Origin
        let r_evil_cors = client
            .get(format!("{base}/api/health"))
            .header("Origin", "https://evil.example.com")
            .send()
            .await
            .unwrap();
        assert!(r_evil_cors.headers().get("access-control-allow-origin").is_none());

        // 6. Tauri Origin DOES receive Access-Control-Allow-Origin
        let r_tauri_cors = client
            .get(format!("{base}/api/health"))
            .header("Origin", "http://tauri.localhost")
            .send()
            .await
            .unwrap();
        assert_eq!(
            r_tauri_cors
                .headers()
                .get("access-control-allow-origin")
                .and_then(|v| v.to_str().ok()),
            Some("http://tauri.localhost")
        );

        server_handle.abort();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn two_layer_memory_block_injects_core_and_defers_detailed_entries() {
        let mems = vec![
            json!({ "id": "m1", "tier": "preference", "title": "Tone", "content": "Be concise.", "pinned": true }),
            json!({ "id": "m2", "tier": "user_profile", "title": "Location", "content": "Tokyo, Japan", "pinned": true }),
            json!({ "id": "m3", "tier": "user_profile", "title": "Food", "content": "Likes Japanese curry.", "pinned": false }),
            json!({ "id": "m4", "tier": "episodic", "title": "Build", "content": "[2026-12-24] Shipped Zeto.", "pinned": false }),
        ];
        let block = format_memories_list_block("Chat Memory", &mems, true, true, true).unwrap();
        assert!(block.contains("Be concise."));
        assert!(block.contains("Tokyo, Japan"));
        assert!(!block.contains("Likes Japanese curry."));
        assert!(!block.contains("Shipped Zeto."));
        assert!(block.contains("+2 detailed/episodic memories stored on demand"));
        assert!(block.contains("search_memories"));

        // When only deferred entries exist, emit a tiny retrieval hint without dumping them.
        let deferred_only = vec![
            json!({ "id": "m3", "tier": "user_profile", "title": "Food", "content": "Likes Japanese curry.", "pinned": false }),
        ];
        let hint_only = format_memories_list_block("Chat Memory", &deferred_only, true, true, false).unwrap();
        assert!(!hint_only.contains("Likes Japanese curry."));
        assert!(hint_only.contains("+1 detailed memory stored on demand"));
        assert!(!hint_only.contains("episodic"));
    }
}