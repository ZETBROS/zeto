use super::memory_fmt::{merge_sub_agents_into_messages, sanitize_memory_sharing};
use super::{err_json, ok_json, AppState};
use crate::db::{default_home_dir, now_date_label, now_local_stamp, now_time_label, ZetoDb};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};

pub(super) const ORG_KV_KEY: &str = "my_org_v1";
pub(super) const ORG_CEO_CHAT_ID_KV_KEY: &str = "org_ceo_chat_id_v1";
const ORG_MAX_NODES: usize = 200;
const ORG_MAX_DEPTH: usize = 8;
const ORG_MAX_FIELD_CHARS: usize = 2000;
const ORG_MAX_TASK_CHARS: usize = 4000;

const VALID_TIERS: &[&str] = &["executive", "manager", "specialist", "worker", "reviewer"];
const VALID_PERMISSIONS: &[&str] = &["sandbox", "standard"];

fn check_string_field<'a>(
    obj: &'a serde_json::Map<String, Value>,
    field: &str,
    index: usize,
    required_non_empty: bool,
) -> Result<&'a str, String> {
    let val = match obj.get(field) {
        Some(Value::String(s)) => s.as_str(),
        Some(_) => {
            return Err(format!("Node at index {index}: field '{field}' must be a string."));
        }
        None => {
            return Err(format!("Node at index {index}: missing required string field '{field}'."));
        }
    };
    if val.chars().count() > ORG_MAX_FIELD_CHARS {
        return Err(format!(
            "Node at index {index}: field '{field}' exceeds max length of {ORG_MAX_FIELD_CHARS} characters."
        ));
    }
    if required_non_empty && val.trim().is_empty() {
        return Err(format!("Node at index {index}: field '{field}' must not be empty."));
    }
    Ok(val)
}

pub(crate) fn validate_org_nodes(raw_nodes: &Value) -> Result<Vec<Value>, String> {
    let arr = raw_nodes
        .as_array()
        .ok_or_else(|| "Field 'nodes' must be an array.".to_string())?;
    if arr.is_empty() {
        return Err("Organization must contain at least one node.".to_string());
    }
    if arr.len() > ORG_MAX_NODES {
        return Err(format!(
            "Organization exceeds maximum of {ORG_MAX_NODES} nodes (got {}).",
            arr.len()
        ));
    }

    let mut seen_ids: HashSet<String> = HashSet::with_capacity(arr.len());
    let mut parents: HashMap<String, Option<String>> = HashMap::with_capacity(arr.len());
    let mut children: HashMap<String, Vec<String>> = HashMap::new();
    let mut roots: Vec<String> = Vec::new();
    let mut normalized: Vec<Value> = Vec::with_capacity(arr.len());

    for (idx, item) in arr.iter().enumerate() {
        let obj = item
            .as_object()
            .ok_or_else(|| format!("Node at index {idx} must be an object."))?;

        let id = check_string_field(obj, "id", idx, true)?.trim().to_string();
        if !seen_ids.insert(id.clone()) {
            return Err(format!("Duplicate node id '{id}'."));
        }

        let parent_id = match obj.get("parentId") {
            Some(Value::Null) | None => None,
            Some(Value::String(s)) => {
                if s.chars().count() > ORG_MAX_FIELD_CHARS {
                    return Err(format!(
                        "Node '{id}': field 'parentId' exceeds max length of {ORG_MAX_FIELD_CHARS} characters."
                    ));
                }
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    return Err(format!(
                        "Node '{id}': field 'parentId' must be null or a non-empty string."
                    ));
                }
                if trimmed == id {
                    return Err(format!("Node '{id}' cannot be its own parent."));
                }
                Some(trimmed.to_string())
            }
            Some(_) => {
                return Err(format!(
                    "Node '{id}': field 'parentId' must be a string or null."
                ));
            }
        };

        let title = check_string_field(obj, "title", idx, false)?;
        let employee_name = match obj.get("employeeName") {
            Some(Value::String(s)) => {
                if s.chars().count() > ORG_MAX_FIELD_CHARS {
                    return Err(format!(
                        "Node '{id}': field 'employeeName' exceeds max length of {ORG_MAX_FIELD_CHARS} characters."
                    ));
                }
                s.as_str()
            }
            Some(Value::Null) | None => "",
            Some(_) => {
                return Err(format!("Node '{id}': field 'employeeName' must be a string."));
            }
        };
        let role = check_string_field(obj, "role", idx, false)?;
        let tier = check_string_field(obj, "tier", idx, true)?.trim();
        if !VALID_TIERS.contains(&tier) {
            return Err(format!(
                "Node '{id}': invalid tier '{tier}'. Expected one of: {}.",
                VALID_TIERS.join(", ")
            ));
        }
        let model_id = check_string_field(obj, "modelId", idx, false)?;
        let reasoning = check_string_field(obj, "reasoning", idx, false)?;
        let responsibilities = check_string_field(obj, "responsibilities", idx, false)?;
        let permission_level = check_string_field(obj, "permissionLevel", idx, true)?.trim();
        if !VALID_PERMISSIONS.contains(&permission_level) {
            return Err(format!(
                "Node '{id}': invalid permissionLevel '{permission_level}'. My Org only allows: {}.",
                VALID_PERMISSIONS.join(", ")
            ));
        }
        let plugin_mcp_ids = super::org_plugins_mcp::sanitize_plugin_mcp_id_list(obj.get("pluginMcpIds"))?;

        if parent_id.is_none() {
            roots.push(id.clone());
        } else if let Some(ref pid) = parent_id {
            children.entry(pid.clone()).or_default().push(id.clone());
        }
        parents.insert(id.clone(), parent_id.clone());

        normalized.push(json!({
            "id": id,
            "parentId": parent_id,
            "employeeName": employee_name,
            "title": title,
            "role": role,
            "tier": tier,
            "modelId": model_id,
            "reasoning": reasoning,
            "responsibilities": responsibilities,
            "permissionLevel": permission_level,
            "pluginMcpIds": plugin_mcp_ids,
        }));
    }

    // Verify every non-null parentId references an existing node id.
    for (id, pid_opt) in &parents {
        if let Some(pid) = pid_opt {
            if !seen_ids.contains(pid) {
                return Err(format!("Node '{id}' references missing parentId '{pid}'."));
            }
        }
    }

    if roots.is_empty() {
        return Err("Organization must have exactly one root node (parentId: null); found 0 (possible cycle).".to_string());
    }
    if roots.len() > 1 {
        return Err(format!(
            "Organization must have exactly one root node (parentId: null); found {}.",
            roots.len()
        ));
    }

    // BFS from single root catches cycles and enforces max tree depth.
    let root_id = &roots[0];
    let mut visited: HashSet<String> = HashSet::with_capacity(normalized.len());
    let mut queue: VecDeque<(String, usize)> = VecDeque::new();
    visited.insert(root_id.clone());
    queue.push_back((root_id.clone(), 0));

    while let Some((cur_id, depth)) = queue.pop_front() {
        if depth > ORG_MAX_DEPTH {
            return Err(format!(
                "Node '{cur_id}' exceeds maximum tree depth of {ORG_MAX_DEPTH}."
            ));
        }
        if let Some(kids) = children.get(&cur_id) {
            for kid in kids {
                if !visited.insert(kid.clone()) {
                    return Err(format!("Cycle detected involving node '{kid}'."));
                }
                queue.push_back((kid.clone(), depth + 1));
            }
        }
    }

    if visited.len() != normalized.len() {
        return Err("Cycle or unreachable disconnected nodes detected in organization tree.".to_string());
    }

    Ok(normalized)
}

fn broadcast_chats_updated(db: &ZetoDb, events_tx: &tokio::sync::broadcast::Sender<Value>) {
    if let Ok(chats) = db.list_chats_summary() {
        let _ = events_tx.send(json!({
            "type": "chats_updated",
            "chats": chats
        }));
    }
}

fn find_canonical_ceo_chat_id(db: &ZetoDb) -> Option<String> {
    if let Ok(Some(Value::String(id))) = db.get_kv(ORG_CEO_CHAT_ID_KV_KEY) {
        let trimmed = id.trim();
        if !trimmed.is_empty() {
            if let Ok(Some(c)) = db.get_chat(trimmed) {
                if c.get("archived").and_then(|v| v.as_bool()) != Some(true) {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    let chats = db.list_chats().ok()?;
    for c in chats {
        if c.get("archived").and_then(|v| v.as_bool()) == Some(true) {
            continue;
        }
        if !super::org_governance::is_org_chat_record(&c) {
            continue;
        }
        let cid = c.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
        if cid.is_empty() || super::org_governance::is_non_ceo_org_chat(cid, &c) {
            continue;
        }
        let _ = db.set_kv(ORG_CEO_CHAT_ID_KV_KEY, &json!(cid));
        return Some(cid.to_string());
    }
    None
}

fn clamp_legacy_org_nodes_permissions(nodes: &mut [Value]) {
    for n in nodes.iter_mut() {
        if let Some(obj) = n.as_object_mut() {
            let cur = obj
                .get("permissionLevel")
                .and_then(|v| v.as_str())
                .unwrap_or("standard");
            let clamped = super::org_settings::clamp_org_permission(cur);
            if clamped != cur {
                obj.insert("permissionLevel".into(), json!(clamped));
            }
        }
    }
}

#[cfg(test)]
fn truncate_task_title(task: &str, max_chars: usize) -> String {
    let single_line = task.split_whitespace().collect::<Vec<_>>().join(" ");
    let truncated: String = single_line.chars().take(max_chars).collect();
    if truncated.is_empty() {
        "Org · Brief".to_string()
    } else {
        format!("Org · {truncated}")
    }
}

fn format_roster_lines(nodes: &[Value]) -> String {
    let mut titles: HashMap<&str, &str> = HashMap::with_capacity(nodes.len());
    for node in nodes {
        if let (Some(id), Some(title)) = (
            node.get("id").and_then(|v| v.as_str()),
            node.get("title").and_then(|v| v.as_str()),
        ) {
            titles.insert(id, if title.trim().is_empty() { id } else { title.trim() });
        }
    }

    let mut lines: Vec<String> = Vec::with_capacity(nodes.len());
    for node in nodes {
        let title = node
            .get("title")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Untitled");
        let tier = node
            .get("tier")
            .and_then(|v| v.as_str())
            .unwrap_or("worker");
        let role = node
            .get("role")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("General");
        let reports_to = match node.get("parentId").and_then(|v| v.as_str()) {
            Some(pid) => titles.get(pid).copied().unwrap_or(pid),
            None => "You",
        };
        let model = node
            .get("modelId")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("default");
        let reasoning = node
            .get("reasoning")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("default");
        let perm = node
            .get("permissionLevel")
            .and_then(|v| v.as_str())
            .unwrap_or("standard");
        let resp = node
            .get("responsibilities")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Unassigned");

        let emp_name = node
            .get("employeeName")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        let emp_tag = if emp_name.is_empty() {
            String::new()
        } else {
            format!(" ({emp_name})")
        };

        let pm_ids: Vec<&str> = node
            .get("pluginMcpIds")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str()).collect())
            .unwrap_or_default();
        let pm_tag = if pm_ids.is_empty() {
            "none".to_string()
        } else {
            pm_ids.join(", ")
        };

        lines.push(format!(
            "- {title}{emp_tag} [{tier}] — {role} | reports to: {reports_to} | model: {model} ({reasoning}) | access: {perm} | plugins/MCP: [{pm_tag}] | responsibilities: {resp}"
        ));
    }
    lines.join("\n")
}

fn build_ceo_system_context(
    nodes: &[Value],
    included_items: &[Value],
    allow_sub_agents: bool,
    extra_instructions: &str,
) -> String {
    let roster = format_roster_lines(nodes);
    let access_section = if included_items.is_empty() {
        "Included Org Plugins / MCP: none (user has not enabled any plugins or MCP servers for My Org yet).".to_string()
    } else {
        let items: Vec<String> = included_items
            .iter()
            .filter_map(|c| {
                let id = c.get("id").and_then(|v| v.as_str())?;
                let name = c.get("name").and_then(|v| v.as_str()).unwrap_or(id);
                let kind = c.get("itemKind").and_then(|v| v.as_str()).unwrap_or("plugin");
                Some(format!("- {name} (`{id}`, {kind})"))
            })
            .collect();
        format!("Included Org Plugins / MCP (held by CEO):\n{}", items.join("\n"))
    };
    let mut ctx = format!(
        "Organization Roster:\n{roster}\n\n\
{access_section}\n\n\
Executive Mandate:\n\
- Pillars: Monitor Law/Legal, Competitors, Marketing, Progress, Revenue, and Profit.\n\
- Approvals: Submit `org_propose_action` and ask You in chat before recruiting, firing, swapping employees, payments, rules changes, promos, or marketing actions. For recruits or swaps, call `list_available_models` first and populate all required `payload.node` fields plus top-level `estimated_cost`.\n\
- Finance: Read P&L/revenue with `org_get_finance`; route ledger writes (`org_record_finance`) to the Accountant / Finance role."
    );
    if !extra_instructions.trim().is_empty() {
        ctx.push_str("\n\n[Standing Instructions]\n");
        ctx.push_str(extra_instructions.trim());
    }
    let _ = allow_sub_agents;
    ctx
}

#[cfg(test)]
fn build_ceo_brief_prompt(nodes: &[Value], task: &str) -> String {
    let mut ctx = build_ceo_system_context(nodes, &[], true, "");
    ctx.push_str("\n\nOperator's Objective:\n");
    ctx.push_str(task.trim());
    ctx
}

pub(super) async fn get_org_api(State(st): State<AppState>) -> Response {
    match st.db.get_kv(ORG_KV_KEY) {
        Ok(Some(Value::Array(mut nodes))) => {
            clamp_legacy_org_nodes_permissions(&mut nodes);
            ok_json(json!({ "ok": true, "nodes": nodes }))
        }
        Ok(Some(nodes)) => ok_json(json!({ "ok": true, "nodes": nodes })),
        Ok(None) => ok_json(json!({ "ok": true, "nodes": Value::Null })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn get_ceo_chat_api(State(st): State<AppState>) -> Response {
    let Some(chat_id) = find_canonical_ceo_chat_id(&st.db) else {
        return ok_json(json!({ "ok": true, "chatId": Value::Null, "chat": Value::Null }));
    };
    let chat = st.db.get_chat(&chat_id).ok().flatten().unwrap_or(Value::Null);
    ok_json(json!({ "ok": true, "chatId": chat_id, "chat": chat }))
}

pub(super) async fn put_org_api(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let Some(raw_nodes) = body.get("nodes") else {
        return err_json(
            StatusCode::BAD_REQUEST,
            "INVALID_ORG",
            "Request body must include a 'nodes' array.",
        );
    };
    let mut nodes = match validate_org_nodes(raw_nodes) {
        Ok(n) => n,
        Err(err) => return err_json(StatusCode::BAD_REQUEST, "INVALID_ORG", err),
    };
    let _guard = super::org_governance::org_state_lock().lock().await;
    let included = super::org_plugins_mcp::load_included_plugin_mcp_ids(&st.db);
    super::org_plugins_mcp::enforce_org_plugin_mcp_hierarchy(&mut nodes, &included);
    let val = Value::Array(nodes.clone());
    match st.db.set_kv(ORG_KV_KEY, &val) {
        Ok(()) => {
            let _ = super::org_workspace::sync_org_workspace_layout(&st.db);
            ok_json(json!({ "ok": true, "nodes": val }))
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn brief_ceo_api(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let task = body
        .get("task")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if task.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY_TASK", "Task cannot be empty.");
    }
    if task.chars().count() > ORG_MAX_TASK_CHARS {
        return err_json(
            StatusCode::BAD_REQUEST,
            "TASK_TOO_LONG",
            format!("Task exceeds maximum length of {ORG_MAX_TASK_CHARS} characters."),
        );
    }

    let nodes: Vec<Value> = match st.db.get_kv(ORG_KV_KEY) {
        Ok(Some(Value::Array(arr))) if !arr.is_empty() => arr,
        Ok(_) => vec![json!({
            "id": "ceo",
            "parentId": null,
            "employeeName": "",
            "title": "CEO",
            "role": "Chief Executive Officer",
            "tier": "executive",
            "modelId": "",
            "reasoning": "",
            "responsibilities": "Lead and execute operator objectives.",
            "permissionLevel": "standard"
        })],
        Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    };

    let ceo = nodes
        .iter()
        .find(|n| n.get("parentId").map(|v| v.is_null()).unwrap_or(false))
        .unwrap_or(&nodes[0]);

    let ceo_model = ceo
        .get("modelId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let ceo_reasoning = ceo
        .get("reasoning")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| "high".to_string());
    let org_cfg = super::org_settings::load_org_settings(&st.db);
    let ceo_perm = super::org_settings::clamp_org_permission(&org_cfg.default_permission_level).to_string();
    let max_sub_agents = org_cfg.effective_max_sub_agents();
    let compact_size_tokens = org_cfg.compact_size_tokens;
    let org_character = org_cfg.default_character.clone();
    let included_ids = super::org_plugins_mcp::load_included_plugin_mcp_ids(&st.db);
    let included_set: HashSet<&str> = included_ids.iter().map(|s| s.as_str()).collect();
    let included_meta: Vec<Value> = super::org_plugins_mcp::list_available_plugins_mcp(&st.db)
        .into_iter()
        .filter(|c| {
            c.get("id")
                .and_then(|v| v.as_str())
                .map(|id| included_set.contains(id))
                .unwrap_or(false)
        })
        .collect();
    let mut nodes_with_access = nodes.clone();
    clamp_legacy_org_nodes_permissions(&mut nodes_with_access);
    super::org_plugins_mcp::enforce_org_plugin_mcp_hierarchy(&mut nodes_with_access, &included_ids);
    let sys_prompt = build_ceo_system_context(
        &nodes_with_access,
        &included_meta,
        org_cfg.allow_sub_agents,
        &org_cfg.default_system_prompt,
    );
    let ws = if let Ok(Some(root)) = super::org_workspace::sync_org_workspace_layout(&st.db) {
        root.to_string_lossy().to_string()
    } else if org_cfg.default_workspace_path.trim().is_empty() {
        default_home_dir()
    } else {
        org_cfg.default_workspace_path.trim().to_string()
    };
    let ws_name = if !org_cfg.default_workspace_name.trim().is_empty() {
        org_cfg.default_workspace_name.trim().to_string()
    } else {
        std::path::Path::new(&ws)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Workspace")
            .to_string()
    };

    let sanitized_ms = sanitize_memory_sharing(
        org_cfg.default_memory_profile,
        org_cfg.default_memory_preference,
        false,
        None,
    );
    let share_profile = sanitized_ms
        .get("profile")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let share_pref = sanitized_ms
        .get("preference")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let initial_memories = st
        .db
        .build_initial_chat_memory_snapshot(share_profile, share_pref, None, false);

    // Keep the visible user bubble clean (just the operator's message); org roster & mandate live in systemPrompt.
    let user_msg = json!({
        "id": format!("msg-u-{}", uuid::Uuid::new_v4().simple()),
        "role": "user",
        "text": task,
        "timestamp": now_time_label(),
        "sentAt": now_local_stamp()
    });

    // Always reuse the single canonical CEO chat (sliding context via compactSizeTokens, no chat name).
    let existing_id = find_canonical_ceo_chat_id(&st.db);
    let (chat_id, history_msgs, mut chat) = if let Some(cid) = existing_id {
        let mut cur = st
            .db
            .get_chat(&cid)
            .ok()
            .flatten()
            .unwrap_or_else(|| json!({ "id": cid, "messages": [] }));
        let history = cur
            .get("messages")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let mut msgs = history.clone();
        msgs.push(user_msg);
        if let Some(cm) = cur.as_object_mut() {
            cm.insert("title".into(), json!(""));
            cm.insert("isOrgChat".into(), json!(true));
            cm.insert("orgRole".into(), json!("ceo"));
            cm.insert("orgNodeId".into(), json!(ceo.get("id").and_then(|v| v.as_str()).unwrap_or("ceo")));
            cm.insert("permissionLevel".into(), json!(ceo_perm));
            cm.insert("modelId".into(), json!(ceo_model));
            cm.insert("reasoningEffort".into(), json!(ceo_reasoning));
            cm.insert("maxSubAgents".into(), json!(max_sub_agents));
            cm.insert("compactSizeTokens".into(), json!(compact_size_tokens));
            cm.insert("agentCharacter".into(), json!(org_character));
            cm.insert("systemPrompt".into(), json!(sys_prompt));
            cm.insert("status".into(), json!("running"));
            cm.insert("messages".into(), json!(msgs));
            cm.insert("lastUsedAt".into(), json!(format!("{} · {}", now_date_label(), now_time_label())));
        }
        (cid, history, cur)
    } else {
        let cid = format!("chat-{}", uuid::Uuid::new_v4().simple());
        let created = json!({
            "id": cid,
            "title": "",
            "isOrgChat": true,
            "orgRole": "ceo",
            "orgNodeId": ceo.get("id").and_then(|v| v.as_str()).unwrap_or("ceo"),
            "groupieId": Value::Null,
            "workspacePath": ws,
            "workspaceName": ws_name,
            "executionEnv": "local",
            "gitBranch": "main",
            "permissionLevel": ceo_perm,
            "modelId": ceo_model,
            "reasoningEffort": ceo_reasoning,
            "mode": "task",
            "maxSubAgents": max_sub_agents,
            "compactSizeTokens": compact_size_tokens,
            "agentCharacter": org_character,
            "status": "running",
            "archived": false,
            "memorySharing": sanitized_ms,
            "memories": initial_memories,
            "memoriesInitialized": true,
            "messages": [user_msg],
            "systemPrompt": sys_prompt,
            "lastUsedAt": format!("{} · {}", now_date_label(), now_time_label()),
        });
        (cid, Vec::new(), created)
    };
    let _ = &mut chat;
    let _ = st.db.set_kv(ORG_CEO_CHAT_ID_KV_KEY, &json!(chat_id));

    if let Err(e) = st.db.upsert_chat(&chat) {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e);
    }

    broadcast_chats_updated(&st.db, &st.events_tx);

    let cid = chat_id.clone();
    let st_bg = st.clone();
    let brief_text = task.clone();
    st.llm.begin_active_turn_with_config(
        &cid,
        &brief_text,
        max_sub_agents,
        compact_size_tokens,
        &org_character,
        Vec::new(),
    );

    tokio::spawn(async move {
        struct OrgTurnGuard {
            llm: crate::llm::LlmService,
            db: ZetoDb,
            events_tx: tokio::sync::broadcast::Sender<Value>,
            chat_id: String,
            finished: bool,
        }
        impl Drop for OrgTurnGuard {
            fn drop(&mut self) {
                if !self.finished {
                    self.llm.finish_active_turn_with(&self.chat_id, |_, _, _, _| {});
                    if let Ok(Some(mut c)) = self.db.get_chat(&self.chat_id) {
                        if let Some(cm) = c.as_object_mut() {
                            cm.insert("status".into(), json!("idle"));
                        }
                        let _ = self.db.upsert_chat(&c);
                    }
                    broadcast_chats_updated(&self.db, &self.events_tx);
                }
            }
        }

        let mut guard = OrgTurnGuard {
            llm: st_bg.llm.clone(),
            db: st_bg.db.clone(),
            events_tx: st_bg.events_tx.clone(),
            chat_id: cid.clone(),
            finished: false,
        };

        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<(String, Value)>();
        let outcome = st_bg
            .llm
            .run_turn_stream(
                &cid,
                None,
                &ceo_model,
                Some(ceo_reasoning.as_str()),
                &sys_prompt,
                &history_msgs,
                &brief_text,
                &[],
                Some(&ws),
                &ceo_perm,
                "task",
                false,
                tx,
            )
            .await;

        match outcome {
            Ok((reply, thinking, used_model, steps, _gen_title, metrics)) => {
                guard.finished = true;
                let prior_ids: HashSet<String> = HashSet::new();
                st_bg.llm.finish_active_turn_with(&cid, |btw_entries, user_questions, sub_agents, _| {
                    if let Ok(Some(mut latest)) = st_bg.db.get_chat(&cid) {
                        let mut msgs = latest
                            .get("messages")
                            .and_then(|v| v.as_array())
                            .cloned()
                            .unwrap_or_default();
                        let mut ai_msg = json!({
                            "id": format!("msg-a-{}", uuid::Uuid::new_v4().simple()),
                            "role": "assistant",
                            "text": reply,
                            "thoughtSummary": if thinking.trim().is_empty() { Value::Null } else { json!(thinking) },
                            "thinkingDurationMs": metrics.thinking_duration_ms,
                            "answerDurationMs": metrics.answer_duration_ms,
                            "thinkingTokens": metrics.thinking_tokens,
                            "answerTokens": metrics.answer_tokens,
                            "steps": if steps.is_empty() { Value::Null } else { json!(steps) },
                            "modelId": used_model,
                            "timestamp": now_time_label(),
                            "sentAt": now_local_stamp()
                        });
                        if !btw_entries.is_empty() {
                            if let Some(am) = ai_msg.as_object_mut() {
                                am.insert("btwEntries".into(), json!(btw_entries));
                            }
                        }
                        if !user_questions.is_empty() {
                            if let Some(am) = ai_msg.as_object_mut() {
                                am.insert("userQuestions".into(), json!(user_questions));
                            }
                        }
                        merge_sub_agents_into_messages(&mut msgs, &mut ai_msg, sub_agents, &prior_ids);
                        msgs.push(ai_msg);
                        if let Some(cm) = latest.as_object_mut() {
                            cm.insert("modelId".into(), json!(used_model));
                            cm.insert("messages".into(), json!(msgs));
                            cm.insert("status".into(), json!("idle"));
                            cm.insert(
                                "lastUsedAt".into(),
                                json!(format!("{} · {}", now_date_label(), now_time_label())),
                            );
                        }
                        let _ = st_bg.db.upsert_chat(&latest);
                    }
                });
                broadcast_chats_updated(&st_bg.db, &st_bg.events_tx);
            }
            Err(err_msg) => {
                guard.finished = true;
                st_bg.llm.finish_active_turn_with(&cid, |_, _, _, _| {});
                if let Ok(Some(mut latest)) = st_bg.db.get_chat(&cid) {
                    let mut msgs = latest
                        .get("messages")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();
                    msgs.push(json!({
                        "id": format!("msg-err-{}", uuid::Uuid::new_v4().simple()),
                        "role": "head-agent",
                        "author": "Zeto",
                        "text": err_msg,
                        "isError": true,
                        "timestamp": now_time_label(),
                        "sentAt": now_local_stamp()
                    }));
                    if let Some(cm) = latest.as_object_mut() {
                        cm.insert("messages".into(), json!(msgs));
                        cm.insert("status".into(), json!("idle"));
                        cm.insert(
                            "lastUsedAt".into(),
                            json!(format!("{} · {}", now_date_label(), now_time_label())),
                        );
                    }
                    let _ = st_bg.db.upsert_chat(&latest);
                }
                broadcast_chats_updated(&st_bg.db, &st_bg.events_tx);
            }
        }
    });

    ok_json(json!({ "ok": true, "chatId": chat_id }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_node(id: &str, parent_id: Option<&str>, tier: &str, perm: &str) -> Value {
        json!({
            "id": id,
            "parentId": parent_id,
            "title": format!("Title {id}"),
            "role": "Role",
            "tier": tier,
            "modelId": "test-model-a",
            "reasoning": "high",
            "responsibilities": "Own tasks",
            "permissionLevel": perm
        })
    }

    #[test]
    fn validates_valid_org_and_depth_8() {
        let mut nodes = vec![mk_node("n0", None, "executive", "standard")];
        for d in 1..=8 {
            let parent = format!("n{}", d - 1);
            let cur = format!("n{d}");
            nodes.push(mk_node(&cur, Some(&parent), "worker", "sandbox"));
        }
        let res = validate_org_nodes(&Value::Array(nodes));
        assert!(res.is_ok(), "depth 8 should be valid: {res:?}");
        assert_eq!(res.expect("ok").len(), 9);
    }

    #[test]
    fn rejects_empty_nodes() {
        let err = validate_org_nodes(&json!([])).expect_err("empty should fail");
        assert!(err.contains("at least one"));
    }

    #[test]
    fn rejects_more_than_200_nodes() {
        let mut nodes = vec![mk_node("ceo", None, "executive", "standard")];
        for i in 1..=200 {
            nodes.push(mk_node(&format!("w{i}"), Some("ceo"), "worker", "standard"));
        }
        let err = validate_org_nodes(&Value::Array(nodes)).expect_err("201 nodes should fail");
        assert!(err.contains("200"));
    }

    #[test]
    fn rejects_duplicate_ids() {
        let nodes = json!([
            mk_node("ceo", None, "executive", "standard"),
            mk_node("ceo", Some("ceo"), "worker", "standard"),
        ]);
        let err = validate_org_nodes(&nodes).expect_err("duplicate id should fail");
        assert!(err.contains("Duplicate"));
    }

    #[test]
    fn rejects_missing_parent() {
        let nodes = json!([
            mk_node("ceo", None, "executive", "standard"),
            mk_node("w1", Some("ghost"), "worker", "standard"),
        ]);
        let err = validate_org_nodes(&nodes).expect_err("missing parent should fail");
        assert!(err.contains("missing parentId"));
    }

    #[test]
    fn rejects_self_parent() {
        let nodes = json!([mk_node("ceo", Some("ceo"), "executive", "standard")]);
        let err = validate_org_nodes(&nodes).expect_err("self parent should fail");
        assert!(err.contains("own parent"));
    }

    #[test]
    fn rejects_multiple_roots() {
        let nodes = json!([
            mk_node("ceo1", None, "executive", "standard"),
            mk_node("ceo2", None, "executive", "standard"),
        ]);
        let err = validate_org_nodes(&nodes).expect_err("two roots should fail");
        assert!(err.contains("found 2"));
    }

    #[test]
    fn rejects_cycle_without_root() {
        let nodes = json!([
            mk_node("a", Some("b"), "manager", "standard"),
            mk_node("b", Some("a"), "worker", "standard"),
        ]);
        let err = validate_org_nodes(&nodes).expect_err("cycle should fail");
        assert!(err.contains("found 0"));
    }

    #[test]
    fn rejects_disconnected_cycle_with_valid_root() {
        let nodes = json!([
            mk_node("ceo", None, "executive", "standard"),
            mk_node("a", Some("b"), "manager", "standard"),
            mk_node("b", Some("a"), "worker", "standard"),
        ]);
        let err = validate_org_nodes(&nodes).expect_err("disconnected cycle should fail");
        assert!(err.contains("Cycle") || err.contains("disconnected"));
    }

    #[test]
    fn rejects_depth_over_8() {
        let mut nodes = vec![mk_node("n0", None, "executive", "standard")];
        for d in 1..=9 {
            let parent = format!("n{}", d - 1);
            let cur = format!("n{d}");
            nodes.push(mk_node(&cur, Some(&parent), "worker", "standard"));
        }
        let err = validate_org_nodes(&Value::Array(nodes)).expect_err("depth 9 should fail");
        assert!(err.contains("depth"));
    }

    #[test]
    fn rejects_overly_long_string() {
        let mut node = mk_node("ceo", None, "executive", "standard");
        node["responsibilities"] = json!("x".repeat(2001));
        let err = validate_org_nodes(&json!([node])).expect_err("long string should fail");
        assert!(err.contains("2000"));
    }

    #[test]
    fn rejects_invalid_tier() {
        let nodes = json!([mk_node("ceo", None, "intern", "standard")]);
        let err = validate_org_nodes(&nodes).expect_err("invalid tier should fail");
        assert!(err.contains("invalid tier"));
    }

    #[test]
    fn rejects_invalid_permission_level() {
        let nodes = json!([mk_node("ceo", None, "executive", "root")]);
        let err = validate_org_nodes(&nodes).expect_err("invalid perm should fail");
        assert!(err.contains("invalid permissionLevel"));

        let full_nodes = json!([mk_node("ceo", None, "executive", "full")]);
        let err_full = validate_org_nodes(&full_nodes).expect_err("full perm must be blocked in My Org");
        assert!(err_full.contains("My Org only allows"));
    }

    #[test]
    fn truncates_utf8_task_title_safely() {
        let task = "Launch 日本語🚀 campaign for Q4 with extra details that exceed forty chars";
        let title = truncate_task_title(task, 40);
        assert!(title.starts_with("Org · "));
        let suffix = title.strip_prefix("Org · ").expect("prefix");
        assert_eq!(suffix.chars().count(), 40);
        assert!(suffix.contains("日本語🚀"));
    }

    #[test]
    fn brief_prompt_contains_verbatim_sections_and_roster() {
        let mut ceo = mk_node("ceo", None, "executive", "standard");
        ceo["responsibilities"] = json!("Keep literal {task} intact");
        let nodes = vec![
            ceo,
            mk_node("rev", Some("ceo"), "reviewer", "sandbox"),
        ];
        let prompt = build_ceo_brief_prompt(&nodes, "Ship v2");
        assert!(prompt.contains("Organization Roster:"));
        assert!(prompt.contains("Law/Legal, Competitors, Marketing, Progress, Revenue, and Profit"));
        assert!(prompt.contains("org_propose_action"));
        assert!(prompt.contains("list_available_models"));
        assert!(prompt.contains("org_get_finance"));
        assert!(prompt.contains("top-level `estimated_cost`"));
        assert!(prompt.contains("reports to: You"));
        assert!(prompt.contains("reports to: Title ceo"));
        assert!(prompt.contains("Keep literal {task} intact"));
        assert!(prompt.contains("Operator's Objective:\nShip v2"));
    }
}
