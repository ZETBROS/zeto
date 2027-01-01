use super::tools_policy::is_chat_in_plan_mode;
use super::*;

fn resolve_wf_caller(
    db: &ZetoDb,
    chat_id: &str,
    groupie_id: Option<&str>,
) -> (crate::permissions::PermissionLevel, Option<String>) {
    let rec = if chat_id == "head-assistant" {
        db.get_assistant().ok()
    } else {
        db.get_chat(chat_id).ok().flatten()
    };
    let perm = rec
        .as_ref()
        .and_then(|r| r.get("permissionLevel").and_then(|v| v.as_str()))
        .map(crate::permissions::PermissionLevel::parse)
        .unwrap_or(crate::permissions::PermissionLevel::Standard);
    let ws = rec
        .as_ref()
        .and_then(|r| r.get("workspacePath").and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            groupie_id
                .and_then(|gid| db.get_groupie(gid).ok().flatten())
                .and_then(|g| g.get("workspacePath").and_then(|v| v.as_str()).map(ToString::to_string))
        })
        .or_else(|| {
            db.list_groupies()
                .ok()
                .and_then(|gs| gs.into_iter().next())
                .and_then(|g| g.get("workspacePath").and_then(|v| v.as_str()).map(ToString::to_string))
        });
    (perm, ws)
}

fn sanitize_wf_nodes(wf: &mut Value, ceil_perm: crate::permissions::PermissionLevel, ceil_ws: Option<&str>) {
    let Some(nodes) = wf.get_mut("nodes").and_then(|v| v.as_array_mut()) else { return };
    for node in nodes {
        let Some(cfg) = node.get_mut("config").and_then(|v| v.as_object_mut()) else { continue };
        let cur_perm = cfg
            .get("permissionLevel")
            .and_then(|v| v.as_str())
            .map(crate::permissions::PermissionLevel::parse)
            .unwrap_or(crate::permissions::PermissionLevel::Standard);
        let eff_perm = cur_perm.clamp_to(ceil_perm);
        if cfg.contains_key("permissionLevel") || eff_perm != cur_perm {
            cfg.insert("permissionLevel".into(), json!(eff_perm.as_str()));
        }
        if eff_perm != crate::permissions::PermissionLevel::Full {
            if let Some(ws) = ceil_ws {
                cfg.insert("workspacePath".into(), json!(ws));
            }
        }
    }
}

impl LlmService {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn execute_planning_and_workflow_tool(
        &self,
        name: &str,
        args: &Value,
        chat_id: &str,
        groupie_id: Option<&str>,
        step_id: &str,
        started: Instant,
    ) -> (Value, Value) {
        match name {
            "set_chat_mode" => {
                let raw_mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("task").trim().to_ascii_lowercase();
                if is_chat_in_plan_mode(&self.db, chat_id) && raw_mode != "plan" {
                    return (
                        json!({
                            "ok": false,
                            "blocked": true,
                            "planMode": true,
                            "error": "Cannot exit Plan mode with set_chat_mode. Save a draft plan via create_plan and let the user click Approve or request changes in the plan card."
                        }),
                        json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": "Mode locked (Plan mode)",
                            "detail": "User must approve plan to exit",
                            "duration": "0ms"
                        }),
                    );
                }
                if chat_id == "head-assistant" && raw_mode == "compact" {
                    return (
                        json!({ "ok": false, "error": "Main Assistant uses a fixed 200k sliding window without compaction. Use 'task', 'plan', or 'goal'." }),
                        json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": "Mode unchanged",
                            "detail": "Main Assistant uses fixed 200k window",
                            "duration": "0ms"
                        }),
                    );
                }
                let next_mode = match raw_mode.as_str() {
                    "goal" | "plan" | "task" | "compact" => raw_mode,
                    _ => "task".to_string(),
                };
                if chat_id == "head-assistant" {
                    if let Ok(mut asst) = self.db.get_assistant() {
                        if let Some(m) = asst.as_object_mut() {
                            m.insert("mode".into(), json!(next_mode));
                        }
                        let _ = self.db.save_assistant(&asst);
                    }
                } else if let Ok(Some(mut chat)) = self.db.get_chat(chat_id) {
                    if let Some(m) = chat.as_object_mut() {
                        m.insert("mode".into(), json!(next_mode));
                    }
                    let _ = self.db.upsert_chat(&chat);
                }
                let reason = args.get("reason").and_then(|v| v.as_str()).unwrap_or("");
                let result = json!({ "ok": true, "mode": next_mode, "chatId": chat_id });
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Switched mode to {}", next_mode),
                    "detail": reason,
                    "chatMode": next_mode,
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "list_work_items" => {
                let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("all");
                let is_ma = chat_id == "head-assistant";
                let scope_all = is_ma && args.get("scope").and_then(|v| v.as_str()).unwrap_or("all") == "all";
                let filter_for_chat = |items: Vec<Value>| -> Vec<Value> {
                    if scope_all {
                        items
                    } else {
                        items
                            .into_iter()
                            .filter(|item| item.get("chatId").and_then(|v| v.as_str()) == Some(chat_id))
                            .collect()
                    }
                };
                let mut out = serde_json::Map::new();
                out.insert("ok".into(), json!(true));
                out.insert("scope".into(), json!(if scope_all { "all" } else { "chat" }));
                if kind == "all" || kind == "goals" {
                    out.insert("goals".into(), json!(filter_for_chat(self.db.list_goals().unwrap_or_default())));
                }
                if kind == "all" || kind == "plans" {
                    out.insert("plans".into(), json!(filter_for_chat(self.db.list_plans().unwrap_or_default())));
                }
                if kind == "all" || kind == "tasks" {
                    out.insert("tasks".into(), json!(filter_for_chat(self.db.list_tasks().unwrap_or_default())));
                }
                if kind == "all" || kind == "schedules" {
                    out.insert("schedules".into(), json!(filter_for_chat(self.db.list_automations().unwrap_or_default())));
                }
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Listed work items ({kind})"),
                    "detail": if scope_all { "All chats" } else { "Current chat" },
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (Value::Object(out), step)
            }
            "create_goal" => {
                let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled goal").trim().to_string();
                let item = json!({
                    "id": format!("goal-{}", uuid::Uuid::new_v4().simple()),
                    "title": if title.is_empty() { "Untitled goal".to_string() } else { title.clone() },
                    "description": args.get("description").and_then(|v| v.as_str()).unwrap_or(""),
                    "status": args.get("status").and_then(|v| v.as_str()).unwrap_or("active"),
                    "targetDate": args.get("target_date").and_then(|v| v.as_str()).unwrap_or(""),
                    "chatId": chat_id,
                    "groupieId": groupie_id,
                });
                let result = match self.db.upsert_goal(&item) {
                    Ok(saved) => {
                        let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "goals", "item": saved }));
                        json!({ "ok": true, "goal": saved })
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Created goal: {}", title),
                    "detail": "Saved to Goals",
                    "sync": "goals",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "update_goal" => {
                let gid = args.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let result = match self.db.get_goal(gid) {
                    Ok(Some(mut cur)) => {
                        if let Some(m) = cur.as_object_mut() {
                            if let Some(v) = args.get("title").and_then(|v| v.as_str()) { m.insert("title".into(), json!(v)); }
                            if let Some(v) = args.get("description").and_then(|v| v.as_str()) { m.insert("description".into(), json!(v)); }
                            if let Some(v) = args.get("status").and_then(|v| v.as_str()) { m.insert("status".into(), json!(v)); }
                            if let Some(v) = args.get("target_date").and_then(|v| v.as_str()) { m.insert("targetDate".into(), json!(v)); }
                            if let Some(v) = args.get("verification_note").and_then(|v| v.as_str()) { m.insert("verificationNote".into(), json!(v)); }
                        }
                        match self.db.upsert_goal(&cur) {
                            Ok(saved) => {
                                let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "goals", "item": saved }));
                                json!({ "ok": true, "goal": saved })
                            }
                            Err(e) => json!({ "ok": false, "error": e }),
                        }
                    }
                    _ => json!({ "ok": false, "error": format!("Goal '{gid}' not found.") }),
                };
                let goal_lbl = result.pointer("/goal/title").and_then(|v| v.as_str()).unwrap_or("goal");
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Updated goal: {goal_lbl}"),
                    "detail": result.pointer("/goal/status").and_then(|v| v.as_str()).unwrap_or(""),
                    "sync": "goals",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "delete_goal" => {
                let gid = args.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
                let deleted = if gid.is_empty() { false } else { self.db.delete_goal(gid).unwrap_or(false) };
                if deleted {
                    let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "goals" }));
                }
                let result = if deleted {
                    json!({ "ok": true, "deleted": true, "id": gid })
                } else {
                    json!({ "ok": false, "deleted": false, "error": format!("Goal '{gid}' not found.") })
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": if deleted { format!("Deleted goal {gid}") } else { format!("Goal not found: {gid}") },
                    "detail": "",
                    "sync": "goals",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "create_plan" => {
                let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled plan").trim().to_string();
                let steps_norm: Vec<Value> = args
                    .get("steps")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .enumerate()
                            .filter_map(|(idx, s)| {
                                if let Some(text) = s.as_str() {
                                    let t = text.trim();
                                    if t.is_empty() { None } else { Some(json!({ "id": format!("ps-{}", idx + 1), "title": t, "status": "pending" })) }
                                } else {
                                    let t = s.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
                                    if t.is_empty() { return None; }
                                    let st = s.get("status").and_then(|v| v.as_str()).unwrap_or("pending");
                                    Some(json!({ "id": format!("ps-{}", idx + 1), "title": t, "status": st }))
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let step_count = steps_norm.len();
                let in_plan_mode = is_chat_in_plan_mode(&self.db, chat_id);
                let plan_status = if in_plan_mode {
                    "draft"
                } else {
                    args.get("status").and_then(|v| v.as_str()).unwrap_or("draft")
                };
                let item = json!({
                    "id": format!("plan-{}", uuid::Uuid::new_v4().simple()),
                    "title": if title.is_empty() { "Untitled plan".to_string() } else { title.clone() },
                    "summary": args.get("summary").and_then(|v| v.as_str()).unwrap_or(""),
                    "goalId": args.get("goal_id").and_then(|v| v.as_str()).unwrap_or(""),
                    "status": plan_status,
                    "steps": steps_norm,
                    "chatId": chat_id,
                    "groupieId": groupie_id,
                });
                let result = match self.db.upsert_plan(&item) {
                    Ok(saved) => {
                        let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "plans", "item": saved }));
                        json!({ "ok": true, "plan": saved })
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Created plan: {}", title),
                    "detail": format!("{step_count} steps saved to Plans"),
                    "sync": "plans",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "update_plan" => {
                let pid = args.get("id").and_then(|v| v.as_str()).unwrap_or("");
                if is_chat_in_plan_mode(&self.db, chat_id) {
                    if let Some(req_st) = args.get("status").and_then(|v| v.as_str()) {
                        if !req_st.trim().eq_ignore_ascii_case("draft") {
                            return (
                                json!({
                                    "ok": false,
                                    "blocked": true,
                                    "planMode": true,
                                    "error": "Cannot approve or start a plan while in Plan mode. Keep status as 'draft' and wait for the user to approve."
                                }),
                                json!({
                                    "id": step_id,
                                    "kind": "tool",
                                    "label": "Waiting for plan approval",
                                    "detail": "Status locked to draft in Plan mode",
                                    "duration": "0ms"
                                }),
                            );
                        }
                    }
                }
                let result = match self.db.get_plan(pid) {
                    Ok(Some(mut cur)) => {
                        if let Some(m) = cur.as_object_mut() {
                            if let Some(v) = args.get("title").and_then(|v| v.as_str()) { m.insert("title".into(), json!(v)); }
                            if let Some(v) = args.get("summary").and_then(|v| v.as_str()) { m.insert("summary".into(), json!(v)); }
                            if let Some(v) = args.get("status").and_then(|v| v.as_str()) { m.insert("status".into(), json!(v)); }
                            if let Some(arr) = args.get("steps").and_then(|v| v.as_array()) {
                                let steps_norm: Vec<Value> = arr
                                    .iter()
                                    .enumerate()
                                    .filter_map(|(idx, s)| {
                                        if let Some(text) = s.as_str() {
                                            let t = text.trim();
                                            if t.is_empty() { None } else { Some(json!({ "id": format!("ps-{}", idx + 1), "title": t, "status": "pending" })) }
                                        } else {
                                            let t = s.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
                                            if t.is_empty() { return None; }
                                            let st = s.get("status").and_then(|v| v.as_str()).unwrap_or("pending");
                                            Some(json!({ "id": format!("ps-{}", idx + 1), "title": t, "status": st }))
                                        }
                                    })
                                    .collect();
                                m.insert("steps".into(), json!(steps_norm));
                            }
                        }
                        match self.db.upsert_plan(&cur) {
                            Ok(saved) => {
                                let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "plans", "item": saved }));
                                json!({ "ok": true, "plan": saved })
                            }
                            Err(e) => json!({ "ok": false, "error": e }),
                        }
                    }
                    _ => json!({ "ok": false, "error": format!("Plan '{pid}' not found.") }),
                };
                let plan_lbl = result.pointer("/plan/title").and_then(|v| v.as_str()).unwrap_or("plan");
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Updated plan: {plan_lbl}"),
                    "detail": result.pointer("/plan/status").and_then(|v| v.as_str()).unwrap_or(""),
                    "sync": "plans",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "delete_plan" => {
                let pid = args.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
                let deleted = if pid.is_empty() { false } else { self.db.delete_plan(pid).unwrap_or(false) };
                if deleted {
                    let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "plans" }));
                }
                let result = if deleted {
                    json!({ "ok": true, "deleted": true, "id": pid })
                } else {
                    json!({ "ok": false, "deleted": false, "error": format!("Plan '{pid}' not found.") })
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": if deleted { format!("Deleted plan {pid}") } else { format!("Plan not found: {pid}") },
                    "detail": "",
                    "sync": "plans",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "create_task" => {
                let stale = self.db.prune_completed_tasks_if_all_done(chat_id);
                if !stale.is_empty() {
                    let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "tasks", "deletedIds": stale }));
                }
                let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled task").trim().to_string();
                let item = json!({
                    "id": format!("task-{}", uuid::Uuid::new_v4().simple()),
                    "title": if title.is_empty() { "Untitled task".to_string() } else { title.clone() },
                    "description": args.get("description").and_then(|v| v.as_str()).unwrap_or(""),
                    "priority": args.get("priority").and_then(|v| v.as_str()).unwrap_or("medium"),
                    "status": args.get("status").and_then(|v| v.as_str()).unwrap_or("todo"),
                    "goalId": args.get("goal_id").and_then(|v| v.as_str()).unwrap_or(""),
                    "planId": args.get("plan_id").and_then(|v| v.as_str()).unwrap_or(""),
                    "dueDate": args.get("due_date").and_then(|v| v.as_str()).unwrap_or(""),
                    "chatId": chat_id,
                    "groupieId": groupie_id,
                });
                let result = match self.db.upsert_task(&item) {
                    Ok(saved) => {
                        let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "tasks", "item": saved }));
                        json!({ "ok": true, "task": saved })
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Created task: {}", title),
                    "detail": "Saved to Tasks",
                    "sync": "tasks",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "update_task" => {
                let tid = args.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let result = match self.db.get_task(tid) {
                    Ok(Some(mut cur)) => {
                        if let Some(m) = cur.as_object_mut() {
                            if let Some(v) = args.get("title").and_then(|v| v.as_str()) { m.insert("title".into(), json!(v)); }
                            if let Some(v) = args.get("description").and_then(|v| v.as_str()) { m.insert("description".into(), json!(v)); }
                            if let Some(v) = args.get("priority").and_then(|v| v.as_str()) { m.insert("priority".into(), json!(v)); }
                            if let Some(v) = args.get("status").and_then(|v| v.as_str()) { m.insert("status".into(), json!(v)); }
                            if let Some(v) = args.get("due_date").and_then(|v| v.as_str()) { m.insert("dueDate".into(), json!(v)); }
                        }
                        match self.db.upsert_task(&cur) {
                            Ok(saved) => {
                                let cid = saved.get("chatId").and_then(|v| v.as_str()).unwrap_or(chat_id);
                                let cleared = self.db.prune_completed_tasks_if_all_done(cid);
                                if cleared.is_empty() {
                                    let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "tasks", "item": saved }));
                                    json!({ "ok": true, "task": saved })
                                } else {
                                    let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "tasks", "deletedIds": cleared }));
                                    json!({ "ok": true, "task": saved, "clearedCompleted": cleared.len() })
                                }
                            }
                            Err(e) => json!({ "ok": false, "error": e }),
                        }
                    }
                    _ => json!({ "ok": false, "error": format!("Task '{tid}' not found.") }),
                };
                let task_lbl = result.pointer("/task/title").and_then(|v| v.as_str()).unwrap_or("task");
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Updated task: {task_lbl}"),
                    "detail": result.pointer("/task/status").and_then(|v| v.as_str()).unwrap_or(""),
                    "sync": "tasks",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "delete_task" => {
                let tid = args.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
                let task_cid = if tid.is_empty() {
                    None
                } else {
                    self.db.get_task(tid).ok().flatten().and_then(|t| t.get("chatId").and_then(|v| v.as_str()).map(ToString::to_string))
                };
                let deleted = if tid.is_empty() { false } else { self.db.delete_task(tid).unwrap_or(false) };
                if deleted {
                    let mut drop_ids = vec![tid.to_string()];
                    if let Some(cid) = task_cid.as_deref() {
                        drop_ids.extend(self.db.prune_completed_tasks_if_all_done(cid));
                    }
                    let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "tasks", "deletedIds": drop_ids }));
                }
                let result = if deleted {
                    json!({ "ok": true, "deleted": true, "id": tid })
                } else {
                    json!({ "ok": false, "deleted": false, "error": format!("Task '{tid}' not found.") })
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": if deleted { format!("Deleted task {tid}") } else { format!("Task not found: {tid}") },
                    "detail": "",
                    "sync": "tasks",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "schedule_timer" => {
                let alert_msg = args
                    .get("prompt")
                    .or_else(|| args.get("alert_message"))
                    .or_else(|| args.get("message"))
                    .or_else(|| args.get("alert"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if alert_msg.is_empty() {
                    let result = json!({ "ok": false, "error": "Provide `prompt` describing what to do when the timer wakes you up." });
                    let step = json!({
                        "id": step_id,
                        "kind": "tool",
                        "label": "Set timer failed",
                        "detail": "Missing prompt",
                        "duration": "0ms"
                    });
                    return (result, step);
                }
                let now_utc = chrono::Utc::now();
                let delay_opt = args
                    .get("delay_seconds")
                    .or_else(|| args.get("seconds"))
                    .and_then(|v| v.as_i64())
                    .or_else(|| {
                        args.get("delay_minutes")
                            .or_else(|| args.get("minutes"))
                            .and_then(|v| v.as_i64())
                            .map(|m| m.saturating_mul(60))
                    });
                let run_at_raw = args.get("run_at").and_then(|v| v.as_str()).unwrap_or("").trim();
                let fire_at_ms = if let Some(secs) = delay_opt {
                    let clamped = secs.clamp(1, 31_536_000);
                    now_utc.timestamp_millis() + clamped * 1000
                } else if !run_at_raw.is_empty() {
                    match parse_run_at_ms(run_at_raw) {
                        Some(ms) => ms,
                        None => {
                            let result = json!({ "ok": false, "error": format!("Could not parse run_at '{run_at_raw}'. Use delay_seconds (e.g. 60) or ISO/local time like 'YYYY-MM-DD HH:MM:SS' or 'HH:MM'.") });
                            let step = json!({
                                "id": step_id,
                                "kind": "tool",
                                "label": "Set timer failed",
                                "detail": "Invalid run_at format",
                                "duration": "0ms"
                            });
                            return (result, step);
                        }
                    }
                } else {
                    let result = json!({ "ok": false, "error": "Provide `delay_seconds` (e.g. 60) or `run_at`." });
                    let step = json!({
                        "id": step_id,
                        "kind": "tool",
                        "label": "Set timer failed",
                        "detail": "Missing delay_seconds or run_at",
                        "duration": "0ms"
                    });
                    return (result, step);
                };
                let delay_secs = ((fire_at_ms - now_utc.timestamp_millis()).max(1) + 999) / 1000;
                let fire_local = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(fire_at_ms)
                    .map(|dt| dt.with_timezone(&chrono::Local))
                    .unwrap_or_else(chrono::Local::now);
                let schedule_label = if fire_local.date_naive() == chrono::Local::now().date_naive() {
                    format!("Once at {}", fire_local.format("%H:%M:%S"))
                } else {
                    format!("Once · {}", fire_local.format("%Y-%m-%d %H:%M:%S"))
                };
                let title = args
                    .get("title")
                    .or_else(|| args.get("name"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| format!("Timer ({})", format_short_duration(delay_secs)));
                let target_groupie = if chat_id == "head-assistant" {
                    "My Assistant".to_string()
                } else {
                    groupie_id
                        .and_then(|gid| self.db.get_groupie(gid).ok().flatten())
                        .and_then(|g| g.get("name").and_then(|v| v.as_str()).map(ToString::to_string))
                        .unwrap_or_else(|| "My Workspace".to_string())
                };
                let item = json!({
                    "id": format!("timer-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "timer",
                    "oneShot": true,
                    "name": title,
                    "schedule": schedule_label,
                    "alertMessage": alert_msg,
                    "prompt": alert_msg,
                    "summary": format!("Alert: {}", alert_msg.chars().take(140).collect::<String>()),
                    "fireAtMs": fire_at_ms,
                    "fireAtIso": fire_local.to_rfc3339(),
                    "delaySeconds": delay_secs,
                    "targetGroupie": target_groupie,
                    "chatId": chat_id,
                    "enabled": true,
                    "status": "scheduled",
                    "acknowledged": false,
                    "lastRun": "Scheduled",
                    "createdAt": crate::db::now_iso(),
                });
                let result = match self.db.upsert_automation(&item) {
                    Ok(saved) => {
                        let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "automations", "item": saved }));
                        json!({
                            "ok": true,
                            "timer": saved,
                            "firesAt": fire_local.format("%Y-%m-%d %H:%M:%S %Z").to_string(),
                            "delaySeconds": delay_secs,
                            "note": "This timer will automatically wake you up in this chat when due (it is not shown as a popup to the user). Carry out the prompt when you wake up."
                        })
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let preview: String = alert_msg.chars().take(80).collect();
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Set timer: {title}"),
                    "detail": format!("{schedule_label} · {preview}"),
                    "sync": "automations",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "create_schedule" => {
                let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("Untitled schedule").trim().to_string();
                let mut schedule = args.get("schedule").and_then(|v| v.as_str()).unwrap_or("Daily at 09:00").trim().to_string();
                let prompt = args.get("prompt").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                let alert_message = args
                    .get("alert_message")
                    .or_else(|| args.get("alertMessage"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string);
                let now_utc = chrono::Utc::now();
                let fire_at_ms = args
                    .get("delay_seconds")
                    .and_then(|v| v.as_i64())
                    .map(|s| now_utc.timestamp_millis() + s.clamp(1, 31_536_000) * 1000)
                    .or_else(|| {
                        args.get("run_at")
                            .and_then(|v| v.as_str())
                            .and_then(parse_run_at_ms)
                    });
                let is_one_shot = fire_at_ms.is_some();
                if let Some(ms) = fire_at_ms {
                    if let Some(dt) = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms) {
                        let local = dt.with_timezone(&chrono::Local);
                        if schedule.is_empty() || schedule == "Daily at 09:00" {
                            schedule = format!("Once · {}", local.format("%Y-%m-%d %H:%M:%S"));
                        }
                    }
                }
                let default_groupie = if chat_id == "head-assistant" {
                    "My Assistant".to_string()
                } else {
                    groupie_id
                        .and_then(|gid| self.db.get_groupie(gid).ok().flatten())
                        .and_then(|g| g.get("name").and_then(|v| v.as_str()).map(ToString::to_string))
                        .unwrap_or_else(|| "My Workspace".to_string())
                };
                let target_groupie = args
                    .get("target_groupie")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(&default_groupie);
                let summary = args
                    .get("summary")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| {
                        alert_message
                            .as_deref()
                            .unwrap_or(prompt.as_str())
                            .chars()
                            .take(160)
                            .collect()
                    });
                let mut item = json!({
                    "id": format!("{}-{}", if is_one_shot { "timer" } else { "auto" }, uuid::Uuid::new_v4().simple()),
                    "kind": if is_one_shot { "timer" } else { "schedule" },
                    "oneShot": is_one_shot,
                    "name": if name.is_empty() { "Untitled schedule".to_string() } else { name.clone() },
                    "schedule": schedule,
                    "prompt": prompt,
                    "summary": summary,
                    "targetGroupie": target_groupie,
                    "enabled": args.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                    "lastRun": if is_one_shot { "Scheduled" } else { "Never" },
                    "chatId": chat_id,
                    "createdAt": crate::db::now_iso(),
                });
                if let Some(am) = alert_message {
                    item.as_object_mut().unwrap().insert("alertMessage".into(), json!(am));
                }
                if let Some(ms) = fire_at_ms {
                    let obj = item.as_object_mut().unwrap();
                    obj.insert("fireAtMs".into(), json!(ms));
                    obj.insert("status".into(), json!("scheduled"));
                    obj.insert("acknowledged".into(), json!(false));
                }
                let result = match self.db.upsert_automation(&item) {
                    Ok(saved) => {
                        let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "automations", "item": saved }));
                        json!({ "ok": true, "schedule": saved })
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Added schedule: {}", name),
                    "detail": schedule,
                    "sync": "automations",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "update_schedule" => {
                let sid = args.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let result = match self.db.get_automation(sid) {
                    Ok(Some(mut cur)) => {
                        if let Some(m) = cur.as_object_mut() {
                            if let Some(v) = args.get("name").and_then(|v| v.as_str()) { m.insert("name".into(), json!(v)); }
                            if let Some(v) = args.get("schedule").and_then(|v| v.as_str()) { m.insert("schedule".into(), json!(v)); }
                            if let Some(v) = args.get("prompt").and_then(|v| v.as_str()) { m.insert("prompt".into(), json!(v)); }
                            if let Some(v) = args.get("summary").and_then(|v| v.as_str()) { m.insert("summary".into(), json!(v)); }
                            if let Some(v) = args.get("enabled").and_then(|v| v.as_bool()) { m.insert("enabled".into(), json!(v)); }
                        }
                        match self.db.upsert_automation(&cur) {
                            Ok(saved) => {
                                let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "automations", "item": saved }));
                                json!({ "ok": true, "schedule": saved })
                            }
                            Err(e) => json!({ "ok": false, "error": e }),
                        }
                    }
                    _ => json!({ "ok": false, "error": format!("Schedule '{sid}' not found.") }),
                };
                let sched_lbl = result.pointer("/schedule/name").and_then(|v| v.as_str()).unwrap_or("schedule");
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Updated schedule: {sched_lbl}"),
                    "detail": result.pointer("/schedule/schedule").and_then(|v| v.as_str()).unwrap_or(""),
                    "sync": "automations",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "delete_schedule" => {
                let sid = args.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let deleted = self.db.delete_automation(sid).unwrap_or(false);
                if deleted {
                    let _ = self.events_tx.send(json!({ "type": "work_sync", "sync": "automations" }));
                }
                let result = if deleted {
                    json!({ "ok": true, "deletedId": sid })
                } else {
                    json!({ "ok": false, "error": format!("Schedule '{sid}' not found.") })
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": if deleted { "Deleted schedule" } else { "Schedule not found" },
                    "detail": "",
                    "sync": "automations",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "list_workflows" => {
                let list = workflows::list_workflows(&self.db);
                let summaries: Vec<Value> = list
                    .iter()
                    .map(|w| {
                        let nodes = w.get("nodes").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                        let edges = w.get("edges").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                        let trigger = nodes
                            .iter()
                            .find(|n| n.get("type").and_then(|v| v.as_str()).unwrap_or("").starts_with("trigger_"))
                            .and_then(|n| n.get("type").and_then(|v| v.as_str()))
                            .unwrap_or("none");
                        json!({
                            "id": w.get("id"),
                            "name": w.get("name"),
                            "description": w.get("description"),
                            "active": w.get("active"),
                            "trigger": trigger,
                            "nodeCount": nodes.len(),
                            "edgeCount": edges.len(),
                            "lastRunAt": w.get("lastRunAt"),
                            "lastStatus": w.get("lastStatus"),
                        })
                    })
                    .collect();
                let count = summaries.len();
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Listed {count} workflow(s)"),
                    "detail": "",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (json!({ "ok": true, "workflows": summaries, "count": count }), step)
            }
            "get_workflow" => {
                let q = args.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
                let all = workflows::list_workflows(&self.db);
                let found = all
                    .iter()
                    .find(|w| w.get("id").and_then(|v| v.as_str()) == Some(q))
                    .or_else(|| {
                        let ql = q.to_ascii_lowercase();
                        all.iter().find(|w| {
                            w.get("name")
                                .and_then(|v| v.as_str())
                                .map(|n| n.to_ascii_lowercase().contains(&ql))
                                .unwrap_or(false)
                        })
                    })
                    .cloned();
                let result = match found {
                    Some(wf) => {
                        let wid = wf.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let execs: Vec<Value> = workflows::list_executions(&self.db, Some(wid))
                            .into_iter()
                            .take(5)
                            .collect();
                        json!({
                            "ok": true,
                            "workflow": credentials::redact_workflow_for_llm(&wf),
                            "recentExecutions": execs
                        })
                    }
                    None => json!({ "ok": false, "error": format!("Workflow '{q}' not found.") }),
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Inspected workflow {q}"),
                    "detail": "",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "create_workflow" => {
                let (ceil_perm, ceil_ws) = resolve_wf_caller(&self.db, chat_id, groupie_id);
                let mut wf_args = args.clone();
                sanitize_wf_nodes(&mut wf_args, ceil_perm, ceil_ws.as_deref());
                let result = match workflows::upsert_workflow(&self.db, &wf_args, None) {
                    Ok(wf) => {
                        let _ = self.events_tx.send(json!({
                            "type": "workflows_updated",
                            "workflows": workflows::list_workflows(&self.db),
                        }));
                        json!({ "ok": true, "workflow": wf })
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let lbl = result
                    .pointer("/workflow/name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("workflow");
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Created workflow: {lbl}"),
                    "detail": result.pointer("/workflow/id").and_then(|v| v.as_str()).unwrap_or(""),
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "update_workflow" => {
                let (ceil_perm, ceil_ws) = resolve_wf_caller(&self.db, chat_id, groupie_id);
                let wid = args.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
                let result = match workflows::get_workflow(&self.db, wid) {
                    Some(mut cur) => {
                        if let Some(m) = cur.as_object_mut() {
                            for key in ["name", "description", "active", "nodes", "edges"] {
                                if let Some(val) = args.get(key) {
                                    m.insert(key.to_string(), val.clone());
                                }
                            }
                        }
                        sanitize_wf_nodes(&mut cur, ceil_perm, ceil_ws.as_deref());
                        match workflows::upsert_workflow(&self.db, &cur, Some(wid)) {
                            Ok(saved) => {
                                let _ = self.events_tx.send(json!({
                                    "type": "workflows_updated",
                                    "workflows": workflows::list_workflows(&self.db),
                                }));
                                json!({ "ok": true, "workflow": saved })
                            }
                            Err(e) => json!({ "ok": false, "error": e }),
                        }
                    }
                    None => json!({ "ok": false, "error": format!("Workflow '{wid}' not found.") }),
                };
                let active_txt = result
                    .pointer("/workflow/active")
                    .and_then(|v| v.as_bool())
                    .map(|a| if a { "Active" } else { "Paused" })
                    .unwrap_or("");
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Updated workflow {wid}"),
                    "detail": active_txt,
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "delete_workflow" => {
                let wid = args.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
                let deleted = workflows::delete_workflow(&self.db, wid).unwrap_or(false);
                if deleted {
                    let _ = self.events_tx.send(json!({
                        "type": "workflows_updated",
                        "workflows": workflows::list_workflows(&self.db),
                    }));
                }
                let result = if deleted {
                    json!({ "ok": true, "deletedId": wid })
                } else {
                    json!({ "ok": false, "error": format!("Workflow '{wid}' not found.") })
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Deleted workflow {wid}"),
                    "detail": "",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "run_workflow" => {
                let (ceil_perm, ceil_ws) = resolve_wf_caller(&self.db, chat_id, groupie_id);
                let wid = args.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
                let payload = args.get("payload").cloned().unwrap_or_else(|| json!({}));
                let result = match workflows::execute_workflow_with_ceiling(
                    self.db.clone(),
                    self.clone(),
                    self.events_tx.clone(),
                    wid,
                    "manual",
                    payload,
                    None,
                    Some((ceil_perm, ceil_ws)),
                )
                .await
                {
                    Ok(exec) => {
                        let _ = self.events_tx.send(json!({
                            "type": "workflows_updated",
                            "workflows": workflows::list_workflows(&self.db),
                        }));
                        json!({ "ok": true, "execution": exec })
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let st_lbl = result
                    .pointer("/execution/status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("done");
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Ran workflow {wid} ({st_lbl})"),
                    "detail": "",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "list_credentials" => {
                let creds = credentials::list_credentials_public(&self.db);
                let count = creds.len();
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Listed {count} encrypted credential(s)"),
                    "detail": "",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (json!({ "ok": true, "credentials": creds, "count": count }), step)
            }
            _ => unreachable!(),
        }
    }
}
