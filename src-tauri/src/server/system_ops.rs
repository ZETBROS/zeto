use super::{err_json, ok_json, AppState};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

pub(super) async fn get_pause_status_api() -> Response {
    ok_json(json!({
        "ok": true,
        "paused": crate::tool_cache::is_emergency_paused(),
    }))
}

pub(super) async fn pause_system_api(State(st): State<AppState>) -> Response {
    match crate::tool_cache::set_emergency_paused(&st.db, Some(&st.events_tx), true) {
        Ok(paused) => ok_json(json!({ "ok": true, "paused": paused })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "PAUSE_ERROR", e),
    }
}

pub(super) async fn resume_system_api(State(st): State<AppState>) -> Response {
    match crate::tool_cache::set_emergency_paused(&st.db, Some(&st.events_tx), false) {
        Ok(paused) => ok_json(json!({ "ok": true, "paused": paused })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "RESUME_ERROR", e),
    }
}

pub(super) async fn export_backup_api(State(st): State<AppState>) -> Response {
    match crate::backup::export_backup_zip(&st.db) {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/zip"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"zeto-backup.zip\"",
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "BACKUP_ERROR", e),
    }
}

pub(super) async fn import_backup_api(State(st): State<AppState>, body: Bytes) -> Response {
    if body.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY_BACKUP", "Backup ZIP payload is empty.");
    }
    match crate::backup::import_backup_zip(&st.db, &body) {
        Ok(res) => {
            let _ = st.events_tx.send(json!({ "type": "backup_imported", "summary": res }));
            ok_json(res)
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, "BACKUP_IMPORT_ERROR", e),
    }
}

pub(super) async fn scan_disk_cleanup_api(
    State(st): State<AppState>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let max_age_days = params
        .get("maxAgeDays")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(7);
    let data_dir = st.db.data_dir.clone();
    let report = match tokio::task::spawn_blocking(move || {
        crate::disk_cleanup::scan_cleanup_targets(&data_dir, max_age_days)
    })
    .await
    {
        Ok(mut r) => {
            r.errors = r.errors.into_iter().map(|e| crate::server::sanitize_error_message(&e)).collect();
            r
        }
        Err(e) => {
            return err_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                "CLEANUP_SCAN_ERROR",
                crate::server::sanitize_error_message(&e.to_string()),
            );
        }
    };
    ok_json(json!({ "ok": true, "report": report }))
}

pub(super) async fn run_disk_cleanup_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let max_age_days = body
        .get("maxAgeDays")
        .and_then(|v| v.as_u64())
        .unwrap_or(7);
    let dry_run = body
        .get("dryRun")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let data_dir = st.db.data_dir.clone();
    let report = match tokio::task::spawn_blocking(move || {
        crate::disk_cleanup::run_disk_cleanup(&data_dir, max_age_days, dry_run)
    })
    .await
    {
        Ok(mut r) => {
            r.errors = r.errors.into_iter().map(|e| crate::server::sanitize_error_message(&e)).collect();
            r
        }
        Err(e) => {
            return err_json(
                StatusCode::INTERNAL_SERVER_ERROR,
                "CLEANUP_RUN_ERROR",
                crate::server::sanitize_error_message(&e.to_string()),
            );
        }
    };
    ok_json(json!({ "ok": true, "report": report }))
}

pub(super) async fn get_cron_resilience_api(State(st): State<AppState>) -> Response {
    let now_ms = chrono::Utc::now().timestamp_millis();
    ok_json(json!({
        "ok": true,
        "incidents": crate::cron_resilience::list_cron_incidents(&st.db),
        "dueRetries": crate::cron_resilience::list_due_retries(&st.db, now_ms),
    }))
}

pub(super) async fn get_skill_audit_state_api(State(st): State<AppState>) -> Response {
    ok_json(json!({
        "ok": true,
        "lock": crate::skill_audit::load_skill_lock(&st.db),
        "revokedHashes": crate::skill_audit::list_revoked_hashes(&st.db),
        "usage": crate::skill_audit::list_skill_usage(&st.db),
    }))
}

pub(super) async fn get_prompt_size_api() -> Response {
    ok_json(crate::llm::prompt_size_report())
}

pub(super) async fn scan_skill_api(Json(body): Json<Value>) -> Response {
    let name = body.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let content = body
        .get("content")
        .or_else(|| body.get("instructions"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let scan = crate::skill_guard::scan_skill(name, content);
    ok_json(json!({
        "ok": true,
        "guard": scan,
    }))
}
