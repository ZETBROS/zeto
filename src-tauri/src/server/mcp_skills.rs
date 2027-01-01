use super::{err_json, ok_json, AppState};
use crate::skills;
use axum::extract::{Path as AxPath, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};

// ── Goals, Plans & Tasks ─────────────────────────────────────────────────────
pub(super) async fn list_goals(State(st): State<AppState>) -> Response {
    ok_json(json!({ "ok": true, "goals": st.db.list_goals().unwrap_or_default() }))
}
pub(super) async fn create_goal(State(st): State<AppState>, Json(mut body): Json<Value>) -> Response {
    if let Some(m) = body.as_object_mut() {
        m.entry("id").or_insert_with(|| json!(format!("goal-{}", uuid::Uuid::new_v4().simple())));
        m.entry("title").or_insert_with(|| json!("Untitled goal"));
        m.entry("description").or_insert_with(|| json!(""));
        m.entry("status").or_insert_with(|| json!("active"));
    }
    match st.db.upsert_goal(&body) {
        Ok(goal) => {
            let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "goals", "item": goal }));
            ok_json(json!({ "ok": true, "goal": goal, "goals": st.db.list_goals().unwrap_or_default() }))
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID", e),
    }
}
pub(super) async fn patch_goal(State(st): State<AppState>, AxPath(id): AxPath<String>, Json(patch): Json<Value>) -> Response {
    let Some(mut cur) = st.db.get_goal(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Goal not found.");
    };
    if let (Some(cm), Some(pm)) = (cur.as_object_mut(), patch.as_object()) {
        for (k, v) in pm {
            if k != "id" { cm.insert(k.clone(), v.clone()); }
        }
    }
    let saved = st.db.upsert_goal(&cur).unwrap_or(cur);
    let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "goals", "item": saved }));
    ok_json(json!({ "ok": true, "goal": saved, "goals": st.db.list_goals().unwrap_or_default() }))
}
pub(super) async fn delete_goal(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let _ = st.db.delete_goal(&id);
    let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "goals" }));
    ok_json(json!({ "ok": true, "goals": st.db.list_goals().unwrap_or_default() }))
}

pub(super) async fn list_plans(State(st): State<AppState>) -> Response {
    ok_json(json!({ "ok": true, "plans": st.db.list_plans().unwrap_or_default() }))
}
pub(super) async fn create_plan(State(st): State<AppState>, Json(mut body): Json<Value>) -> Response {
    if let Some(m) = body.as_object_mut() {
        m.entry("id").or_insert_with(|| json!(format!("plan-{}", uuid::Uuid::new_v4().simple())));
        m.entry("title").or_insert_with(|| json!("Untitled plan"));
        m.entry("summary").or_insert_with(|| json!(""));
        m.entry("status").or_insert_with(|| json!("draft"));
        m.entry("steps").or_insert_with(|| json!([]));
    }
    match st.db.upsert_plan(&body) {
        Ok(plan) => {
            let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "plans", "item": plan }));
            ok_json(json!({ "ok": true, "plan": plan, "plans": st.db.list_plans().unwrap_or_default() }))
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID", e),
    }
}
pub(super) async fn patch_plan(State(st): State<AppState>, AxPath(id): AxPath<String>, Json(patch): Json<Value>) -> Response {
    let Some(mut cur) = st.db.get_plan(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Plan not found.");
    };
    if let (Some(cm), Some(pm)) = (cur.as_object_mut(), patch.as_object()) {
        for (k, v) in pm {
            if k != "id" { cm.insert(k.clone(), v.clone()); }
        }
    }
    let saved = st.db.upsert_plan(&cur).unwrap_or(cur);
    let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "plans", "item": saved }));
    ok_json(json!({ "ok": true, "plan": saved, "plans": st.db.list_plans().unwrap_or_default() }))
}
pub(super) async fn delete_plan(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let _ = st.db.delete_plan(&id);
    let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "plans" }));
    ok_json(json!({ "ok": true, "plans": st.db.list_plans().unwrap_or_default() }))
}

pub(super) async fn list_tasks(State(st): State<AppState>) -> Response {
    ok_json(json!({ "ok": true, "tasks": st.db.list_tasks().unwrap_or_default() }))
}
pub(super) async fn create_task(State(st): State<AppState>, Json(mut body): Json<Value>) -> Response {
    if let Some(cid) = body.get("chatId").and_then(|v| v.as_str()).map(ToString::to_string) {
        let stale = st.db.prune_completed_tasks_if_all_done(&cid);
        if !stale.is_empty() {
            let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "tasks", "deletedIds": stale }));
        }
    }
    if let Some(m) = body.as_object_mut() {
        m.entry("id").or_insert_with(|| json!(format!("task-{}", uuid::Uuid::new_v4().simple())));
        m.entry("title").or_insert_with(|| json!("Untitled task"));
        m.entry("description").or_insert_with(|| json!(""));
        m.entry("status").or_insert_with(|| json!("todo"));
        m.entry("priority").or_insert_with(|| json!("medium"));
    }
    match st.db.upsert_task(&body) {
        Ok(task) => {
            let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "tasks", "item": task }));
            ok_json(json!({ "ok": true, "task": task, "tasks": st.db.list_tasks().unwrap_or_default() }))
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID", e),
    }
}
pub(super) async fn patch_task(State(st): State<AppState>, AxPath(id): AxPath<String>, Json(patch): Json<Value>) -> Response {
    let Some(mut cur) = st.db.get_task(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Task not found.");
    };
    if let (Some(cm), Some(pm)) = (cur.as_object_mut(), patch.as_object()) {
        for (k, v) in pm {
            if k != "id" { cm.insert(k.clone(), v.clone()); }
        }
    }
    let saved = st.db.upsert_task(&cur).unwrap_or(cur);
    let cleared = saved
        .get("chatId")
        .and_then(|v| v.as_str())
        .map(|cid| st.db.prune_completed_tasks_if_all_done(cid))
        .unwrap_or_default();
    if cleared.is_empty() {
        let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "tasks", "item": saved }));
    } else {
        let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "tasks", "deletedIds": cleared }));
    }
    ok_json(json!({ "ok": true, "task": saved, "tasks": st.db.list_tasks().unwrap_or_default() }))
}
pub(super) async fn delete_task(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let task_cid = st.db.get_task(&id).ok().flatten().and_then(|t| t.get("chatId").and_then(|v| v.as_str()).map(ToString::to_string));
    let _ = st.db.delete_task(&id);
    let mut drop_ids = vec![id];
    if let Some(cid) = task_cid.as_deref() {
        drop_ids.extend(st.db.prune_completed_tasks_if_all_done(cid));
    }
    let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "tasks", "deletedIds": drop_ids }));
    ok_json(json!({ "ok": true, "tasks": st.db.list_tasks().unwrap_or_default() }))
}

pub(super) async fn list_plugins(State(st): State<AppState>) -> Response {
    ok_json(skills::list_plugins_and_mcp(&st.db))
}

pub(super) async fn create_plugin(State(st): State<AppState>, Json(mut body): Json<Value>) -> Response {
    if let Some(m) = body.as_object_mut() {
        m.entry("id").or_insert_with(|| json!(format!("plg-{}", uuid::Uuid::new_v4().simple())));
        m.entry("enabled").or_insert_with(|| json!(true));
    }
    let _ = st.db.upsert_plugin(&body);
    ok_json(skills::list_plugins_and_mcp(&st.db))
}

pub(super) async fn patch_plugin(State(st): State<AppState>, AxPath(id): AxPath<String>, Json(patch): Json<Value>) -> Response {
    let Some(mut cur) = st.db.get_plugin(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Plugin not found.");
    };
    if let (Some(cm), Some(pm)) = (cur.as_object_mut(), patch.as_object()) {
        for (k, v) in pm {
            if k != "id" {
                cm.insert(k.clone(), v.clone());
            }
        }
    }
    let _ = st.db.upsert_plugin(&cur);
    ok_json(skills::list_plugins_and_mcp(&st.db))
}

pub(super) async fn delete_plugin(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let _ = st.db.delete_plugin(&id);
    ok_json(skills::list_plugins_and_mcp(&st.db))
}

pub(super) async fn list_skills_api(State(st): State<AppState>) -> Response {
    ok_json(json!({
        "ok": true,
        "skills": skills::list_all_skills_summary(&st.db),
    }))
}

pub(super) async fn create_skill_api(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let scan_name = body.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let scan_body = body
        .get("content")
        .or_else(|| body.get("instructions"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if !scan_body.trim().is_empty() {
        let pre_guard = crate::skill_guard::scan_skill(scan_name, scan_body);
        if pre_guard.get("safe").and_then(|v| v.as_bool()) == Some(false) {
            let count = pre_guard
                .get("findings")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            return err_json(
                StatusCode::BAD_REQUEST,
                "SKILL_BLOCKED",
                format!("Skill blocked by security guard ({count} finding(s))."),
            );
        }
    }
    let res = if let Some(fp) = body
        .get("filePath")
        .or_else(|| body.get("file_path"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        skills::save_skill_from_file(
            &st.db,
            fp,
            body.get("name").and_then(|v| v.as_str()),
            body.get("description").and_then(|v| v.as_str()),
            body.get("category").and_then(|v| v.as_str()),
        )
    } else {
        let name = body.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let desc = body.get("description").and_then(|v| v.as_str()).unwrap_or("");
        let content = body
            .get("content")
            .or_else(|| body.get("instructions"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        skills::save_custom_skill(&st.db, name, desc, content, None)
    };
    match res {
        Ok(skill) => {
            let s_name = skill.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let s_content = skill.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let guard = crate::skill_guard::scan_skill(s_name, s_content);
            ok_json(json!({
                "ok": true,
                "skill": skill,
                "guard": guard,
                "skills": skills::list_all_skills_summary(&st.db),
            }))
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, "SKILL_ERROR", e),
    }
}

pub(super) async fn delete_skill_api(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    match skills::delete_custom_skill(&st.db, &id) {
        Ok(false) if skills::is_builtin_core_skill(&id) => err_json(
            StatusCode::BAD_REQUEST,
            "BUILTIN_SKILL",
            "Built-in core skills cannot be deleted; save a custom skill with the same name to override it.",
        ),
        Ok(deleted) => ok_json(json!({
            "ok": true,
            "deleted": deleted,
            "skills": skills::list_all_skills_summary(&st.db),
        })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn create_mcp_server_api(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    match skills::create_mcp_server(&st.db, &body) {
        Ok(server) => ok_json(json!({
            "ok": true,
            "server": server,
            "servers": skills::list_mcp_servers_summary(&st.db),
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "MCP_ERROR", e),
    }
}

pub(super) async fn update_mcp_server_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(patch): Json<Value>,
) -> Response {
    let Some(mut cur) = st.db.get_plugin(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "MCP server not found.");
    };
    if !skills::is_mcp_server(&cur) {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "MCP server not found.");
    }
    let mut disabled_now = false;
    if let (Some(cm), Some(pm)) = (cur.as_object_mut(), patch.as_object()) {
        for (k, v) in pm {
            if k != "id" && k != "kind" {
                cm.insert(k.clone(), v.clone());
            }
        }
        if patch.get("enabled").and_then(|v| v.as_bool()) == Some(false) {
            cm.insert("status".into(), json!("disconnected"));
            disabled_now = true;
        }
    }
    if let Err(e) = st.db.upsert_plugin(&cur) {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e);
    }
    if disabled_now {
        let _ = crate::mcp_pool::reset_pool(Some(&id)).await;
        if let Some(name) = cur.get("name").and_then(|v| v.as_str()) {
            let _ = crate::mcp_pool::reset_pool(Some(name)).await;
        }
    }
    let active_keys = crate::mcp_pool::active_keys().await;
    let servers = skills::enrich_mcp_servers_with_pool(
        skills::list_mcp_servers_summary(&st.db),
        &active_keys,
    );
    let server = servers
        .iter()
        .find(|s| s.get("id").and_then(|v| v.as_str()) == Some(id.as_str()))
        .cloned()
        .unwrap_or(cur);
    ok_json(json!({
        "ok": true,
        "server": server,
        "servers": servers,
    }))
}

pub(super) async fn import_mcp_servers_api(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let parsed_map: Option<serde_json::Map<String, Value>> = if let Some(obj) =
        body.get("mcpServers").and_then(|v| v.as_object())
    {
        Some(obj.clone())
    } else if let Some(raw_json) = body.get("json").and_then(|v| v.as_str()) {
        match serde_json::from_str::<Value>(raw_json.trim()) {
            Ok(v) => v
                .get("mcpServers")
                .and_then(|m| m.as_object())
                .cloned()
                .or_else(|| v.as_object().cloned()),
            Err(e) => return err_json(StatusCode::BAD_REQUEST, "INVALID_JSON", format!("Invalid JSON: {e}")),
        }
    } else {
        None
    };

    let Some(map) = parsed_map else {
        return err_json(
            StatusCode::BAD_REQUEST,
            "MISSING_MCP_SERVERS",
            "Provide either `mcpServers` object or `json` string containing `mcpServers`.",
        );
    };

    let mut imported: Vec<Value> = Vec::new();
    let mut skipped: Vec<Value> = Vec::new();
    for (name, cfg) in map {
        let Some(cfg_obj) = cfg.as_object() else {
            skipped.push(json!({ "name": name, "reason": "Entry is not an object." }));
            continue;
        };
        let mut req = cfg_obj.clone();
        req.entry("name".to_string()).or_insert_with(|| json!(name));
        let has_url = req
            .get("url")
            .or_else(|| req.get("endpoint"))
            .and_then(|v| v.as_str())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        req.entry("transport".to_string())
            .or_insert_with(|| json!(if has_url { "http" } else { "stdio" }));
        match skills::create_mcp_server(&st.db, &Value::Object(req)) {
            Ok(srv) => imported.push(srv),
            Err(e) => skipped.push(json!({ "name": name, "reason": e })),
        }
    }

    let active_keys = crate::mcp_pool::active_keys().await;
    let servers = skills::enrich_mcp_servers_with_pool(
        skills::list_mcp_servers_summary(&st.db),
        &active_keys,
    );
    ok_json(json!({
        "ok": true,
        "importedCount": imported.len(),
        "imported": imported,
        "skipped": skipped,
        "servers": servers,
    }))
}

pub(super) async fn connect_mcp_server_api(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let Some(mut cur) = st.db.get_plugin(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "MCP server not found.");
    };
    if !skills::is_mcp_server(&cur) {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "MCP server not found.");
    }
    let started = std::time::Instant::now();
    match crate::mcp_pool::list_tools(&st.llm.http, &cur, 25).await {
        Ok(res) => {
            let tools = res.get("tools").cloned().unwrap_or_else(|| json!([]));
            if let Some(obj) = cur.as_object_mut() {
                obj.insert("status".into(), json!("connected"));
                obj.insert("tools".into(), tools.clone());
                obj.insert("lastError".into(), Value::Null);
                obj.insert("enabled".into(), json!(true));
            }
            let _ = st.db.upsert_plugin(&cur);
            ok_json(json!({
                "ok": true,
                "connected": true,
                "latencyMs": started.elapsed().as_millis() as u64,
                "tools": tools,
                "server": cur,
            }))
        }
        Err(e) => {
            if let Some(obj) = cur.as_object_mut() {
                obj.insert("status".into(), json!("error"));
                obj.insert("lastError".into(), json!(e));
            }
            let _ = st.db.upsert_plugin(&cur);
            ok_json(json!({
                "ok": false,
                "connected": false,
                "error": e,
                "server": cur,
            }))
        }
    }
}

pub(super) async fn disconnect_mcp_server_api(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let Some(mut cur) = st.db.get_plugin(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "MCP server not found.");
    };
    if !skills::is_mcp_server(&cur) {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "MCP server not found.");
    }
    let _ = crate::mcp_pool::reset_pool(Some(&id)).await;
    if let Some(name) = cur.get("name").and_then(|v| v.as_str()) {
        let _ = crate::mcp_pool::reset_pool(Some(name)).await;
    }
    if let Some(obj) = cur.as_object_mut() {
        obj.insert("status".into(), json!("disconnected"));
    }
    let _ = st.db.upsert_plugin(&cur);
    ok_json(json!({
        "ok": true,
        "server": cur,
    }))
}

pub(super) async fn call_mcp_server_tool_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let Some(cur) = st.db.get_plugin(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "MCP server not found.");
    };
    if !skills::is_mcp_server(&cur) {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "MCP server not found.");
    }
    if cur.get("enabled").and_then(|v| v.as_bool()) == Some(false) {
        return err_json(StatusCode::BAD_REQUEST, "MCP_DISABLED", "MCP server is disabled.");
    }
    let tool_name = body
        .get("toolName")
        .or_else(|| body.get("tool"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if tool_name.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "MISSING_TOOL", "toolName is required.");
    }
    let args = body
        .get("args")
        .or_else(|| body.get("arguments"))
        .filter(|v| v.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let started = std::time::Instant::now();
    match crate::mcp_pool::call_tool(&st.llm.http, &cur, tool_name, &args, 25).await {
        Ok(mut res) => {
            if let Some(obj) = res.as_object_mut() {
                obj.insert("durationMs".into(), json!(started.elapsed().as_millis() as u64));
            }
            ok_json(res)
        }
        Err(e) => ok_json(json!({
            "ok": false,
            "error": e,
            "durationMs": started.elapsed().as_millis() as u64,
        })),
    }
}

pub(super) async fn delete_mcp_server_api(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    match skills::delete_mcp_server(&st.db, &id) {
        Ok(deleted) => {
            let _ = crate::mcp_pool::reset_pool(Some(&id)).await;
            ok_json(json!({
                "ok": true,
                "deleted": deleted,
                "servers": skills::list_mcp_servers_summary(&st.db),
            }))
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn list_mcp_pool_api() -> Response {
    ok_json(crate::mcp_pool::pool_status().await)
}

pub(super) async fn reset_mcp_pool_api(body: Option<Json<Value>>) -> Response {
    let key = body
        .as_ref()
        .and_then(|Json(v)| v.get("serverId").or_else(|| v.get("key")))
        .and_then(|v| v.as_str());
    let removed = crate::mcp_pool::reset_pool(key).await;
    ok_json(json!({ "ok": true, "removed": removed }))
}