use super::{err_json, ok_json, AppState};
use crate::db::ZetoDb;
use crate::skills;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};

pub(crate) const ORG_PLUGINS_MCP_KV_KEY: &str = "org_plugins_mcp_v1";
pub(crate) const ORG_MAX_NODE_PLUGINS_MCP: usize = 128;
const ORG_MAX_ITEM_ID_CHARS: usize = 128;

pub(crate) fn sanitize_plugin_mcp_id_list(raw: Option<&Value>) -> Result<Vec<String>, String> {
    let Some(val) = raw else {
        return Ok(Vec::new());
    };
    if val.is_null() {
        return Ok(Vec::new());
    }
    let arr = val
        .as_array()
        .ok_or_else(|| "Field 'pluginMcpIds' must be an array of strings.".to_string())?;
    if arr.len() > ORG_MAX_NODE_PLUGINS_MCP {
        return Err(format!(
            "Field 'pluginMcpIds' exceeds maximum of {ORG_MAX_NODE_PLUGINS_MCP} entries."
        ));
    }
    let mut out = Vec::with_capacity(arr.len());
    let mut seen = HashSet::with_capacity(arr.len());
    for item in arr {
        let Some(s) = item.as_str() else {
            return Err("Each entry in 'pluginMcpIds' must be a string.".to_string());
        };
        let trimmed = s.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().count() > ORG_MAX_ITEM_ID_CHARS {
            return Err(format!(
                "Plugin/MCP ID exceeds max length of {ORG_MAX_ITEM_ID_CHARS} characters."
            ));
        }
        if seen.insert(trimmed.to_string()) {
            out.push(trimmed.to_string());
        }
    }
    Ok(out)
}

pub(crate) fn load_included_plugin_mcp_ids(db: &ZetoDb) -> Vec<String> {
    match db.get_kv(ORG_PLUGINS_MCP_KV_KEY) {
        Ok(Some(Value::Object(obj))) => {
            sanitize_plugin_mcp_id_list(obj.get("includedIds")).unwrap_or_default()
        }
        Ok(Some(arr @ Value::Array(_))) => {
            sanitize_plugin_mcp_id_list(Some(&arr)).unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

pub(crate) fn save_included_plugin_mcp_ids(
    db: &ZetoDb,
    ids: &[String],
) -> Result<Vec<String>, String> {
    let mut dedup = Vec::with_capacity(ids.len());
    let mut seen = HashSet::new();
    for id in ids {
        let t = id.trim();
        if !t.is_empty() && seen.insert(t.to_string()) {
            dedup.push(t.to_string());
        }
    }
    let payload = json!({ "includedIds": dedup });
    db.set_kv(ORG_PLUGINS_MCP_KV_KEY, &payload)?;
    Ok(dedup)
}

/// Lists all user-installed Plugins and MCP servers (excluding built-in core tools).
pub(crate) fn list_available_plugins_mcp(db: &ZetoDb) -> Vec<Value> {
    let bundle = skills::list_plugins_and_mcp(db);
    let mut out = Vec::new();

    if let Some(servers) = bundle.get("mcpServers").and_then(|v| v.as_array()) {
        for s in servers {
            let Some(id) = s.get("id").and_then(|v| v.as_str()).filter(|x| !x.trim().is_empty()) else {
                continue;
            };
            let enabled = s.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            let status = s
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or(if enabled { "disconnected" } else { "disabled" });
            out.push(json!({
                "id": id,
                "name": s.get("name").cloned().unwrap_or_else(|| json!(id)),
                "itemKind": "mcp",
                "kind": s.get("transport").or_else(|| s.get("kind")).cloned().unwrap_or_else(|| json!("mcp")),
                "description": s.get("description").cloned().unwrap_or_else(|| json!("")),
                "enabled": enabled,
                "status": status,
            }));
        }
    }

    if let Some(plugins) = bundle.get("plugins").and_then(|v| v.as_array()) {
        for p in plugins {
            let Some(id) = p.get("id").and_then(|v| v.as_str()).filter(|x| !x.trim().is_empty()) else {
                continue;
            };
            let enabled = p.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            out.push(json!({
                "id": id,
                "name": p.get("name").cloned().unwrap_or_else(|| json!(id)),
                "itemKind": "plugin",
                "kind": p.get("kind").cloned().unwrap_or_else(|| json!("plugin")),
                "description": p.get("description").cloned().unwrap_or_else(|| json!("")),
                "enabled": enabled,
                "status": if enabled { "enabled" } else { "disabled" },
            }));
        }
    }

    out
}

/// Top-down BFS enforcement:
/// - Root node (CEO) always holds all org-included Plugins / MCP servers.
/// - Every child node holds only the intersection of its requested `pluginMcpIds`
///   and its direct parent's effective set.
pub(crate) fn enforce_org_plugin_mcp_hierarchy(nodes: &mut [Value], included_ids: &[String]) {
    if nodes.is_empty() {
        return;
    }
    let included_set: HashSet<String> = included_ids.iter().cloned().collect();
    let mut index_by_id: HashMap<String, usize> = HashMap::with_capacity(nodes.len());
    let mut children: HashMap<String, Vec<String>> = HashMap::new();
    let mut roots: Vec<String> = Vec::new();

    for (idx, n) in nodes.iter().enumerate() {
        let Some(id) = n.get("id").and_then(|v| v.as_str()).map(ToString::to_string) else {
            continue;
        };
        index_by_id.insert(id.clone(), idx);
        match n.get("parentId").and_then(|v| v.as_str()) {
            Some(pid) => children.entry(pid.to_string()).or_default().push(id),
            None => roots.push(id),
        }
    }

    let mut effective: HashMap<String, Vec<String>> = HashMap::with_capacity(nodes.len());
    let mut queue: VecDeque<String> = VecDeque::new();

    for root_id in roots {
        let root_ids = included_ids.to_vec();
        if let Some(&idx) = index_by_id.get(&root_id) {
            if let Some(obj) = nodes[idx].as_object_mut() {
                obj.insert("pluginMcpIds".into(), json!(root_ids));
            }
        }
        effective.insert(root_id.clone(), root_ids);
        queue.push_back(root_id);
    }

    while let Some(parent_id) = queue.pop_front() {
        let parent_allowed: HashSet<String> = effective
            .get(&parent_id)
            .map(|v| v.iter().cloned().collect())
            .unwrap_or_default();
        let Some(kids) = children.get(&parent_id) else {
            continue;
        };
        for kid_id in kids {
            let Some(&idx) = index_by_id.get(kid_id) else {
                continue;
            };
            let current = sanitize_plugin_mcp_id_list(nodes[idx].get("pluginMcpIds"))
                .unwrap_or_default();
            let filtered: Vec<String> = current
                .into_iter()
                .filter(|id| included_set.contains(id) && parent_allowed.contains(id))
                .collect();
            if let Some(obj) = nodes[idx].as_object_mut() {
                obj.insert("pluginMcpIds".into(), json!(filtered));
            }
            effective.insert(kid_id.clone(), filtered);
            queue.push_back(kid_id.clone());
        }
    }
}

/// Returns `Some(allowed_ids)` when `chat_id` belongs to a My Org chat so MCP tool
/// execution strictly enforces that org role's effective hierarchical allowlist.
/// Returns `None` for normal chats and the Main Assistant.
pub(crate) fn org_chat_plugin_mcp_allowlist(db: &ZetoDb, chat_id: &str) -> Option<HashSet<String>> {
    let chat = db.get_chat(chat_id).ok().flatten()?;
    if chat.get("isOrgChat").and_then(|v| v.as_bool()) != Some(true) {
        return None;
    }
    let node_id = chat
        .get("orgNodeId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let mut nodes: Vec<Value> = match db.get_kv(super::org::ORG_KV_KEY).ok().flatten() {
        Some(Value::Array(arr)) if !arr.is_empty() => arr,
        _ => return Some(HashSet::new()),
    };
    let included = load_included_plugin_mcp_ids(db);
    enforce_org_plugin_mcp_hierarchy(&mut nodes, &included);
    let node = nodes
        .iter()
        .find(|n| n.get("id").and_then(|v| v.as_str()) == Some(node_id))?;
    let ids = sanitize_plugin_mcp_id_list(node.get("pluginMcpIds")).unwrap_or_default();
    Some(ids.into_iter().collect())
}

/// Core hierarchical delegation used by the `org_delegate_plugin_mcp` LLM tool.
/// Enforces:
/// - Caller must belong to a My Org chat with a valid `orgNodeId`.
/// - Target node must be a **direct report** (`target.parentId == caller.id`).
/// - Caller can only grant Plugins / MCP that exist in its own effective set.
/// - Revocations cascade down to all descendants of `target`.
pub(crate) fn delegate_plugin_mcp_access(
    db: &ZetoDb,
    events_tx: &tokio::sync::broadcast::Sender<Value>,
    caller_node_id: &str,
    target_node_id: &str,
    requested_ids: &[String],
    action: &str,
) -> Result<Value, String> {
    let caller_id = caller_node_id.trim();
    let target_id = target_node_id.trim();
    if caller_id.is_empty() || target_id.is_empty() {
        return Err("Both caller org node and target_node_id are required.".to_string());
    }
    let norm_action = action.trim().to_ascii_lowercase();
    if !matches!(norm_action.as_str(), "grant" | "revoke" | "set") {
        return Err("action must be one of: 'grant', 'revoke', 'set'.".to_string());
    }

    let mut nodes: Vec<Value> = match db.get_kv(super::org::ORG_KV_KEY)? {
        Some(Value::Array(arr)) if !arr.is_empty() => arr,
        _ => return Err("My Org roster is not initialized yet.".to_string()),
    };
    let included = load_included_plugin_mcp_ids(db);
    enforce_org_plugin_mcp_hierarchy(&mut nodes, &included);

    let caller_pos = nodes
        .iter()
        .position(|n| n.get("id").and_then(|v| v.as_str()) == Some(caller_id))
        .ok_or_else(|| format!("Caller node '{caller_id}' not found in My Org."))?;
    let target_pos = nodes
        .iter()
        .position(|n| n.get("id").and_then(|v| v.as_str()) == Some(target_id))
        .ok_or_else(|| format!("Target node '{target_id}' not found in My Org."))?;

    let target_parent = nodes[target_pos]
        .get("parentId")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if target_parent != caller_id {
        return Err(format!(
            "'{target_id}' is not a direct report of '{caller_id}'. You can only delegate plugin/MCP access directly to nodes one level below you."
        ));
    }

    let caller_effective: Vec<String> =
        sanitize_plugin_mcp_id_list(nodes[caller_pos].get("pluginMcpIds"))?;
    let caller_set: HashSet<String> = caller_effective.iter().cloned().collect();

    let clean_req: Vec<String> = {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for id in requested_ids {
            let t = id.trim();
            if !t.is_empty() && seen.insert(t.to_string()) {
                out.push(t.to_string());
            }
        }
        out
    };

    if matches!(norm_action.as_str(), "grant" | "set") {
        for id in &clean_req {
            if !caller_set.contains(id) {
                return Err(format!(
                    "Cannot grant plugin/MCP '{id}': '{caller_id}' does not hold access to it."
                ));
            }
        }
    }

    let prev_target: Vec<String> =
        sanitize_plugin_mcp_id_list(nodes[target_pos].get("pluginMcpIds"))?;
    let next_target: Vec<String> = match norm_action.as_str() {
        "grant" => {
            let mut merged = prev_target.clone();
            let mut seen: HashSet<String> = merged.iter().cloned().collect();
            for id in &clean_req {
                if seen.insert(id.clone()) {
                    merged.push(id.clone());
                }
            }
            merged
        }
        "revoke" => {
            let drop: HashSet<&String> = clean_req.iter().collect();
            prev_target.into_iter().filter(|id| !drop.contains(id)).collect()
        }
        _ => clean_req,
    };

    let before_snap = nodes.clone();
    if let Some(obj) = nodes[target_pos].as_object_mut() {
        obj.insert("pluginMcpIds".into(), json!(next_target));
    }
    enforce_org_plugin_mcp_hierarchy(&mut nodes, &included);

    let mut cascaded_count = 0usize;
    for (i, node) in nodes.iter().enumerate() {
        if i != target_pos && node.get("pluginMcpIds") != before_snap[i].get("pluginMcpIds") {
            cascaded_count += 1;
        }
    }

    let val = Value::Array(nodes.clone());
    db.set_kv(super::org::ORG_KV_KEY, &val)?;
    let _ = events_tx.send(json!({
        "type": "org_updated",
        "nodes": val,
    }));

    let final_ids = sanitize_plugin_mcp_id_list(nodes[target_pos].get("pluginMcpIds"))?;
    Ok(json!({
        "ok": true,
        "action": norm_action,
        "callerNodeId": caller_id,
        "targetNodeId": target_id,
        "pluginMcpIds": final_ids,
        "cascadedDescendantsUpdated": cascaded_count,
    }))
}

pub(super) async fn get_org_plugins_mcp_api(State(st): State<AppState>) -> Response {
    let available = list_available_plugins_mcp(&st.db);
    let available_ids: HashSet<String> = available
        .iter()
        .filter_map(|c| c.get("id").and_then(|v| v.as_str()).map(ToString::to_string))
        .collect();
    let included: Vec<String> = load_included_plugin_mcp_ids(&st.db)
        .into_iter()
        .filter(|id| available_ids.contains(id))
        .collect();
    ok_json(json!({
        "ok": true,
        "includedIds": included,
        "availableItems": available,
    }))
}

pub(super) async fn put_org_plugins_mcp_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let requested = match sanitize_plugin_mcp_id_list(body.get("includedIds")) {
        Ok(ids) => ids,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, "INVALID_PLUGINS_MCP", e),
    };
    let available = list_available_plugins_mcp(&st.db);
    let available_ids: HashSet<String> = available
        .iter()
        .filter_map(|c| c.get("id").and_then(|v| v.as_str()).map(ToString::to_string))
        .collect();
    for id in &requested {
        if !available_ids.contains(id) {
            return err_json(
                StatusCode::BAD_REQUEST,
                "UNKNOWN_PLUGIN_OR_MCP",
                format!("Plugin or MCP server '{id}' does not exist in MCP / Plugins."),
            );
        }
    }

    let _guard = super::org_governance::org_state_lock().lock().await;
    let saved_ids = match save_included_plugin_mcp_ids(&st.db, &requested) {
        Ok(v) => v,
        Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    };

    let updated_nodes = match st.db.get_kv(super::org::ORG_KV_KEY) {
        Ok(Some(Value::Array(mut nodes))) if !nodes.is_empty() => {
            enforce_org_plugin_mcp_hierarchy(&mut nodes, &saved_ids);
            let val = Value::Array(nodes.clone());
            if let Err(e) = st.db.set_kv(super::org::ORG_KV_KEY, &val) {
                return err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e);
            }
            Some(val)
        }
        _ => None,
    };

    let _ = st.events_tx.send(json!({
        "type": "org_plugins_mcp_updated",
        "includedIds": saved_ids,
        "nodes": updated_nodes,
    }));

    ok_json(json!({
        "ok": true,
        "includedIds": saved_ids,
        "availableItems": available,
        "nodes": updated_nodes,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hierarchy_enforces_root_pool_and_cascades_revokes() {
        let mut nodes = vec![
            json!({ "id": "ceo", "parentId": null, "title": "CEO", "pluginMcpIds": [] }),
            json!({ "id": "legal", "parentId": "ceo", "title": "Legal", "pluginMcpIds": ["p1", "p2", "unlisted"] }),
            json!({ "id": "mgr", "parentId": "ceo", "title": "Manager", "pluginMcpIds": ["p1", "p2", "p3"] }),
            json!({ "id": "wrk", "parentId": "mgr", "title": "Worker", "pluginMcpIds": ["p1", "p4"] }),
        ];
        let pool: Vec<String> = ["p1", "p2", "p3", "p4"].into_iter().map(String::from).collect();
        enforce_org_plugin_mcp_hierarchy(&mut nodes, &pool);
        assert_eq!(nodes[0]["pluginMcpIds"], json!(["p1", "p2", "p3", "p4"]));
        assert_eq!(nodes[1]["pluginMcpIds"], json!(["p1", "p2"]));
        assert_eq!(nodes[2]["pluginMcpIds"], json!(["p1", "p2", "p3"]));
        assert_eq!(nodes[3]["pluginMcpIds"], json!(["p1"]));
    }

    #[test]
    fn delegate_enforces_direct_reports_and_parent_subset() {
        let tmp = std::env::temp_dir().join(format!(
            "zeto-org-pm-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::create_dir_all(&tmp);
        let db = ZetoDb::open(Some(tmp.clone())).expect("db");
        let (tx, _rx) = tokio::sync::broadcast::channel(8);

        let pool: Vec<String> = (1..=10).map(|i| format!("item-{i}")).collect();
        save_included_plugin_mcp_ids(&db, &pool).expect("save inc");
        db.set_kv(
            super::super::org::ORG_KV_KEY,
            &Value::Array(vec![
                json!({ "id": "ceo", "parentId": null, "title": "CEO" }),
                json!({ "id": "legal", "parentId": "ceo", "title": "Legal", "pluginMcpIds": [] }),
                json!({ "id": "mgr", "parentId": "ceo", "title": "Manager", "pluginMcpIds": [] }),
                json!({ "id": "wrk", "parentId": "mgr", "title": "Worker", "pluginMcpIds": [] }),
            ]),
        )
        .expect("save org");

        // CEO cannot skip a level to delegate directly to wrk
        let skip_err = delegate_plugin_mcp_access(&db, &tx, "ceo", "wrk", &["item-1".into()], "grant")
            .expect_err("skip level must fail");
        assert!(skip_err.contains("direct report"));

        // CEO gives 5 to legal and 8 to mgr
        let legal_ids: Vec<String> = (1..=5).map(|i| format!("item-{i}")).collect();
        let mgr_ids: Vec<String> = (1..=8).map(|i| format!("item-{i}")).collect();
        let r_leg = delegate_plugin_mcp_access(&db, &tx, "ceo", "legal", &legal_ids, "set").expect("legal");
        assert_eq!(r_leg["pluginMcpIds"].as_array().unwrap().len(), 5);
        let r_mgr = delegate_plugin_mcp_access(&db, &tx, "ceo", "mgr", &mgr_ids, "set").expect("mgr");
        assert_eq!(r_mgr["pluginMcpIds"].as_array().unwrap().len(), 8);

        // Manager cannot grant item-9 (held by CEO, NOT held by mgr)
        let esc_err = delegate_plugin_mcp_access(&db, &tx, "mgr", "wrk", &["item-9".into()], "grant")
            .expect_err("escalation must fail");
        assert!(esc_err.contains("does not hold"));

        // Manager grants item-2 and item-8 to wrk
        let r_wrk = delegate_plugin_mcp_access(
            &db,
            &tx,
            "mgr",
            "wrk",
            &["item-2".into(), "item-8".into()],
            "grant",
        )
        .expect("wrk grant");
        assert_eq!(r_wrk["pluginMcpIds"], json!(["item-2", "item-8"]));

        // CEO revokes item-8 from mgr -> cascades to wrk
        let rev = delegate_plugin_mcp_access(&db, &tx, "ceo", "mgr", &["item-8".into()], "revoke")
            .expect("ceo revoke");
        assert_eq!(rev["cascadedDescendantsUpdated"], json!(1));
        let after_nodes = db.get_kv(super::super::org::ORG_KV_KEY).unwrap().unwrap();
        assert_eq!(after_nodes[3]["pluginMcpIds"], json!(["item-2"]));

        // Runtime allowlist: None for normal chat, exact effective set for org chat
        db.upsert_chat(&json!({
            "id": "normal-chat",
            "title": "Normal",
            "messages": []
        }))
        .expect("normal");
        db.upsert_chat(&json!({
            "id": "org-wrk-chat",
            "title": "Worker",
            "isOrgChat": true,
            "orgNodeId": "wrk",
            "messages": []
        }))
        .expect("org wrk");
        assert!(org_chat_plugin_mcp_allowlist(&db, "normal-chat").is_none());
        let wrk_allowed = org_chat_plugin_mcp_allowlist(&db, "org-wrk-chat").expect("some");
        assert_eq!(wrk_allowed.len(), 1);
        assert!(wrk_allowed.contains("item-2"));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
