use crate::db::{now_iso, ZetoDb};
use crate::server::{sanitize_error_message, AppState};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use tokio::sync::broadcast;

static KANBAN_LOCK: Mutex<()> = Mutex::new(());

pub const KANBAN_KV_KEY: &str = "kanban_board_v1";
pub const KANBAN_MAX_CARDS: usize = 300;
const MAX_TITLE_CHARS: usize = 240;
const MAX_DESC_CHARS: usize = 4000;
const MAX_LABEL_CHARS: usize = 160;
const MAX_DEPENDS_ON: usize = 32;

const VALID_PRIORITIES: &[&str] = &["low", "medium", "high", "critical"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KanbanColumn {
    Backlog,
    Todo,
    InProgress,
    Review,
    Done,
    Blocked,
}

impl KanbanColumn {
    pub fn all() -> &'static [Self] {
        &[
            Self::Backlog,
            Self::Todo,
            Self::InProgress,
            Self::Review,
            Self::Done,
            Self::Blocked,
        ]
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Todo => "todo",
            Self::InProgress => "in_progress",
            Self::Review => "review",
            Self::Done => "done",
            Self::Blocked => "blocked",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Backlog => "Backlog",
            Self::Todo => "Todo",
            Self::InProgress => "In Progress",
            Self::Review => "Review",
            Self::Done => "Done",
            Self::Blocked => "Blocked",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        let norm = raw.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match norm.as_str() {
            "backlog" => Ok(Self::Backlog),
            "todo" | "to_do" => Ok(Self::Todo),
            "in_progress" | "inprogress" => Ok(Self::InProgress),
            "review" | "in_review" => Ok(Self::Review),
            "done" | "complete" | "completed" => Ok(Self::Done),
            "blocked" => Ok(Self::Blocked),
            _ => Err(format!(
                "Invalid column '{}'. Expected one of: backlog, todo, in_progress, review, done, blocked.",
                raw.trim()
            )),
        }
    }

    pub fn requires_dependencies_done(self) -> bool {
        matches!(self, Self::InProgress | Self::Review | Self::Done)
    }

    /// Strict workflow transition rules.
    /// Prevents skipping directly from Backlog/Todo/Blocked into Done.
    pub fn can_transition_to(self, target: Self) -> bool {
        if self == target {
            return true;
        }
        match self {
            Self::Backlog => matches!(target, Self::Todo | Self::Blocked),
            Self::Todo => matches!(target, Self::Backlog | Self::InProgress | Self::Blocked),
            Self::InProgress => {
                matches!(target, Self::Todo | Self::Review | Self::Done | Self::Blocked)
            }
            Self::Review => matches!(target, Self::InProgress | Self::Done | Self::Blocked),
            Self::Done => matches!(target, Self::Review | Self::InProgress | Self::Todo),
            Self::Blocked => matches!(
                target,
                Self::Backlog | Self::Todo | Self::InProgress | Self::Review
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KanbanCard {
    pub id: String,
    pub title: String,
    pub description: String,
    pub column: KanbanColumn,
    pub priority: String,
    pub assignee_node_id: Option<String>,
    pub assignee_label: Option<String>,
    pub created_by: String,
    pub depends_on: Vec<String>,
    pub org_task_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KanbanListQuery {
    pub column: Option<String>,
    #[serde(alias = "assignee_node_id")]
    pub assignee_node_id: Option<String>,
    pub priority: Option<String>,
}

fn load_cards(db: &ZetoDb) -> Result<Vec<KanbanCard>, String> {
    let Some(val) = db.get_kv(KANBAN_KV_KEY)? else {
        return Ok(Vec::new());
    };
    if val.is_null() {
        return Ok(Vec::new());
    }
    serde_json::from_value(val).map_err(|e| format!("Failed to decode Kanban board state: {e}"))
}

fn save_cards(db: &ZetoDb, cards: &[KanbanCard]) -> Result<(), String> {
    let encoded = serde_json::to_value(cards)
        .map_err(|e| format!("Failed to encode Kanban board state: {e}"))?;
    db.set_kv(KANBAN_KV_KEY, &encoded)
}

fn normalize_priority(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return Ok("medium".to_string());
    }
    if VALID_PRIORITIES.contains(&trimmed.as_str()) {
        Ok(trimmed)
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

fn opt_str_field(obj: &serde_json::Map<String, Value>, keys: &[&str], max_chars: usize, field: &str) -> Result<Option<Option<String>>, String> {
    for key in keys {
        if let Some(val) = obj.get(*key) {
            return match val {
                Value::Null => Ok(Some(None)),
                Value::String(s) => {
                    check_len(field, s, max_chars)?;
                    let trimmed = s.trim();
                    if trimmed.is_empty() {
                        Ok(Some(None))
                    } else {
                        Ok(Some(Some(trimmed.to_string())))
                    }
                }
                _ => Err(format!("Field '{field}' must be a string or null.")),
            };
        }
    }
    Ok(None)
}

fn parse_depends_on_field(
    obj: &serde_json::Map<String, Value>,
) -> Result<Option<Vec<String>>, String> {
    let raw = obj.get("dependsOn").or_else(|| obj.get("depends_on"));
    let Some(val) = raw else {
        return Ok(None);
    };
    let arr = val
        .as_array()
        .ok_or_else(|| "Field 'dependsOn' must be an array of card IDs.".to_string())?;
    if arr.len() > MAX_DEPENDS_ON {
        return Err(format!(
            "Field 'dependsOn' exceeds maximum of {MAX_DEPENDS_ON} dependencies."
        ));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in arr {
        let s = item
            .as_str()
            .ok_or_else(|| "Each entry in 'dependsOn' must be a string card ID.".to_string())?
            .trim();
        if s.is_empty() {
            continue;
        }
        check_len("dependsOn item", s, MAX_LABEL_CHARS)?;
        if seen.insert(s.to_string()) {
            out.push(s.to_string());
        }
    }
    Ok(Some(out))
}

fn validate_dependencies_exist_and_acyclic(
    cards: &[KanbanCard],
    card_id: &str,
    depends_on: &[String],
) -> Result<(), String> {
    let by_id: HashMap<&str, &KanbanCard> = cards.iter().map(|c| (c.id.as_str(), c)).collect();
    for dep_id in depends_on {
        if dep_id == card_id {
            return Err("A card cannot depend on itself.".to_string());
        }
        if !by_id.contains_key(dep_id.as_str()) {
            return Err(format!("Dependency card '{dep_id}' does not exist."));
        }
    }

    // DFS from each proposed dependency to ensure `card_id` is not reachable.
    let mut stack: Vec<&str> = depends_on.iter().map(String::as_str).collect();
    let mut visited: HashSet<&str> = HashSet::new();
    while let Some(cur) = stack.pop() {
        if cur == card_id {
            return Err("Circular dependency detected in 'dependsOn'.".to_string());
        }
        if !visited.insert(cur) {
            continue;
        }
        if let Some(card) = by_id.get(cur) {
            for next in &card.depends_on {
                stack.push(next.as_str());
            }
        }
    }
    Ok(())
}

fn ensure_dependencies_done(cards: &[KanbanCard], card_id: &str, depends_on: &[String], target: KanbanColumn) -> Result<(), String> {
    if !target.requires_dependencies_done() || depends_on.is_empty() {
        return Ok(());
    }
    let by_id: HashMap<&str, &KanbanCard> = cards.iter().map(|c| (c.id.as_str(), c)).collect();
    let mut blocking: Vec<String> = Vec::new();
    for dep_id in depends_on {
        if dep_id == card_id {
            blocking.push(format!("{dep_id} (self-dependency)"));
            continue;
        }
        match by_id.get(dep_id.as_str()) {
            Some(dep) if dep.column == KanbanColumn::Done => {}
            Some(dep) => blocking.push(format!("{} ({})", dep.title, dep.column.label())),
            None => blocking.push(format!("{dep_id} (missing)")),
        }
    }
    if !blocking.is_empty() {
        return Err(format!(
            "Cannot move card to {}: unfinished dependencies: {}.",
            target.label(),
            blocking.join(", ")
        ));
    }
    Ok(())
}

pub fn list_cards(
    db: &ZetoDb,
    column: Option<KanbanColumn>,
    assignee_node_id: Option<&str>,
    priority: Option<&str>,
) -> Result<Vec<KanbanCard>, String> {
    let norm_priority = match priority {
        Some(p) if !p.trim().is_empty() => Some(normalize_priority(p)?),
        _ => None,
    };
    let norm_assignee = assignee_node_id.map(str::trim).filter(|s| !s.is_empty());
    let mut cards = load_cards(db)?;
    cards.retain(|c| {
        if let Some(col) = column {
            if c.column != col {
                return false;
            }
        }
        if let Some(ref prio) = norm_priority {
            if &c.priority != prio {
                return false;
            }
        }
        if let Some(target_assignee) = norm_assignee {
            if c.assignee_node_id.as_deref() != Some(target_assignee) {
                return false;
            }
        }
        true
    });
    Ok(cards)
}

pub fn find_card_by_org_task_id(db: &ZetoDb, org_task_id: &str) -> Result<Option<KanbanCard>, String> {
    let target = org_task_id.trim();
    if target.is_empty() {
        return Ok(None);
    }
    let cards = load_cards(db)?;
    Ok(cards
        .into_iter()
        .find(|c| c.org_task_id.as_deref() == Some(target)))
}

fn validate_org_assignee(db: &ZetoDb, assignee_node_id: Option<&str>) -> Result<(), String> {
    let Some(target) = assignee_node_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(());
    };
    let nodes = db
        .get_kv("my_org_v1")
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    if nodes.is_empty() {
        return Ok(());
    }
    let exists = nodes
        .iter()
        .any(|n| n.get("id").and_then(Value::as_str) == Some(target));
    if !exists {
        return Err(format!(
            "Workboard cards can only be assigned to employees in My Org ('{target}' not found)."
        ));
    }
    Ok(())
}

pub fn create_card(db: &ZetoDb, input: &Value) -> Result<KanbanCard, String> {
    let obj = input
        .as_object()
        .ok_or_else(|| "Card payload must be a JSON object.".to_string())?;
    let _guard = KANBAN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cards = load_cards(db)?;
    if cards.len() >= KANBAN_MAX_CARDS {
        return Err(format!(
            "Kanban board has reached the maximum of {KANBAN_MAX_CARDS} cards."
        ));
    }

    let title = obj
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if title.is_empty() {
        return Err("Field 'title' is required and must not be empty.".to_string());
    }
    check_len("title", title, MAX_TITLE_CHARS)?;

    let description = match obj.get("description") {
        Some(Value::String(s)) => {
            check_len("description", s, MAX_DESC_CHARS)?;
            s.trim().to_string()
        }
        Some(Value::Null) | None => String::new(),
        Some(_) => return Err("Field 'description' must be a string.".to_string()),
    };

    let column = match obj.get("column") {
        Some(Value::String(s)) if !s.trim().is_empty() => KanbanColumn::parse(s)?,
        Some(Value::Null) | None => KanbanColumn::Todo,
        Some(Value::String(_)) => KanbanColumn::Todo,
        Some(_) => return Err("Field 'column' must be a string.".to_string()),
    };

    let priority = match obj.get("priority") {
        Some(Value::String(s)) => normalize_priority(s)?,
        Some(Value::Null) | None => "medium".to_string(),
        Some(_) => return Err("Field 'priority' must be a string.".to_string()),
    };

    let assignee_node_id = opt_str_field(
        obj,
        &["assigneeNodeId", "assignee_node_id"],
        MAX_LABEL_CHARS,
        "assigneeNodeId",
    )?
    .flatten();
    let assignee_label = opt_str_field(
        obj,
        &["assigneeLabel", "assignee_label"],
        MAX_LABEL_CHARS,
        "assigneeLabel",
    )?
    .flatten();
    let created_by = opt_str_field(obj, &["createdBy", "created_by"], MAX_LABEL_CHARS, "createdBy")?
        .flatten()
        .unwrap_or_else(|| "operator".to_string());
    let org_task_id = opt_str_field(
        obj,
        &["orgTaskId", "org_task_id"],
        MAX_LABEL_CHARS,
        "orgTaskId",
    )?
    .flatten();
    let depends_on = parse_depends_on_field(obj)?.unwrap_or_default();
    validate_org_assignee(db, assignee_node_id.as_deref())?;

    let id = format!("kb-{}", uuid::Uuid::new_v4().simple());
    validate_dependencies_exist_and_acyclic(&cards, &id, &depends_on)?;
    ensure_dependencies_done(&cards, &id, &depends_on, column)?;

    let now = now_iso();
    let card = KanbanCard {
        id,
        title: title.to_string(),
        description,
        column,
        priority,
        assignee_node_id,
        assignee_label,
        created_by,
        depends_on,
        org_task_id,
        created_at: now.clone(),
        updated_at: now,
    };

    cards.push(card.clone());
    save_cards(db, &cards)?;
    Ok(card)
}

pub fn update_card(db: &ZetoDb, card_id: &str, patch: &Value) -> Result<KanbanCard, String> {
    let target_id = card_id.trim();
    if target_id.is_empty() {
        return Err("Card ID must not be empty.".to_string());
    }
    let obj = patch
        .as_object()
        .ok_or_else(|| "Update payload must be a JSON object.".to_string())?;

    let _guard = KANBAN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cards = load_cards(db)?;
    let idx = cards
        .iter()
        .position(|c| c.id == target_id)
        .ok_or_else(|| format!("Kanban card '{target_id}' not found."))?;

    let mut next_column = cards[idx].column;
    if let Some(col_val) = obj.get("column") {
        let s = col_val
            .as_str()
            .ok_or_else(|| "Field 'column' must be a string.".to_string())?;
        next_column = KanbanColumn::parse(s)?;
    }

    let next_depends_on = match parse_depends_on_field(obj)? {
        Some(deps) => deps,
        None => cards[idx].depends_on.clone(),
    };

    validate_dependencies_exist_and_acyclic(&cards, target_id, &next_depends_on)?;
    ensure_dependencies_done(&cards, target_id, &next_depends_on, next_column)?;
    if !cards[idx].column.can_transition_to(next_column) {
        return Err(format!(
            "Invalid column transition from {} to {}.",
            cards[idx].column.label(),
            next_column.label()
        ));
    }

    let next_title = if let Some(val) = obj.get("title") {
        let s = val
            .as_str()
            .ok_or_else(|| "Field 'title' must be a string.".to_string())?
            .trim();
        if s.is_empty() {
            return Err("Field 'title' must not be empty.".to_string());
        }
        check_len("title", s, MAX_TITLE_CHARS)?;
        Some(s.to_string())
    } else {
        None
    };

    let next_description = if let Some(val) = obj.get("description") {
        match val {
            Value::Null => Some(String::new()),
            Value::String(s) => {
                check_len("description", s, MAX_DESC_CHARS)?;
                Some(s.trim().to_string())
            }
            _ => return Err("Field 'description' must be a string or null.".to_string()),
        }
    } else {
        None
    };

    let next_priority = if let Some(val) = obj.get("priority") {
        let s = val
            .as_str()
            .ok_or_else(|| "Field 'priority' must be a string.".to_string())?;
        Some(normalize_priority(s)?)
    } else {
        None
    };

    let next_assignee_node_id = opt_str_field(
        obj,
        &["assigneeNodeId", "assignee_node_id"],
        MAX_LABEL_CHARS,
        "assigneeNodeId",
    )?;
    if let Some(Some(ref nid)) = next_assignee_node_id {
        validate_org_assignee(db, Some(nid.as_str()))?;
    }
    let next_assignee_label = opt_str_field(
        obj,
        &["assigneeLabel", "assignee_label"],
        MAX_LABEL_CHARS,
        "assigneeLabel",
    )?;
    let next_org_task_id = opt_str_field(
        obj,
        &["orgTaskId", "org_task_id"],
        MAX_LABEL_CHARS,
        "orgTaskId",
    )?;

    let card = &mut cards[idx];
    if let Some(title) = next_title {
        card.title = title;
    }
    if let Some(description) = next_description {
        card.description = description;
    }
    if let Some(priority) = next_priority {
        card.priority = priority;
    }
    if let Some(v) = next_assignee_node_id {
        card.assignee_node_id = v;
    }
    if let Some(v) = next_assignee_label {
        card.assignee_label = v;
    }
    if let Some(v) = next_org_task_id {
        card.org_task_id = v;
    }
    card.column = next_column;
    card.depends_on = next_depends_on;
    card.updated_at = now_iso();

    let updated = card.clone();
    save_cards(db, &cards)?;
    Ok(updated)
}

pub fn move_card(
    db: &ZetoDb,
    card_id: &str,
    target_column: KanbanColumn,
) -> Result<KanbanCard, String> {
    let target_id = card_id.trim();
    if target_id.is_empty() {
        return Err("Card ID must not be empty.".to_string());
    }
    let _guard = KANBAN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cards = load_cards(db)?;
    let idx = cards
        .iter()
        .position(|c| c.id == target_id)
        .ok_or_else(|| format!("Kanban card '{target_id}' not found."))?;

    // Check dependencies first so callers always see dependency blockers cleanly.
    ensure_dependencies_done(&cards, target_id, &cards[idx].depends_on, target_column)?;

    let from = cards[idx].column;
    if !from.can_transition_to(target_column) {
        return Err(format!(
            "Invalid column transition from {} to {}.",
            from.label(),
            target_column.label()
        ));
    }

    cards[idx].column = target_column;
    cards[idx].updated_at = now_iso();
    let updated = cards[idx].clone();
    save_cards(db, &cards)?;
    Ok(updated)
}

pub fn delete_card(db: &ZetoDb, card_id: &str) -> Result<KanbanCard, String> {
    let target_id = card_id.trim();
    if target_id.is_empty() {
        return Err("Card ID must not be empty.".to_string());
    }
    let _guard = KANBAN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cards = load_cards(db)?;
    let idx = cards
        .iter()
        .position(|c| c.id == target_id)
        .ok_or_else(|| format!("Kanban card '{target_id}' not found."))?;

    let dependents: Vec<String> = cards
        .iter()
        .filter(|c| c.id != target_id && c.depends_on.iter().any(|d| d == target_id))
        .map(|c| c.title.clone())
        .collect();
    if !dependents.is_empty() {
        return Err(format!(
            "Cannot delete card '{target_id}' while other cards depend on it: {}.",
            dependents.join(", ")
        ));
    }

    let removed = cards.remove(idx);
    save_cards(db, &cards)?;
    Ok(removed)
}

fn json_ok(v: Value) -> Response {
    (StatusCode::OK, Json(v)).into_response()
}

fn json_err(status: StatusCode, code: &str, msg: impl Into<String>) -> Response {
    let cleaned = sanitize_error_message(&msg.into());
    (
        status,
        Json(json!({ "ok": false, "code": code, "error": cleaned })),
    )
        .into_response()
}

fn classify_err(msg: &str) -> (StatusCode, &'static str) {
    let lo = msg.to_ascii_lowercase();
    if lo.contains("not found") {
        (StatusCode::NOT_FOUND, "NOT_FOUND")
    } else if lo.contains("unfinished dependencies")
        || lo.contains("depend on it")
        || lo.contains("invalid column transition")
        || lo.contains("circular dependency")
        || lo.contains("reached the maximum")
    {
        (StatusCode::CONFLICT, "CONFLICT")
    } else {
        (StatusCode::BAD_REQUEST, "INVALID_INPUT")
    }
}

fn emit_kanban_event(tx: &broadcast::Sender<Value>, action: &str, card: &KanbanCard) {
    let _ = tx.send(json!({
        "type": "kanban_updated",
        "action": action,
        "card": card
    }));
}

pub(crate) async fn list_kanban_api(
    State(st): State<AppState>,
    Query(query): Query<KanbanListQuery>,
) -> Response {
    let column = match query.column.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => match KanbanColumn::parse(raw) {
            Ok(col) => Some(col),
            Err(e) => return json_err(StatusCode::BAD_REQUEST, "INVALID_INPUT", e),
        },
        None => None,
    };
    match list_cards(
        &st.db,
        column,
        query.assignee_node_id.as_deref(),
        query.priority.as_deref(),
    ) {
        Ok(cards) => json_ok(json!({
            "ok": true,
            "cards": cards,
            "maxCards": KANBAN_MAX_CARDS
        })),
        Err(e) => {
            let (status, code) = classify_err(&e);
            json_err(status, code, e)
        }
    }
}

pub(crate) async fn create_kanban_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    match create_card(&st.db, &body) {
        Ok(card) => {
            emit_kanban_event(&st.events_tx, "created", &card);
            json_ok(json!({ "ok": true, "card": card }))
        }
        Err(e) => {
            let (status, code) = classify_err(&e);
            json_err(status, code, e)
        }
    }
}

pub(crate) async fn patch_kanban_api(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    match update_card(&st.db, &id, &body) {
        Ok(card) => {
            emit_kanban_event(&st.events_tx, "updated", &card);
            json_ok(json!({ "ok": true, "card": card }))
        }
        Err(e) => {
            let (status, code) = classify_err(&e);
            json_err(status, code, e)
        }
    }
}

pub(crate) async fn move_kanban_api(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let raw_col = body
        .get("column")
        .or_else(|| body.get("targetColumn"))
        .or_else(|| body.get("target_column"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let target = match KanbanColumn::parse(raw_col) {
        Ok(col) => col,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, "INVALID_INPUT", e),
    };
    match move_card(&st.db, &id, target) {
        Ok(card) => {
            emit_kanban_event(&st.events_tx, "moved", &card);
            json_ok(json!({ "ok": true, "card": card }))
        }
        Err(e) => {
            let (status, code) = classify_err(&e);
            json_err(status, code, e)
        }
    }
}

pub(crate) async fn delete_kanban_api(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    match delete_card(&st.db, &id) {
        Ok(card) => {
            emit_kanban_event(&st.events_tx, "deleted", &card);
            json_ok(json!({ "ok": true, "deletedId": card.id }))
        }
        Err(e) => {
            let (status, code) = classify_err(&e);
            json_err(status, code, e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_db() -> (ZetoDb, std::path::PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("zeto-kanban-test-{}", uuid::Uuid::new_v4().simple()));
        let _ = std::fs::create_dir_all(&dir);
        let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");
        (db, dir)
    }

    #[test]
    fn crud_and_filters_work() {
        let (db, dir) = setup_db();
        let created = create_card(
            &db,
            &json!({
                "title": "Ship board view",
                "description": "Wire six columns with filters.",
                "column": "backlog",
                "priority": "high",
                "assigneeNodeId": "worker-1",
                "assigneeLabel": "Pat (Frontend)",
                "createdBy": "ceo"
            }),
        )
        .unwrap();
        assert_eq!(created.column, KanbanColumn::Backlog);
        assert_eq!(created.priority, "high");
        assert_eq!(created.assignee_node_id.as_deref(), Some("worker-1"));

        let listed = list_cards(&db, Some(KanbanColumn::Backlog), Some("worker-1"), Some("high")).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(list_cards(&db, Some(KanbanColumn::Done), None, None).unwrap().is_empty());

        let updated = update_card(
            &db,
            &created.id,
            &json!({ "title": "Ship polished board", "priority": "critical" }),
        )
        .unwrap();
        assert_eq!(updated.title, "Ship polished board");
        assert_eq!(updated.priority, "critical");

        let moved = move_card(&db, &created.id, KanbanColumn::Todo).unwrap();
        assert_eq!(moved.column, KanbanColumn::Todo);
        let moved = move_card(&db, &created.id, KanbanColumn::InProgress).unwrap();
        assert_eq!(moved.column, KanbanColumn::InProgress);
        let moved = move_card(&db, &created.id, KanbanColumn::Review).unwrap();
        assert_eq!(moved.column, KanbanColumn::Review);
        let moved = move_card(&db, &created.id, KanbanColumn::Done).unwrap();
        assert_eq!(moved.column, KanbanColumn::Done);

        let deleted = delete_card(&db, &created.id).unwrap();
        assert_eq!(deleted.id, created.id);
        assert!(list_cards(&db, None, None, None).unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enforces_dependency_gates_and_prevents_bypasses() {
        let (db, dir) = setup_db();
        let dep = create_card(
            &db,
            &json!({ "title": "Design schema", "column": "todo", "priority": "high" }),
        )
        .unwrap();

        // Cannot create card directly in InProgress with unfinished dependency.
        let err = create_card(
            &db,
            &json!({
                "title": "Build UI",
                "column": "in_progress",
                "dependsOn": [dep.id]
            }),
        )
        .unwrap_err();
        assert!(err.contains("unfinished dependencies"));

        let child = create_card(
            &db,
            &json!({
                "title": "Build UI",
                "column": "todo",
                "dependsOn": [dep.id]
            }),
        )
        .unwrap();

        // Move blocked into InProgress, Review, and Done.
        for col in [KanbanColumn::InProgress, KanbanColumn::Review, KanbanColumn::Done] {
            let err = move_card(&db, &child.id, col).unwrap_err();
            assert!(err.contains("unfinished dependencies"), "expected dep block for {col:?}: {err}");
        }

        // Patching column directly also cannot bypass dependency gate.
        let err = update_card(&db, &child.id, &json!({ "column": "in_progress" })).unwrap_err();
        assert!(err.contains("unfinished dependencies"));

        // Circular dependency rejected.
        let err = update_card(&db, &dep.id, &json!({ "dependsOn": [child.id] })).unwrap_err();
        assert!(err.contains("Circular dependency"));

        // Deleting an active dependency is blocked so dependents cannot bypass the gate.
        let err = delete_card(&db, &dep.id).unwrap_err();
        assert!(err.contains("depend on it"));

        // Once dependency reaches Done, child can progress strictly.
        move_card(&db, &dep.id, KanbanColumn::InProgress).unwrap();
        move_card(&db, &dep.id, KanbanColumn::Done).unwrap();

        // Skipping Todo -> Done directly is still rejected by transition rules.
        let err = move_card(&db, &child.id, KanbanColumn::Done).unwrap_err();
        assert!(err.contains("Invalid column transition"));

        let moved = move_card(&db, &child.id, KanbanColumn::InProgress).unwrap();
        assert_eq!(moved.column, KanbanColumn::InProgress);

        // Cannot attach a new unfinished dependency to an InProgress card.
        let extra = create_card(&db, &json!({ "title": "Security check", "column": "todo" })).unwrap();
        let err = update_card(&db, &child.id, &json!({ "dependsOn": [dep.id, extra.id] })).unwrap_err();
        assert!(err.contains("unfinished dependencies"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enforces_max_card_bound_and_strict_parse() {
        let (db, dir) = setup_db();
        assert_eq!(KanbanColumn::parse("in-progress").unwrap(), KanbanColumn::InProgress);
        assert!(KanbanColumn::parse("unknown").is_err());

        let mut cards = Vec::with_capacity(KANBAN_MAX_CARDS);
        let now = now_iso();
        for i in 0..KANBAN_MAX_CARDS {
            cards.push(KanbanCard {
                id: format!("kb-{i}"),
                title: format!("Item {i}"),
                description: String::new(),
                column: KanbanColumn::Backlog,
                priority: "low".to_string(),
                assignee_node_id: None,
                assignee_label: None,
                created_by: "test".to_string(),
                depends_on: Vec::new(),
                org_task_id: None,
                created_at: now.clone(),
                updated_at: now.clone(),
            });
        }
        save_cards(&db, &cards).unwrap();
        let err = create_card(&db, &json!({ "title": "Overflow card" })).unwrap_err();
        assert!(err.contains("maximum"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
