use super::{err_json, ok_json, AppState};
use crate::db::{now_date_label, now_local_stamp, now_time_label};
use crate::{credentials, hooks, workflows};
use axum::extract::{Path as AxPath, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use tokio_stream::wrappers::UnboundedReceiverStream;

// ── Automations, Plugins, Docs & Skills ──────────────────────────────────────
pub(super) async fn list_background_runs(State(st): State<AppState>) -> Response {
    ok_json(json!({ "ok": true, "runs": st.llm.list_background_runs() }))
}

pub(super) async fn stop_background_run_api(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    match st.llm.stop_background_run_by_id(&id) {
        Some(run) => ok_json(json!({ "ok": true, "run": run, "runs": st.llm.list_background_runs() })),
        None => err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Background run not found."),
    }
}

pub(super) async fn ack_pending_wake(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    st.llm.ack_pending_wake(&id);
    ok_json(json!({ "ok": true }))
}

pub(super) async fn list_automations(State(st): State<AppState>) -> Response {
    ok_json(json!({ "ok": true, "automations": st.db.list_automations().unwrap_or_default() }))
}

// ── Visual Workflow Automation API ───────────────────────────────────────────
pub(super) async fn list_workflows_api(State(st): State<AppState>) -> Response {
    ok_json(json!({
        "ok": true,
        "workflows": workflows::list_workflows(&st.db),
        "executions": workflows::list_executions(&st.db, None),
        "runningIds": workflows::running_workflow_ids(),
    }))
}

pub(super) async fn create_workflow_api(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    match workflows::upsert_workflow(&st.db, &body, None) {
        Ok(wf) => {
            let all = workflows::list_workflows(&st.db);
            let _ = st.events_tx.send(json!({ "type": "workflows_updated", "workflows": all }));
            ok_json(json!({
                "ok": true,
                "workflow": wf,
                "workflows": all,
            }))
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID_WORKFLOW", e),
    }
}

pub(super) async fn update_workflow_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    match workflows::upsert_workflow(&st.db, &body, Some(&id)) {
        Ok(wf) => {
            let all = workflows::list_workflows(&st.db);
            let _ = st.events_tx.send(json!({ "type": "workflows_updated", "workflows": all }));
            ok_json(json!({
                "ok": true,
                "workflow": wf,
                "workflows": all,
            }))
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID_WORKFLOW", e),
    }
}

pub(super) async fn delete_workflow_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
) -> Response {
    match workflows::delete_workflow(&st.db, &id) {
        Ok(_) => {
            let all = workflows::list_workflows(&st.db);
            let _ = st.events_tx.send(json!({ "type": "workflows_updated", "workflows": all }));
            ok_json(json!({
                "ok": true,
                "workflows": all,
            }))
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn run_workflow_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    body: Option<Json<Value>>,
) -> Response {
    let payload = body.map(|Json(v)| v).unwrap_or_else(|| json!({}));
    match workflows::execute_workflow(
        st.db.clone(),
        st.llm.clone(),
        st.events_tx.clone(),
        &id,
        "manual",
        payload,
        None,
    )
    .await
    {
        Ok(exec) => ok_json(json!({
            "ok": true,
            "execution": exec,
            "workflows": workflows::list_workflows(&st.db),
            "executions": workflows::list_executions(&st.db, Some(&id)),
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "WORKFLOW_ERROR", e),
    }
}

pub(super) async fn stop_workflow_api(
    AxPath(id): AxPath<String>,
) -> Response {
    let stopped = workflows::stop_workflow(&id);
    ok_json(json!({
        "ok": true,
        "stopped": stopped,
        "runningIds": workflows::running_workflow_ids(),
    }))
}

pub(super) async fn schedule_preview_api(Query(q): Query<HashMap<String, String>>) -> Response {
    let expr = q.get("expr").map(String::as_str).unwrap_or("").trim();
    let now = chrono::Local::now();
    let tz = now.format("%Z (UTC%:z)").to_string();
    let next_runs = workflows::next_schedule_runs(expr, &now, 3);
    ok_json(json!({
        "ok": true,
        "expr": expr,
        "timezone": tz,
        "nextRuns": next_runs,
    }))
}

pub(super) async fn list_workflow_executions_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
) -> Response {
    ok_json(json!({
        "ok": true,
        "executions": workflows::list_executions(&st.db, Some(&id)),
    }))
}

pub(super) async fn clear_workflow_executions_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
) -> Response {
    match workflows::clear_executions(&st.db, &id) {
        Ok(()) => ok_json(json!({ "ok": true, "executions": [] })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

// ── Encrypted Credential Vault API (Windows DPAPI) ───────────────────────────
pub(super) async fn list_credentials_api(State(st): State<AppState>) -> Response {
    ok_json(json!({
        "ok": true,
        "credentials": credentials::list_credentials_public(&st.db),
    }))
}

pub(super) async fn create_credential_api(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    match credentials::upsert_credential(&st.db, &body, None) {
        Ok(cred) => ok_json(json!({
            "ok": true,
            "credential": cred,
            "credentials": credentials::list_credentials_public(&st.db),
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "CREDENTIAL_ERROR", e),
    }
}

pub(super) async fn update_credential_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    match credentials::upsert_credential(&st.db, &body, Some(&id)) {
        Ok(cred) => ok_json(json!({
            "ok": true,
            "credential": cred,
            "credentials": credentials::list_credentials_public(&st.db),
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "CREDENTIAL_ERROR", e),
    }
}

pub(super) async fn delete_credential_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
) -> Response {
    match credentials::delete_credential(&st.db, &id) {
        Ok(_) => ok_json(json!({
            "ok": true,
            "credentials": credentials::list_credentials_public(&st.db),
        })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

fn headers_to_lower_map(headers: &axum::http::HeaderMap) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for (k, v) in headers {
        if let Ok(vs) = v.to_str() {
            map.insert(k.as_str().to_ascii_lowercase(), vs.to_string());
        }
    }
    map
}

fn webhook_auth_err(err: (u16, &'static str, String)) -> Response {
    let status = StatusCode::from_u16(err.0).unwrap_or(StatusCode::UNAUTHORIZED);
    err_json(status, err.1, err.2)
}

pub(super) async fn trigger_workflow_webhook_post(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    headers: axum::http::HeaderMap,
    raw_body: axum::body::Bytes,
) -> Response {
    let Some(wf) = workflows::get_workflow(&st.db, &id) else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Workflow webhook not found.");
    };
    let lower_headers = headers_to_lower_map(&headers);
    if let Err(e) = workflows::verify_webhook_request(&st.db, &wf, &lower_headers, &raw_body) {
        return webhook_auth_err(e);
    }
    let payload: Value = if raw_body.is_empty() {
        json!({})
    } else if let Ok(v) = serde_json::from_slice::<Value>(&raw_body) {
        v
    } else {
        json!({ "raw": String::from_utf8_lossy(&raw_body).to_string() })
    };
    let wf_name = wf.get("name").and_then(|v| v.as_str()).unwrap_or(&id).to_string();
    match workflows::execute_workflow(
        st.db.clone(),
        st.llm.clone(),
        st.events_tx.clone(),
        &id,
        "webhook",
        payload,
        None,
    )
    .await
    {
        Ok(exec) => ok_json(json!({
            "ok": true,
            "workflow": wf_name,
            "execution": exec,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "WEBHOOK_ERROR", e),
    }
}

pub(super) async fn trigger_workflow_webhook_get(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    headers: axum::http::HeaderMap,
    uri: axum::http::Uri,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let Some(wf) = workflows::get_workflow(&st.db, &id) else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Workflow webhook not found.");
    };
    let lower_headers = headers_to_lower_map(&headers);
    let raw_query = uri.query().unwrap_or("").as_bytes();
    if let Err(e) = workflows::verify_webhook_request(&st.db, &wf, &lower_headers, raw_query) {
        return webhook_auth_err(e);
    }
    let payload = json!(q);
    let wf_name = wf.get("name").and_then(|v| v.as_str()).unwrap_or(&id).to_string();
    match workflows::execute_workflow(
        st.db.clone(),
        st.llm.clone(),
        st.events_tx.clone(),
        &id,
        "webhook",
        payload,
        None,
    )
    .await
    {
        Ok(exec) => ok_json(json!({
            "ok": true,
            "workflow": wf_name,
            "execution": exec,
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "WEBHOOK_ERROR", e),
    }
}

pub(super) async fn create_automation(State(st): State<AppState>, Json(mut body): Json<Value>) -> Response {
    if let Some(m) = body.as_object_mut() {
        m.entry("id").or_insert_with(|| json!(format!("auto-{}", uuid::Uuid::new_v4().simple())));
        m.entry("name").or_insert_with(|| json!("Untitled schedule"));
        m.entry("schedule").or_insert_with(|| json!("Daily at 09:00"));
        m.entry("targetGroupie").or_insert_with(|| json!("My Workspace"));
        m.entry("enabled").or_insert_with(|| json!(true));
        m.entry("lastRun").or_insert_with(|| json!("Never"));
        let fallback_summary = m
            .get("prompt")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .chars()
            .take(160)
            .collect::<String>();
        m.entry("summary").or_insert_with(|| json!(fallback_summary));
        m.entry("createdAt").or_insert_with(|| json!(crate::db::now_iso()));
    }
    match st.db.upsert_automation(&body) {
        Ok(a) => ok_json(json!({ "ok": true, "automation": a, "automations": st.db.list_automations().unwrap_or_default() })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID", e),
    }
}

pub(super) async fn run_automation_now(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let Some(auto) = st.db.get_automation(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Automation not found.");
    };
    let updated = execute_automation_record(st.clone(), auto, None).await;
    ok_json(json!({ "ok": true, "automation": updated, "automations": st.db.list_automations().unwrap_or_default() }))
}

async fn execute_automation_record(st: AppState, mut auto: Value, fire_key: Option<String>) -> Value {
    let stamp = format!("{} · {}", now_date_label(), now_time_label());
    let is_timer = auto.get("kind").and_then(|v| v.as_str()) == Some("timer")
        || auto.get("oneShot").and_then(|v| v.as_bool()).unwrap_or(false);
    let fired_at_iso = crate::db::now_iso();
    if let Some(m) = auto.as_object_mut() {
        m.insert("lastRun".into(), json!(stamp));
        if let Some(fk) = fire_key {
            m.insert("lastFiredMinute".into(), json!(fk));
        }
        if is_timer {
            m.insert("enabled".into(), json!(false));
            m.insert("status".into(), json!("fired"));
            m.insert("firedAt".into(), json!(fired_at_iso));
            m.insert("acknowledged".into(), json!(false));
        }
    }
    let saved = st.db.upsert_automation(&auto).unwrap_or(auto);
    let explicit_alert = saved
        .get("alertMessage")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let prompt = saved
        .get("prompt")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let alert_text = explicit_alert.clone().or_else(|| if is_timer { prompt.clone() } else { None });
    let origin_chat_id = saved
        .get("chatId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    if let Some(ref alert_msg) = alert_text {
        let name = saved.get("name").and_then(|v| v.as_str()).unwrap_or("Timer").to_string();
        let sched = saved.get("schedule").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let aid = saved.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let all_autos = st.db.list_automations().unwrap_or_default();
        // Wake the model silently in the originating thread (do not insert a user-facing alert box).
        let _ = st.events_tx.send(json!({
            "type": "schedule_wake",
            "wake": {
                "id": aid,
                "name": name,
                "message": alert_msg,
                "schedule": sched,
                "firedAt": fired_at_iso,
                "chatId": origin_chat_id
            },
            "automations": all_autos,
            "chatId": origin_chat_id
        }));
    }
    // One-shot wake-up timers wake the originating chat directly instead of spawning a separate chat.
    if is_timer && alert_text.is_some() {
        return saved;
    }
    if let Some(prompt_text) = prompt {
        let name = saved.get("name").and_then(|v| v.as_str()).unwrap_or("Schedule").to_string();
        let target_groupie = saved.get("targetGroupie").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let routing = st.db.get_routing().unwrap_or_else(|_| json!({}));
        let model_id = routing
            .get("primaryModel")
            .or_else(|| routing.get("defaultModel"))
            .or_else(|| routing.get("defaultModelId"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .or_else(|| {
                st.db
                    .list_providers(false)
                    .ok()
                    .and_then(|ps| {
                        ps.into_iter().find_map(|p| {
                            if !p.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true) {
                                return None;
                            }
                            p.get("models")
                                .and_then(|v| v.as_array())
                                .and_then(|a| a.first())
                                .and_then(|v| v.as_str())
                                .map(ToString::to_string)
                        })
                    })
            })
            .unwrap_or_default();
        if !model_id.is_empty() {
            tokio::spawn(async move {
                let grp = st
                    .db
                    .list_groupies()
                    .unwrap_or_default()
                    .into_iter()
                    .find(|g| {
                        g.get("name")
                            .and_then(|v| v.as_str())
                            .map(|n| n.eq_ignore_ascii_case(&target_groupie))
                            .unwrap_or(false)
                    });
                let gid = grp.as_ref().and_then(|g| g.get("id").and_then(|v| v.as_str())).map(ToString::to_string);
                let ws = grp
                    .as_ref()
                    .and_then(|g| g.get("workspacePath").and_then(|v| v.as_str()))
                    .map(ToString::to_string)
                    .unwrap_or_else(crate::db::default_home_dir);
                let chat_id = format!("chat-{}", uuid::Uuid::new_v4().simple());
                let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<(String, Value)>();
                let res = st
                    .llm
                    .run_turn_stream(
                        &chat_id,
                        gid.as_deref(),
                        &model_id,
                        None,
                        &format!("[Scheduled Automation: {name}]"),
                        &[],
                        &prompt_text,
                        &[],
                        Some(&ws),
                        "standard",
                        "task",
                        false,
                        tx,
                    )
                    .await;
                let (reply, steps) = match res {
                    Ok((r, _, _, s, _, _)) => (r, s),
                    Err(e) => (format!("Scheduled run failed: {e}"), Vec::new()),
                };
                let _ = st.db.upsert_chat(&json!({
                    "id": chat_id,
                    "title": format!("[Schedule] {name}"),
                    "groupieId": gid,
                    "workspacePath": ws,
                    "workspaceName": std::path::Path::new(&ws).file_name().and_then(|n| n.to_str()).unwrap_or("Workspace"),
                    "executionEnv": "local",
                    "gitBranch": "main",
                    "permissionLevel": "standard",
                    "modelId": model_id,
                    "mode": "task",
                    "status": "idle",
                    "archived": false,
                    "messages": [
                        { "id": format!("msg-u-{}", uuid::Uuid::new_v4().simple()), "role": "user", "text": prompt_text, "timestamp": now_time_label(), "sentAt": now_local_stamp() },
                        { "id": format!("msg-a-{}", uuid::Uuid::new_v4().simple()), "role": "assistant", "text": reply, "steps": if steps.is_empty() { Value::Null } else { json!(steps) }, "modelId": model_id, "timestamp": now_time_label(), "sentAt": now_local_stamp() }
                    ]
                }));
            });
        }
    }
    saved
}

pub(super) fn spawn_app_event_listener(st: AppState) {
    let mut rx = st.events_tx.subscribe();
    tokio::spawn(async move {
        while let Ok(ev) = rx.recv().await {
            let ev_type = ev.get("type").and_then(|v| v.as_str()).unwrap_or("");
            match ev_type {
                "hook_event" => {
                    if ev.get("event").and_then(|v| v.as_str()) == Some("OnStop") {
                        workflows::dispatch_app_event(
                            st.db.clone(),
                            st.llm.clone(),
                            st.events_tx.clone(),
                            "hook_on_stop",
                            ev.clone(),
                        );
                    }
                }
                "workflow_execution_updated" => {
                    let status = ev.pointer("/execution/status").and_then(|v| v.as_str()).unwrap_or("");
                    let depth = ev.pointer("/execution/triggerDepth").and_then(|v| v.as_u64()).unwrap_or(0);
                    let src_wf_id = ev.get("workflowId").and_then(|v| v.as_str()).unwrap_or("");
                    if let Some(exec) = ev.get("execution") {
                        if matches!(
                            status,
                            "success" | "error" | "cancelled" | "completed" | "failed" | "stopped"
                        ) && depth < 3
                        {
                            workflows::dispatch_app_event(
                                st.db.clone(),
                                st.llm.clone(),
                                st.events_tx.clone(),
                                "workflow_finished",
                                json!({
                                    "workflowId": src_wf_id,
                                    "triggerDepth": depth + 1,
                                    "execution": exec,
                                    "output": format!(
                                        "Workflow {} finished ({})",
                                        exec.get("workflowName").and_then(|v| v.as_str()).unwrap_or("workflow"),
                                        status
                                    ),
                                }),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    });
}

pub(super) fn spawn_schedule_ticker(st: AppState) {
    tokio::spawn(async move {
        // One-shot missed-run catch-up for active workflows with `catchUp: true`.
        let boot_now = chrono::Local::now();
        let boot_key = boot_now.format("%Y-%m-%d %H:%M").to_string();
        for wf in workflows::list_workflows(&st.db) {
            if !wf.get("active").and_then(|v| v.as_bool()).unwrap_or(false) {
                continue;
            }
            let sched_node = wf.get("nodes").and_then(|v| v.as_array()).and_then(|nodes| {
                nodes
                    .iter()
                    .find(|n| n.get("type").and_then(|t| t.as_str()) == Some("trigger_schedule"))
            });
            let Some(sn) = sched_node else { continue };
            let catch_up = sn
                .pointer("/config/catchUp")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if !catch_up {
                continue;
            }
            let sched_expr = sn
                .pointer("/config/schedule")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let last_min = wf.get("lastFiredMinute").and_then(|v| v.as_str());
            if !sched_expr.is_empty()
                && workflows::should_catch_up_schedule(sched_expr, last_min, &boot_now)
            {
                let wid = wf.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if !wid.is_empty() {
                    workflows::mark_workflow_run_meta(&st.db, &wid, "running", Some(&boot_key));
                    let st_bg = st.clone();
                    let fk = boot_key.clone();
                    tokio::spawn(async move {
                        let _ = workflows::execute_workflow(
                            st_bg.db,
                            st_bg.llm,
                            st_bg.events_tx,
                            &wid,
                            "schedule_catchup",
                            json!({ "scheduledAt": fk, "catchUp": true }),
                            Some(fk),
                        )
                        .await;
                    });
                }
            }
        }

        let mut interval = tokio::time::interval(std::time::Duration::from_secs(1));
        interval.tick().await;
        let mut last_cron_minute = String::new();
        loop {
            interval.tick().await;
            if crate::tool_cache::is_emergency_paused() {
                continue;
            }
            let now = chrono::Local::now();
            let now_ms = chrono::Utc::now().timestamp_millis();
            let fire_key = now.format("%Y-%m-%d %H:%M").to_string();
            let check_cron = fire_key != last_cron_minute;
            for auto in st.db.list_automations().unwrap_or_default() {
                if !auto.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false) {
                    continue;
                }
                if let Some(fire_at_ms) = auto.get("fireAtMs").and_then(|v| v.as_i64()) {
                    if now_ms >= fire_at_ms {
                        let _ = execute_automation_record(st.clone(), auto, None).await;
                    }
                    continue;
                }
                if !check_cron {
                    continue;
                }
                if auto.get("lastFiredMinute").and_then(|v| v.as_str()) == Some(fire_key.as_str()) {
                    continue;
                }
                let expr = auto.get("schedule").and_then(|v| v.as_str()).unwrap_or("");
                if workflows::schedule_matches_now(expr, &now) {
                    let _ = execute_automation_record(st.clone(), auto, Some(fire_key.clone())).await;
                }
            }
            if check_cron {
                for wf in workflows::list_workflows(&st.db) {
                    if !wf.get("active").and_then(|v| v.as_bool()).unwrap_or(false) {
                        continue;
                    }
                    if wf.get("lastFiredMinute").and_then(|v| v.as_str()) == Some(fire_key.as_str()) {
                        continue;
                    }
                    let sched_expr = wf
                        .get("nodes")
                        .and_then(|v| v.as_array())
                        .and_then(|nodes| {
                            nodes.iter().find(|n| {
                                n.get("type").and_then(|t| t.as_str()) == Some("trigger_schedule")
                            })
                        })
                        .and_then(|n| n.pointer("/config/schedule").and_then(|v| v.as_str()))
                        .unwrap_or("")
                        .trim();
                    if !sched_expr.is_empty() && workflows::schedule_matches_now(sched_expr, &now) {
                        let wid = wf.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        if !wid.is_empty() {
                            workflows::mark_workflow_run_meta(&st.db, &wid, "running", Some(&fire_key));
                            let st_bg = st.clone();
                            let fk = fire_key.clone();
                            tokio::spawn(async move {
                                let _ = workflows::execute_workflow(
                                    st_bg.db,
                                    st_bg.llm,
                                    st_bg.events_tx,
                                    &wid,
                                    "schedule",
                                    json!({ "scheduledAt": fk }),
                                    Some(fk),
                                )
                                .await;
                            });
                        }
                    }
                }
                last_cron_minute = fire_key;
            }
        }
    });
}

pub(super) async fn stream_global_events(
    State(st): State<AppState>,
) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let mut rx = st.events_tx.subscribe();
    let (tx, out_rx) = tokio::sync::mpsc::unbounded_channel::<Result<Event, Infallible>>();
    tokio::spawn(async move {
        let _ = tx.send(Ok(Event::default().event("ready").data("{\"ok\":true}")));
        loop {
            match rx.recv().await {
                Ok(payload) => {
                    let ev_type = payload
                        .get("type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("event")
                        .to_string();
                    if tx.send(Ok(Event::default().event(ev_type).data(payload.to_string()))).is_err() {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });
    Sse::new(UnboundedReceiverStream::new(out_rx)).keep_alive(KeepAlive::default())
}

// ── Lifecycle Hooks (PreToolUse, PostToolUse, OnStop) ────────────────────────
pub(super) async fn list_hooks(
    State(st): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let saved = hooks::list_saved_hooks(&st.db);
    let ws = q.get("workspace").map(String::as_str);
    let workspace_hooks = hooks::load_workspace_hooks(ws);
    ok_json(json!({ "ok": true, "hooks": saved, "workspaceHooks": workspace_hooks }))
}

pub(super) async fn replace_hooks(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let raw_list = body
        .as_array()
        .or_else(|| body.get("hooks").and_then(|v| v.as_array()));
    let Some(arr) = raw_list else {
        return err_json(StatusCode::BAD_REQUEST, "INVALID", "Expected an array of hooks or { \"hooks\": [...] }.");
    };
    let mut parsed = Vec::new();
    for item in arr {
        match hooks::normalize_hook(item) {
            Ok(h) => parsed.push(h),
            Err(e) => return err_json(StatusCode::BAD_REQUEST, "INVALID_HOOK", e),
        }
    }
    match hooks::save_hooks(&st.db, &parsed) {
        Ok(()) => ok_json(json!({ "ok": true, "hooks": parsed })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn create_hook(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let hook = match hooks::normalize_hook(&body) {
        Ok(h) => h,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, "INVALID_HOOK", e),
    };
    let mut list = hooks::list_saved_hooks(&st.db);
    list.push(hook.clone());
    match hooks::save_hooks(&st.db, &list) {
        Ok(()) => (StatusCode::CREATED, Json(json!({ "ok": true, "hook": hook, "hooks": list }))).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn patch_hook(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(patch): Json<Value>,
) -> Response {
    let mut list = hooks::list_saved_hooks(&st.db);
    let Some(idx) = list.iter().position(|h| h.id == id) else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Hook not found.");
    };
    let mut merged = serde_json::to_value(&list[idx]).unwrap_or_else(|_| json!({}));
    if let (Some(cm), Some(pm)) = (merged.as_object_mut(), patch.as_object()) {
        for (k, v) in pm {
            if k != "id" {
                cm.insert(k.clone(), v.clone());
            }
        }
    }
    match hooks::normalize_hook(&merged) {
        Ok(updated) => {
            list[idx] = updated.clone();
            match hooks::save_hooks(&st.db, &list) {
                Ok(()) => ok_json(json!({ "ok": true, "hook": updated, "hooks": list })),
                Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
            }
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID_HOOK", e),
    }
}

pub(super) async fn delete_hook(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let mut list = hooks::list_saved_hooks(&st.db);
    let orig = list.len();
    list.retain(|h| h.id != id);
    let deleted = list.len() < orig;
    if deleted {
        let _ = hooks::save_hooks(&st.db, &list);
    }
    ok_json(json!({ "ok": true, "deleted": deleted, "hooks": list }))
}

pub(super) async fn patch_automation(State(st): State<AppState>, AxPath(id): AxPath<String>, Json(patch): Json<Value>) -> Response {
    let Some(mut cur) = st.db.get_automation(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Automation not found.");
    };
    if let (Some(cm), Some(pm)) = (cur.as_object_mut(), patch.as_object()) {
        for (k, v) in pm {
            if k != "id" {
                cm.insert(k.clone(), v.clone());
            }
        }
    }
    let _ = st.db.upsert_automation(&cur);
    ok_json(json!({ "ok": true, "automation": cur, "automations": st.db.list_automations().unwrap_or_default() }))
}

pub(super) async fn delete_automation(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let _ = st.db.delete_automation(&id);
    ok_json(json!({ "ok": true, "automations": st.db.list_automations().unwrap_or_default() }))
}