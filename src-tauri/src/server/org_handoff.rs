use super::org::ORG_KV_KEY;
use super::{err_json, ok_json, AppState};
use crate::db::{now_iso, ZetoDb};
use crate::kanban::{self, KanbanColumn};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use tokio::sync::broadcast;

static ORG_TASKS_LOCK: Mutex<()> = Mutex::new(());

pub(crate) const ORG_TASKS_KV_KEY: &str = "my_org_tasks_v1";
pub(crate) const ORG_MAX_TASKS: usize = 200;
const MAX_TITLE_CHARS: usize = 240;
const MAX_BODY_CHARS: usize = 4000;
const MAX_LABEL_CHARS: usize = 160;
const MAX_TREE_HOPS: usize = 64;

const VALID_STATUSES: &[&str] = &[
    "queued",
    "in_progress",
    "review",
    "blocked",
    "done",
    "cancelled",
];
const VALID_PRIORITIES: &[&str] = &["low", "medium", "high", "critical"];

#[derive(Debug, Clone)]
struct OrgNodeInfo {
    id: String,
    parent_id: Option<String>,
    tier: String,
    label: String,
}

impl OrgNodeInfo {
    fn is_ceo(&self) -> bool {
        // Strict root + executive tier check so neither a non-root executive nor an
        // orphaned non-executive node can masquerade as CEO.
        self.parent_id.is_none() && self.tier == "executive"
    }

    fn is_manager(&self) -> bool {
        !self.is_ceo() && self.tier == "manager"
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OrgTasksQuery {
    #[serde(alias = "viewer_node_id")]
    pub viewer_node_id: Option<String>,
}

fn load_org_nodes(db: &ZetoDb) -> Result<HashMap<String, OrgNodeInfo>, String> {
    let raw = db
        .get_kv(ORG_KV_KEY)?
        .ok_or_else(|| "My Org hierarchy is not configured yet.".to_string())?;
    let arr = raw
        .as_array()
        .ok_or_else(|| "My Org hierarchy data is invalid.".to_string())?;
    let mut map = HashMap::with_capacity(arr.len());
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let id = obj
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if id.is_empty() {
            continue;
        }
        let parent_id = obj
            .get("parentId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let tier = obj
            .get("tier")
            .and_then(Value::as_str)
            .unwrap_or("worker")
            .trim()
            .to_ascii_lowercase();
        let title = obj
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let employee_name = obj
            .get("employeeName")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let label = match (title.is_empty(), employee_name.is_empty()) {
            (false, false) => format!("{title} ({employee_name})"),
            (false, true) => title.to_string(),
            (true, false) => employee_name.to_string(),
            (true, true) => id.to_string(),
        };
        map.insert(
            id.to_string(),
            OrgNodeInfo {
                id: id.to_string(),
                parent_id,
                tier,
                label,
            },
        );
    }
    Ok(map)
}

fn is_strict_descendant(
    nodes: &HashMap<String, OrgNodeInfo>,
    ancestor_id: &str,
    candidate_id: &str,
) -> bool {
    if ancestor_id == candidate_id {
        return false;
    }
    let mut visited = HashSet::new();
    let mut current = match nodes.get(candidate_id) {
        Some(n) => n.parent_id.as_deref(),
        None => return false,
    };
    let mut hops = 0usize;
    while let Some(pid) = current {
        hops += 1;
        if hops > MAX_TREE_HOPS || !visited.insert(pid.to_string()) {
            return false;
        }
        if pid == ancestor_id {
            return true;
        }
        current = nodes.get(pid).and_then(|n| n.parent_id.as_deref());
    }
    false
}

fn subtree_ids(nodes: &HashMap<String, OrgNodeInfo>, root_id: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    if !nodes.contains_key(root_id) {
        return out;
    }
    out.insert(root_id.to_string());
    for candidate_id in nodes.keys() {
        if is_strict_descendant(nodes, root_id, candidate_id) {
            out.insert(candidate_id.clone());
        }
    }
    out
}

fn load_tasks(db: &ZetoDb) -> Result<Vec<Value>, String> {
    let Some(val) = db.get_kv(ORG_TASKS_KV_KEY)? else {
        return Ok(Vec::new());
    };
    Ok(val.as_array().cloned().unwrap_or_default())
}

fn save_tasks(db: &ZetoDb, tasks: &[Value]) -> Result<(), String> {
    db.set_kv(ORG_TASKS_KV_KEY, &Value::Array(tasks.to_vec()))
}

fn normalize_status(raw: &str) -> Result<String, String> {
    let s = raw.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    if VALID_STATUSES.contains(&s.as_str()) {
        Ok(s)
    } else {
        Err(format!(
            "Invalid task status '{}'. Expected one of: {}.",
            raw.trim(),
            VALID_STATUSES.join(", ")
        ))
    }
}

fn normalize_priority(raw: &str) -> Result<String, String> {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return Ok("medium".to_string());
    }
    if VALID_PRIORITIES.contains(&s.as_str()) {
        Ok(s)
    } else {
        Err(format!(
            "Invalid priority '{}'. Expected one of: {}.",
            raw.trim(),
            VALID_PRIORITIES.join(", ")
        ))
    }
}

fn check_len(field: &str, value: &str, max_chars: usize) -> Result<(), String> {
    if value.chars().count() > max_chars {
        return Err(format!(
            "Field '{field}' exceeds max length of {max_chars} characters."
        ));
    }
    Ok(())
}

fn str_field<'a>(obj: &'a serde_json::Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    for key in keys {
        if let Some(s) = obj.get(*key).and_then(Value::as_str) {
            return Some(s);
        }
    }
    None
}

fn map_task_status_to_kanban(status: &str) -> Option<KanbanColumn> {
    match status {
        "queued" => Some(KanbanColumn::Todo),
        "in_progress" => Some(KanbanColumn::InProgress),
        "review" => Some(KanbanColumn::Review),
        "blocked" | "cancelled" => Some(KanbanColumn::Blocked),
        "done" => Some(KanbanColumn::Done),
        _ => None,
    }
}

/// Strict status transition rules mirroring Kanban column constraints.
/// Prevents skipping directly from `queued` or `blocked` to `done`.
fn can_transition_task_status(from: &str, to: &str) -> bool {
    if from == to {
        return true;
    }
    match from {
        "queued" => matches!(to, "in_progress" | "blocked" | "cancelled"),
        "in_progress" => matches!(to, "queued" | "review" | "done" | "blocked" | "cancelled"),
        "review" => matches!(to, "in_progress" | "done" | "blocked" | "cancelled"),
        "blocked" => matches!(to, "queued" | "in_progress" | "review" | "cancelled"),
        "done" => matches!(to, "review" | "in_progress" | "queued"),
        "cancelled" => matches!(to, "queued" | "in_progress"),
        _ => false,
    }
}

/// Assigns a task inside My Org with strict top-down hierarchy enforcement:
/// - CEO (root node) may assign to any employee node.
/// - Manager may assign strictly to descendants within their own reporting subtree.
/// - Workers, Specialists, and Reviewers cannot assign tasks to others.
pub(crate) fn assign_org_task(
    db: &ZetoDb,
    events_tx: &broadcast::Sender<Value>,
    caller_node_id: &str,
    args: &Value,
) -> Result<Value, String> {
    let caller_id = caller_node_id.trim();
    if caller_id.is_empty() {
        return Err("Missing caller node ID.".to_string());
    }
    let obj = args
        .as_object()
        .ok_or_else(|| "Task assignment payload must be a JSON object.".to_string())?;

    let nodes = load_org_nodes(db)?;
    let caller = nodes
        .get(caller_id)
        .ok_or_else(|| format!("Caller node '{caller_id}' does not exist in My Org."))?;

    let assignee_id = str_field(obj, &["assigneeNodeId", "assignee_node_id", "to_node_id"])
        .map(str::trim)
        .unwrap_or("");
    if assignee_id.is_empty() {
        return Err("Field 'assigneeNodeId' is required.".to_string());
    }
    let assignee = nodes
        .get(assignee_id)
        .ok_or_else(|| format!("Assignee node '{assignee_id}' does not exist in My Org."))?;

    // Strict top-down hierarchy authorization.
    if caller.is_ceo() {
        // CEO may assign to any valid employee node.
    } else if caller.is_manager() {
        if !is_strict_descendant(&nodes, &caller.id, &assignee.id) {
            return Err(format!(
                "Manager '{}' can only assign tasks to direct or indirect reports inside their own subtree (cannot assign to '{}').",
                caller.label, assignee.label
            ));
        }
    } else {
        return Err(format!(
            "Role '{}' (tier '{}') is not permitted to assign tasks to other employees.",
            caller.label, caller.tier
        ));
    }

    let title = str_field(obj, &["title"])
        .map(str::trim)
        .unwrap_or("");
    if title.is_empty() {
        return Err("Field 'title' is required and must not be empty.".to_string());
    }
    check_len("title", title, MAX_TITLE_CHARS)?;

    let instructions = str_field(obj, &["instructions", "description"])
        .map(str::trim)
        .unwrap_or("");
    check_len("instructions", instructions, MAX_BODY_CHARS)?;

    let priority = normalize_priority(str_field(obj, &["priority"]).unwrap_or("medium"))?;
    let due_at = str_field(obj, &["dueAt", "due_at"])
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(d) = due_at {
        check_len("dueAt", d, MAX_LABEL_CHARS)?;
    }
    let sync_kanban = obj
        .get("syncKanban")
        .or_else(|| obj.get("sync_kanban"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let _guard = ORG_TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut tasks = load_tasks(db)?;
    if tasks.len() >= ORG_MAX_TASKS {
        return Err(format!(
            "My Org task queue has reached the maximum of {ORG_MAX_TASKS} tasks."
        ));
    }

    let task_id = format!("otask-{}", uuid::Uuid::new_v4().simple());
    let kanban_card_id = if sync_kanban {
        let card = kanban::create_card(
            db,
            &json!({
                "title": title,
                "description": instructions,
                "column": "todo",
                "priority": priority,
                "assigneeNodeId": assignee.id,
                "assigneeLabel": assignee.label,
                "createdBy": caller.label,
                "orgTaskId": task_id
            }),
        )?;
        Some(card.id)
    } else {
        None
    };

    let now = now_iso();
    let task = json!({
        "id": task_id,
        "title": title,
        "instructions": instructions,
        "priority": priority,
        "status": "queued",
        "assignedByNodeId": caller.id,
        "assignedByLabel": caller.label,
        "assigneeNodeId": assignee.id,
        "assigneeLabel": assignee.label,
        "dueAt": due_at,
        "resultSummary": Value::Null,
        "kanbanCardId": kanban_card_id,
        "createdAt": now,
        "updatedAt": now,
        "completedAt": Value::Null
    });

    tasks.push(task.clone());
    if let Err(err) = save_tasks(db, &tasks) {
        // Roll back the synced Kanban card so a failed save never leaves an orphan.
        if let Some(card_id) = kanban_card_id.as_deref() {
            let _ = kanban::delete_card(db, card_id);
        }
        return Err(err);
    }
    if let Some(card_id) = kanban_card_id.as_deref() {
        let _ = events_tx.send(json!({ "type": "kanban_updated", "action": "created", "cardId": card_id }));
    }
    let _ = events_tx.send(json!({
        "type": "org_task_updated",
        "action": "assigned",
        "task": task
    }));
    Ok(task)
}

/// Lists org tasks strictly scoped to the viewer's position in My Org:
/// - CEO sees all tasks.
/// - Manager sees tasks assigned to themselves/their subtree, plus tasks they directly assigned.
/// - Workers, Specialists, and Reviewers see only tasks assigned to themselves.
pub(crate) fn list_org_tasks(db: &ZetoDb, viewer_node_id: &str) -> Result<Vec<Value>, String> {
    let viewer_id = viewer_node_id.trim();
    if viewer_id.is_empty() {
        return Err("Missing viewer node ID.".to_string());
    }
    let nodes = load_org_nodes(db)?;
    let viewer = nodes
        .get(viewer_id)
        .ok_or_else(|| format!("Viewer node '{viewer_id}' does not exist in My Org."))?;

    let tasks = load_tasks(db)?;
    if viewer.is_ceo() {
        return Ok(tasks);
    }

    if viewer.is_manager() {
        let visible_subtree = subtree_ids(&nodes, &viewer.id);
        return Ok(tasks
            .into_iter()
            .filter(|t| {
                let assignee = t.get("assigneeNodeId").and_then(Value::as_str).unwrap_or("");
                let assigner = t.get("assignedByNodeId").and_then(Value::as_str).unwrap_or("");
                visible_subtree.contains(assignee) || assigner == viewer.id
            })
            .collect());
    }

    Ok(tasks
        .into_iter()
        .filter(|t| t.get("assigneeNodeId").and_then(Value::as_str) == Some(viewer.id.as_str()))
        .collect())
}

/// Updates an org task status and optional result summary with caller authorization:
/// - CEO may update any task.
/// - A Manager strictly above the assignee (or the assigner if CEO/manager-above) may update/cancel.
/// - The assignee may update progress statuses on their own task (cannot cancel tasks assigned by others).
pub(crate) fn update_org_task_status(
    db: &ZetoDb,
    events_tx: &broadcast::Sender<Value>,
    caller_node_id: &str,
    task_id: &str,
    status: &str,
    result_summary: Option<&str>,
) -> Result<Value, String> {
    let caller_id = caller_node_id.trim();
    let tid = task_id.trim();
    if caller_id.is_empty() {
        return Err("Missing caller node ID.".to_string());
    }
    if tid.is_empty() {
        return Err("Missing task ID.".to_string());
    }
    let next_status = normalize_status(status)?;
    if let Some(summary) = result_summary {
        check_len("resultSummary", summary, MAX_BODY_CHARS)?;
    }

    let nodes = load_org_nodes(db)?;
    let caller = nodes
        .get(caller_id)
        .ok_or_else(|| format!("Caller node '{caller_id}' does not exist in My Org."))?;

    let _guard = ORG_TASKS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut tasks = load_tasks(db)?;
    let idx = tasks
        .iter()
        .position(|t| t.get("id").and_then(Value::as_str) == Some(tid))
        .ok_or_else(|| format!("Org task '{tid}' not found."))?;

    let current_status = tasks[idx]
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("queued")
        .to_string();
    let assignee_id = tasks[idx]
        .get("assigneeNodeId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let assigned_by_id = tasks[idx]
        .get("assignedByNodeId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let is_ceo = caller.is_ceo();
    let is_manager_above_assignee =
        caller.is_manager() && is_strict_descendant(&nodes, &caller.id, &assignee_id);
    let is_assignee = caller.id == assignee_id;

    if !is_ceo && !is_manager_above_assignee && !is_assignee {
        return Err(format!(
            "Employee '{}' is not authorized to update org task '{tid}'.",
            caller.label
        ));
    }
    if next_status == "cancelled"
        && !is_ceo
        && !is_manager_above_assignee
        && assigned_by_id != caller.id
    {
        return Err(
            "Only the CEO, a manager above the assignee, or the original assigner may cancel this task."
                .to_string(),
        );
    }
    if !can_transition_task_status(&current_status, &next_status) {
        return Err(format!(
            "Invalid task status transition from '{current_status}' to '{next_status}'."
        ));
    }

    let kanban_card_id = tasks[idx]
        .get("kanbanCardId")
        .and_then(Value::as_str)
        .map(str::to_string);

    let now = now_iso();
    if let Some(obj) = tasks[idx].as_object_mut() {
        obj.insert("status".into(), json!(next_status));
        obj.insert("updatedAt".into(), json!(now));
        obj.insert("updatedByNodeId".into(), json!(caller.id));
        obj.insert("updatedByLabel".into(), json!(caller.label));
        if let Some(summary) = result_summary {
            let trimmed = summary.trim();
            if !trimmed.is_empty() {
                obj.insert("resultSummary".into(), json!(trimmed));
            }
        }
        if next_status == "done" {
            obj.insert("completedAt".into(), json!(now));
        } else {
            obj.insert("completedAt".into(), Value::Null);
        }
    }

    let mut updated = tasks[idx].clone();
    save_tasks(db, &tasks)?;

    // Sync linked Kanban card after org task persistence succeeds so failed saves never desync the board.
    let mut kanban_sync_warning: Option<String> = None;
    if let (Some(card_id), Some(target_col)) =
        (kanban_card_id.as_deref(), map_task_status_to_kanban(&next_status))
    {
        match kanban::move_card(db, card_id, target_col) {
            Ok(_) => {
                let _ = events_tx.send(json!({ "type": "kanban_updated", "action": "moved", "cardId": card_id }));
            }
            Err(err) => {
                kanban_sync_warning = Some(err);
            }
        }
    }
    if let (Some(warning), Some(obj)) = (kanban_sync_warning, updated.as_object_mut()) {
        obj.insert("kanbanSyncWarning".into(), json!(warning));
    }

    let _ = events_tx.send(json!({
        "type": "org_task_updated",
        "action": "updated",
        "task": updated
    }));
    Ok(updated)
}

fn classify_err(msg: &str) -> (StatusCode, &'static str) {
    let lo = msg.to_ascii_lowercase();
    if lo.contains("not found") {
        (StatusCode::NOT_FOUND, "NOT_FOUND")
    } else if lo.contains("not permitted")
        || lo.contains("not authorized")
        || lo.contains("can only assign")
        || lo.contains("may cancel")
    {
        (StatusCode::FORBIDDEN, "FORBIDDEN")
    } else if lo.contains("maximum") || lo.contains("invalid task status transition") {
        (StatusCode::CONFLICT, "CONFLICT")
    } else {
        (StatusCode::BAD_REQUEST, "INVALID_INPUT")
    }
}

pub(super) async fn list_org_tasks_api(
    State(st): State<AppState>,
    Query(query): Query<OrgTasksQuery>,
) -> Response {
    let viewer = match query.viewer_node_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(v) => v.to_string(),
        None => load_org_nodes(&st.db)
            .ok()
            .and_then(|nodes| nodes.into_values().find(|n| n.is_ceo()).map(|n| n.id))
            .unwrap_or_default(),
    };
    match list_org_tasks(&st.db, &viewer) {
        Ok(tasks) => ok_json(json!({
            "ok": true,
            "tasks": tasks,
            "maxTasks": ORG_MAX_TASKS
        })),
        Err(e) => {
            let (status, code) = classify_err(&e);
            err_json(status, code, e)
        }
    }
}

pub(super) async fn assign_org_task_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let caller = body
        .as_object()
        .and_then(|o| str_field(o, &["callerNodeId", "caller_node_id"]))
        .unwrap_or("");
    match assign_org_task(&st.db, &st.events_tx, caller, &body) {
        Ok(task) => ok_json(json!({ "ok": true, "task": task })),
        Err(e) => {
            let (status, code) = classify_err(&e);
            err_json(status, code, e)
        }
    }
}

pub(super) async fn update_org_task_api(
    State(st): State<AppState>,
    Path(task_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let obj = body.as_object();
    let caller = obj
        .and_then(|o| str_field(o, &["callerNodeId", "caller_node_id"]))
        .unwrap_or("");
    let status = obj
        .and_then(|o| str_field(o, &["status"]))
        .unwrap_or("");
    let summary = obj.and_then(|o| str_field(o, &["resultSummary", "result_summary"]));
    match update_org_task_status(&st.db, &st.events_tx, caller, &task_id, status, summary) {
        Ok(task) => ok_json(json!({ "ok": true, "task": task })),
        Err(e) => {
            let (status_code, code) = classify_err(&e);
            err_json(status_code, code, e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_org() -> (ZetoDb, broadcast::Sender<Value>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "zeto-org-handoff-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let db = ZetoDb::open(Some(dir.clone())).expect("db");
        let (tx, _rx) = broadcast::channel(16);
        db.set_kv(
            ORG_KV_KEY,
            &json!([
                { "id": "ceo", "parentId": null, "employeeName": "Alex", "title": "CEO", "role": "Chief Executive", "tier": "executive", "modelId": "m1", "reasoning": "high", "permissionLevel": "standard", "responsibilities": "Lead." },
                { "id": "eng-mgr", "parentId": "ceo", "employeeName": "Sam", "title": "Engineering Manager", "role": "Eng Lead", "tier": "manager", "modelId": "m2", "reasoning": "medium", "permissionLevel": "standard", "responsibilities": "Deliver." },
                { "id": "ops-mgr", "parentId": "ceo", "employeeName": "Jordan", "title": "Operations Manager", "role": "Ops Lead", "tier": "manager", "modelId": "m2", "reasoning": "medium", "permissionLevel": "standard", "responsibilities": "Operate." },
                { "id": "eng-worker", "parentId": "eng-mgr", "employeeName": "Pat", "title": "Frontend Builder", "role": "UI", "tier": "worker", "modelId": "m3", "reasoning": "low", "permissionLevel": "sandbox", "responsibilities": "Build UI." },
                { "id": "eng-spec", "parentId": "eng-mgr", "employeeName": "Taylor", "title": "Security Specialist", "role": "Security", "tier": "specialist", "modelId": "m3", "reasoning": "medium", "permissionLevel": "sandbox", "responsibilities": "Audit." },
                { "id": "eng-rev", "parentId": "eng-mgr", "employeeName": "Morgan", "title": "Code Reviewer", "role": "Review", "tier": "reviewer", "modelId": "m3", "reasoning": "medium", "permissionLevel": "sandbox", "responsibilities": "Review." },
                { "id": "ops-worker", "parentId": "ops-mgr", "employeeName": "Casey", "title": "Support Worker", "role": "Support", "tier": "worker", "modelId": "m3", "reasoning": "low", "permissionLevel": "sandbox", "responsibilities": "Tickets." },
                { "id": "rogue-exec", "parentId": "ops-mgr", "employeeName": "Riley", "title": "Advisor", "role": "Advisory", "tier": "executive", "modelId": "m3", "reasoning": "low", "permissionLevel": "sandbox", "responsibilities": "Advise." }
            ]),
        )
        .unwrap();
        (db, tx, dir)
    }

    #[test]
    fn enforces_top_down_assignment_hierarchy() {
        let (db, tx, dir) = setup_org();

        // CEO can assign to anyone, with optional Kanban sync.
        let t_ceo = assign_org_task(
            &db,
            &tx,
            "ceo",
            &json!({
                "assigneeNodeId": "eng-mgr",
                "title": "Plan Q2 roadmap",
                "priority": "high",
                "syncKanban": true
            }),
        )
        .unwrap();
        assert!(t_ceo["kanbanCardId"].as_str().is_some());
        let cards = kanban::list_cards(&db, Some(KanbanColumn::Todo), Some("eng-mgr"), None).unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].org_task_id.as_deref(), t_ceo["id"].as_str());

        // Manager can assign to descendants in own subtree.
        assign_org_task(
            &db,
            &tx,
            "eng-mgr",
            &json!({ "assigneeNodeId": "eng-worker", "title": "Ship grid view" }),
        )
        .unwrap();

        // Manager CANNOT assign to sibling manager, parent/CEO, self, or another subtree's worker.
        for bad_target in ["ops-mgr", "ceo", "eng-mgr", "ops-worker"] {
            let err = assign_org_task(
                &db,
                &tx,
                "eng-mgr",
                &json!({ "assigneeNodeId": bad_target, "title": "Should fail" }),
            )
            .unwrap_err();
            assert!(err.contains("own subtree"), "expected subtree block for {bad_target}: {err}");
        }

        // Workers, Specialists, Reviewers, and non-root "executive" tier CANNOT assign to others.
        for bad_caller in ["eng-worker", "eng-spec", "eng-rev", "rogue-exec"] {
            let err = assign_org_task(
                &db,
                &tx,
                bad_caller,
                &json!({ "assigneeNodeId": "ops-worker", "title": "Unauthorized" }),
            )
            .unwrap_err();
            assert!(err.contains("not permitted"), "expected deny for {bad_caller}: {err}");
        }

        // Unknown caller fails closed.
        assert!(assign_org_task(
            &db,
            &tx,
            "ghost",
            &json!({ "assigneeNodeId": "eng-worker", "title": "Nope" })
        )
        .is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enforces_read_isolation_and_update_authorization() {
        let (db, tx, dir) = setup_org();

        let t_eng = assign_org_task(
            &db,
            &tx,
            "eng-mgr",
            &json!({ "assigneeNodeId": "eng-worker", "title": "Build card component" }),
        )
        .unwrap();
        let t_ops = assign_org_task(
            &db,
            &tx,
            "ops-mgr",
            &json!({ "assigneeNodeId": "ops-worker", "title": "Handle queue" }),
        )
        .unwrap();
        let t_mgr = assign_org_task(
            &db,
            &tx,
            "ceo",
            &json!({ "assigneeNodeId": "eng-mgr", "title": "Review quarterly capacity" }),
        )
        .unwrap();

        // CEO sees all 3.
        assert_eq!(list_org_tasks(&db, "ceo").unwrap().len(), 3);
        // Engineering Manager sees own + subtree (2), NOT ops task.
        let eng_mgr_view = list_org_tasks(&db, "eng-mgr").unwrap();
        assert_eq!(eng_mgr_view.len(), 2);
        assert!(eng_mgr_view.iter().all(|t| t["id"] != t_ops["id"]));
        // Operations Manager sees only ops task (1).
        let ops_mgr_view = list_org_tasks(&db, "ops-mgr").unwrap();
        assert_eq!(ops_mgr_view.len(), 1);
        assert_eq!(ops_mgr_view[0]["id"], t_ops["id"]);
        // Worker sees strictly own task only (1).
        let worker_view = list_org_tasks(&db, "eng-worker").unwrap();
        assert_eq!(worker_view.len(), 1);
        assert_eq!(worker_view[0]["id"], t_eng["id"]);
        // Sibling specialist sees 0.
        assert!(list_org_tasks(&db, "eng-spec").unwrap().is_empty());
        // Unknown viewer fails closed.
        assert!(list_org_tasks(&db, "unknown").is_err());

        // Worker can update own task progress, but cannot cancel it or update another task.
        let tid_eng = t_eng["id"].as_str().unwrap();
        // Skipping queued -> done directly is rejected.
        assert!(
            update_org_task_status(&db, &tx, "eng-worker", tid_eng, "done", None)
                .unwrap_err()
                .contains("Invalid task status transition")
        );
        let updated = update_org_task_status(
            &db,
            &tx,
            "eng-worker",
            tid_eng,
            "in_progress",
            Some("Started layout"),
        )
        .unwrap();
        assert_eq!(updated["status"], "in_progress");
        let completed = update_org_task_status(
            &db,
            &tx,
            "eng-worker",
            tid_eng,
            "done",
            Some("Finished layout"),
        )
        .unwrap();
        assert!(completed["completedAt"].as_str().is_some());
        let reopened = update_org_task_status(
            &db,
            &tx,
            "eng-worker",
            tid_eng,
            "in_progress",
            Some("Follow-up tweak"),
        )
        .unwrap();
        assert!(reopened["completedAt"].is_null());
        assert!(update_org_task_status(&db, &tx, "eng-worker", tid_eng, "cancelled", None).is_err());
        assert!(update_org_task_status(
            &db,
            &tx,
            "ops-mgr",
            tid_eng,
            "done",
            Some("Cross-team hijack")
        )
        .is_err());
        // Manager above assignee CAN cancel.
        let cancelled =
            update_org_task_status(&db, &tx, "eng-mgr", tid_eng, "cancelled", Some("Superseded"))
                .unwrap();
        assert_eq!(cancelled["status"], "cancelled");

        // Orphaned non-executive node with parentId=null must NOT receive CEO authority.
        let orphan = OrgNodeInfo {
            id: "orphan".to_string(),
            parent_id: None,
            tier: "worker".to_string(),
            label: "Orphan Worker".to_string(),
        };
        assert!(!orphan.is_ceo());

        // Subordinate cannot update manager's task.
        let tid_mgr = t_mgr["id"].as_str().unwrap();
        assert!(update_org_task_status(&db, &tx, "eng-worker", tid_mgr, "in_progress", None).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
