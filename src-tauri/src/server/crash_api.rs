use super::{err_json, ok_json, AppState};
use crate::crash_report;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};

pub(super) async fn list_crash_reports_api(State(st): State<AppState>) -> Response {
    let _ = crash_report::ensure_bug_reports_dir(&st.db.data_dir);
    let config = crash_report::load_config(&st.db);
    let reports = crash_report::list_reports(&st.db);
    let pending_count = reports.iter().filter(|r| !r.sent).count();
    ok_json(json!({
        "ok": true,
        "config": {
            "enabled": config.enabled,
            "autoSend": config.auto_send,
        },
        "folderName": "bug-reports",
        "folderReady": crash_report::bug_reports_dir(&st.db.data_dir).is_dir(),
        "reports": reports,
        "pendingCount": pending_count,
        "remoteConfigured": !config.endpoint.trim().is_empty(),
        "appVersion": env!("CARGO_PKG_VERSION"),
    }))
}

pub(super) async fn create_crash_report_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let source = body
        .get("source")
        .and_then(|v| v.as_str())
        .unwrap_or("frontend_error");
    let message = body
        .get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if message.is_empty() {
        return err_json(
            StatusCode::BAD_REQUEST,
            "EMPTY_MESSAGE",
            "Bug report message is required.",
        );
    }
    let location = body
        .get("location")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let stack = body.get("stack").and_then(|v| v.as_str()).unwrap_or("");

    let created = match crash_report::record_crash_report(&st.db, source, message, location, stack, false) {
        Ok(opt) => opt,
        Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, "CRASH_STORE_ERROR", e),
    };

    if let Some(rec) = created.clone() {
        let cfg = crash_report::load_config(&st.db);
        if cfg.auto_send && !cfg.endpoint.trim().is_empty() {
            let db_clone = st.db.clone();
            let id = rec.id.clone();
            tokio::spawn(async move {
                let _ = crash_report::send_pending_reports(&db_clone, Some(&id)).await;
            });
        }
    }

    ok_json(json!({
        "ok": true,
        "recorded": created.is_some(),
        "report": created,
    }))
}

pub(super) async fn create_user_bug_report_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let title = body
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let description = body
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if title.is_empty() && description.is_empty() {
        return err_json(
            StatusCode::BAD_REQUEST,
            "EMPTY_REPORT",
            "Please enter a short summary or description.",
        );
    }
    let msg = if title.is_empty() { description } else { title };
    match crash_report::record_crash_report(
        &st.db,
        "user_report",
        msg,
        "Settings -> Updates",
        description,
        true,
    ) {
        Ok(Some(rec)) => {
            let cfg = crash_report::load_config(&st.db);
            let remote_configured = !cfg.endpoint.trim().is_empty();
            if remote_configured {
                let send_res = crash_report::send_pending_reports(&st.db, Some(&rec.id)).await;
                let sent = send_res.get("sent").and_then(|v| v.as_u64()).unwrap_or(0) > 0;
                let send_error = send_res
                    .get("errors")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|v| v.as_str())
                    .or_else(|| send_res.get("error").and_then(|v| v.as_str()))
                    .map(str::to_string);
                ok_json(json!({
                    "ok": true,
                    "delivered": sent,
                    "remoteConfigured": true,
                    "sendError": send_error,
                    "report": rec,
                    "reports": crash_report::list_reports(&st.db),
                }))
            } else {
                ok_json(json!({
                    "ok": true,
                    "delivered": false,
                    "remoteConfigured": false,
                    "report": rec,
                    "reports": crash_report::list_reports(&st.db),
                }))
            }
        }
        Ok(None) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "CRASH_STORE_ERROR", "Bug report was not saved."),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "CRASH_STORE_ERROR", e),
    }
}

pub(super) async fn open_bug_reports_folder_api(State(st): State<AppState>) -> Response {
    match crash_report::open_bug_reports_folder(&st.db) {
        Ok(_) => ok_json(json!({ "ok": true, "folderName": "bug-reports" })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "OPEN_FOLDER_ERROR", e),
    }
}

pub(super) async fn diagnostics_api(State(st): State<AppState>) -> Response {
    let bug_dir_ready = crash_report::ensure_bug_reports_dir(&st.db.data_dir).is_ok();
    let reports = crash_report::list_reports(&st.db);
    let pending = reports.iter().filter(|r| !r.sent).count();
    let db_healthy = st.db.get_account().is_ok();
    let cfg = crash_report::load_config(&st.db);
    let browser_attached = st.browser.is_attached_to_inapp_webview();
    ok_json(json!({
        "ok": true,
        "appVersion": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "dbHealthy": db_healthy,
        "bugReportsReady": bug_dir_ready,
        "bugReportsCount": reports.len(),
        "pendingReports": pending,
        "remoteConfigured": !cfg.endpoint.trim().is_empty(),
        "browserAttached": browser_attached,
    }))
}

pub(super) async fn update_crash_config_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    match crash_report::save_config(&st.db, &body) {
        Ok(config) => ok_json(json!({
            "ok": true,
            "config": {
                "enabled": config.enabled,
                "autoSend": config.auto_send,
            },
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID_CONFIG", e),
    }
}

pub(super) async fn send_crash_reports_api(
    State(st): State<AppState>,
    body: Option<Json<Value>>,
) -> Response {
    let only_id = body
        .as_ref()
        .and_then(|j| j.get("id"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let result = crash_report::send_pending_reports(&st.db, only_id).await;
    ok_json(result)
}

pub(super) async fn send_test_crash_report_api(State(st): State<AppState>) -> Response {
    let created = match crash_report::record_crash_report(
        &st.db,
        "manual_test",
        "Diagnostic test report generated from Zeto Settings.",
        "Settings -> Updates & Diagnostics",
        "No error occurred. This verifies local sanitization and bug-reports folder storage.",
        true,
    ) {
        Ok(Some(rec)) => rec,
        Ok(None) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, "CRASH_STORE_ERROR", "Test report not saved."),
        Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, "CRASH_STORE_ERROR", e),
    };

    let cfg = crash_report::load_config(&st.db);
    if cfg.endpoint.trim().is_empty() {
        return ok_json(json!({
            "ok": true,
            "sent": 0,
            "savedOnly": true,
            "message": "Test report saved safely in the bug-reports folder.",
            "report": created,
            "reports": crash_report::list_reports(&st.db),
        }));
    }

    let mut res = crash_report::send_pending_reports(&st.db, Some(&created.id)).await;
    if let Some(m) = res.as_object_mut() {
        m.insert("report".into(), json!(created));
    }
    ok_json(res)
}

pub(super) async fn clear_crash_reports_api(State(st): State<AppState>) -> Response {
    match crash_report::clear_reports(&st.db) {
        Ok(removed) => ok_json(json!({
            "ok": true,
            "removed": removed,
            "reports": [],
        })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "CRASH_CLEAR_ERROR", e),
    }
}
