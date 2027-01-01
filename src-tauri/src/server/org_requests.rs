use super::org::{validate_org_nodes, ORG_KV_KEY};
use super::org_governance::{create_org_proposal, is_org_chat_record, ORG_PROPOSALS_KV_KEY};
use super::{ok_json, AppState};
use crate::db::{now_local_stamp, ZetoDb};
use axum::extract::State;
use axum::response::Response;
use serde_json::{json, Value};
use tokio::sync::broadcast;

pub(crate) const ORG_CEO_INBOX_KV_KEY: &str = "my_org_ceo_inbox_v1";
const ORG_MAX_CEO_REQUESTS: usize = 100;
const ORG_MAX_PROPOSALS_AUDIT: usize = 120;

const MIN_JUSTIFICATION_LEN: usize = 20;
const MIN_REPORT_FIELD_LEN: usize = 15;

fn importance_rank(level: &str) -> u8 {
    match level {
        "critical" => 3,
        "high" => 2,
        "medium" => 1,
        _ => 0,
    }
}

fn normalize_importance(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "critical" => "critical",
        "high" => "high",
        "low" => "low",
        _ => "medium",
    }
}

fn parse_first_usd_amount(raw: &str) -> Option<f64> {
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' {
            let mut j = i + 1;
            let mut buf = String::new();
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.' || bytes[j] == b',') {
                if bytes[j] != b',' {
                    buf.push(bytes[j] as char);
                }
                j += 1;
            }
            if let Ok(v) = buf.parse::<f64>() {
                if v.is_finite() && v >= 0.0 {
                    return Some(v);
                }
            }
        }
        i += 1;
    }
    None
}

fn has_sensitive_role_keyword(text: &str) -> bool {
    let lo = text.to_ascii_lowercase();
    [
        "legal",
        "law",
        "finance",
        "accountant",
        "cfo",
        "security",
        "compliance",
        "payment",
        "billing",
        "payroll",
        "treasury",
        "audit",
    ]
    .iter()
    .any(|kw| lo.contains(kw))
}

/// Computes the effective role importance with deterministic server-side floors
/// so a Manager cannot downgrade high-stakes roles to bypass operator approval.
pub(crate) fn compute_effective_importance(
    requested_raw: &str,
    node: &Value,
    estimated_cost: &str,
) -> (&'static str, Option<String>) {
    let requested = normalize_importance(requested_raw);
    let mut effective = requested;
    let mut floor_reason: Option<String> = None;

    let mut raise = |min_lvl: &'static str, reason: String| {
        if importance_rank(min_lvl) > importance_rank(effective) {
            effective = min_lvl;
            floor_reason = Some(reason);
        }
    };

    let tier = node
        .get("tier")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if matches!(tier.as_str(), "executive" | "manager" | "reviewer") {
        raise("high", format!("Tier '{tier}' requires at least high importance."));
    } else if tier == "specialist" {
        raise("high", "Tier 'specialist' requires at least high importance.".to_string());
    }

    let role_text = format!(
        "{} {} {}",
        node.get("title").and_then(|v| v.as_str()).unwrap_or(""),
        node.get("role").and_then(|v| v.as_str()).unwrap_or(""),
        node.get("responsibilities").and_then(|v| v.as_str()).unwrap_or("")
    );
    if has_sensitive_role_keyword(&role_text) {
        raise(
            "high",
            "Sensitive domain (legal/finance/security/compliance/payment) requires at least high importance.".to_string(),
        );
    }

    if let Some(usd) = parse_first_usd_amount(estimated_cost) {
        if usd >= 100.0 {
            raise("high", format!("Estimated cost (${usd:.2}) >= $100 requires at least high importance."));
        } else if usd >= 25.0 {
            raise("medium", format!("Estimated cost (${usd:.2}) >= $25 requires at least medium importance."));
        }
    }

    if node
        .get("pluginMcpIds")
        .and_then(|v| v.as_array())
        .map(|a| !a.is_empty())
        .unwrap_or(false)
    {
        raise(
            "medium",
            "Assigning Plugins / MCP access requires at least medium importance.".to_string(),
        );
    }

    (effective, floor_reason)
}

fn load_ceo_requests(db: &ZetoDb) -> Vec<Value> {
    db.get_kv(ORG_CEO_INBOX_KV_KEY)
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

fn save_ceo_requests(db: &ZetoDb, list: &[Value]) -> Result<(), String> {
    let trimmed: Vec<Value> = list.iter().take(ORG_MAX_CEO_REQUESTS).cloned().collect();
    db.set_kv(ORG_CEO_INBOX_KV_KEY, &Value::Array(trimmed))
}

pub(crate) fn list_ceo_requests(db: &ZetoDb) -> Vec<Value> {
    let mut items = load_ceo_requests(db);
    items.sort_by(|a, b| {
        let pa = a.get("status").and_then(|v| v.as_str()) == Some("pending_ceo_review");
        let pb = b.get("status").and_then(|v| v.as_str()) == Some("pending_ceo_review");
        pb.cmp(&pa)
    });
    items
}

fn str_alias(obj: &Value, k1: &str, k2: &str) -> String {
    obj.get(k1)
        .or_else(|| if k2.is_empty() { None } else { obj.get(k2) })
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn resolve_requester_label(db: &ZetoDb, chat_id: &str) -> (String, String, String) {
    let chat = db.get_chat(chat_id).ok().flatten();
    let node_id = chat
        .as_ref()
        .and_then(|c| c.get("orgNodeId").and_then(|v| v.as_str()))
        .unwrap_or("")
        .trim()
        .to_string();
    if let Ok(Some(Value::Array(nodes))) = db.get_kv(ORG_KV_KEY) {
        if let Some(n) = nodes.iter().find(|n| n.get("id").and_then(|v| v.as_str()) == Some(node_id.as_str())) {
            let title = n.get("title").and_then(|v| v.as_str()).unwrap_or("Manager").trim().to_string();
            let emp = n.get("employeeName").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let label = if emp.is_empty() { title.clone() } else { format!("{title} ({emp})") };
            return (node_id, label, emp);
        }
    }
    (node_id, "Manager".to_string(), String::new())
}

fn append_proposal_audit(db: &ZetoDb, prop: Value) -> Result<(), String> {
    let mut list = db
        .get_kv(ORG_PROPOSALS_KV_KEY)
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    list.insert(0, prop);
    list.truncate(ORG_MAX_PROPOSALS_AUDIT);
    db.set_kv(ORG_PROPOSALS_KV_KEY, &Value::Array(list))
}

fn apply_node_addition_to_org(db: &ZetoDb, node: &Value) -> Result<Vec<Value>, String> {
    let prev_val = db.get_kv(ORG_KV_KEY).ok().flatten();
    let mut nodes = prev_val
        .as_ref()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    if nodes.is_empty() {
        return Err("Organization roster is not saved yet; save My Org first.".to_string());
    }
    let parent_id = str_alias(node, "parentId", "parent_id");
    if parent_id.is_empty() {
        return Err("Employee node requires 'parentId'.".to_string());
    }
    let raw_id = str_alias(node, "id", "");
    let new_id = if raw_id.is_empty() {
        format!("node-{}", &uuid::Uuid::new_v4().simple().to_string()[..8])
    } else {
        raw_id
    };
    let pm_ids = super::org_plugins_mcp::sanitize_plugin_mcp_id_list(
        node.get("pluginMcpIds").or_else(|| node.get("plugin_mcp_ids")),
    )?;
    let perm = super::org_settings::clamp_org_permission(&str_alias(node, "permissionLevel", "permission_level"));
    nodes.push(json!({
        "id": new_id,
        "parentId": parent_id,
        "permissionLevel": perm,
        "pluginMcpIds": pm_ids,
        "employeeName": str_alias(node, "employeeName", "employee_name"),
        "title": str_alias(node, "title", ""),
        "role": str_alias(node, "role", ""),
        "tier": str_alias(node, "tier", ""),
        "modelId": str_alias(node, "modelId", "model_id"),
        "reasoning": str_alias(node, "reasoning", "reasoning_effort"),
        "responsibilities": str_alias(node, "responsibilities", ""),
    }));
    let mut validated = validate_org_nodes(&Value::Array(nodes))?;
    let inc = super::org_plugins_mcp::load_included_plugin_mcp_ids(db);
    super::org_plugins_mcp::enforce_org_plugin_mcp_hierarchy(&mut validated, &inc);
    db.set_kv(ORG_KV_KEY, &Value::Array(validated.clone()))?;
    let _ = super::org_workspace::sync_org_workspace_layout(db);
    Ok(validated)
}

/// Manager submits a full evidence-backed employee request to the CEO inbox.
/// Does NOT enter the operator approval queue until the CEO reviews it.
pub(crate) fn submit_employee_request(
    db: &ZetoDb,
    events_tx: &broadcast::Sender<Value>,
    caller_chat_id: &str,
    caller_is_manager_or_ceo: bool,
    args: &Value,
) -> Result<Value, String> {
    if let Ok(Some(chat)) = db.get_chat(caller_chat_id) {
        if !is_org_chat_record(&chat) {
            return Err("org_request_employee can only be used inside My Org.".to_string());
        }
    }
    if !caller_is_manager_or_ceo {
        return Err("Only Managers (or CEO) can submit employee hire requests.".to_string());
    }

    let report_src = args.get("report").unwrap_or(args);
    let justification = str_alias(report_src, "justification", "");
    let current_workload = str_alias(report_src, "currentWorkload", "current_workload");
    let expected_deliverables = str_alias(report_src, "expectedDeliverables", "expected_deliverables");
    let alternatives_considered = str_alias(report_src, "alternativesConsidered", "alternatives_considered");
    let estimated_cost = {
        let c = str_alias(report_src, "estimatedCost", "estimated_cost");
        if c.is_empty() { str_alias(args, "estimatedCost", "estimated_cost") } else { c }
    };
    let duration = str_alias(report_src, "duration", "");

    let mut missing = Vec::new();
    if justification.chars().count() < MIN_JUSTIFICATION_LEN {
        missing.push("justification (min 20 chars)");
    }
    if current_workload.chars().count() < MIN_REPORT_FIELD_LEN {
        missing.push("currentWorkload (min 15 chars)");
    }
    if expected_deliverables.chars().count() < MIN_REPORT_FIELD_LEN {
        missing.push("expectedDeliverables (min 15 chars)");
    }
    if alternatives_considered.chars().count() < MIN_REPORT_FIELD_LEN {
        missing.push("alternativesConsidered (min 15 chars)");
    }
    if estimated_cost.is_empty() {
        missing.push("estimatedCost");
    }
    if duration.is_empty() {
        missing.push("duration");
    }
    if !missing.is_empty() {
        return Err(format!(
            "Incomplete hire report for CEO — provide: {}. Submit enough evidence so the CEO can decide whether to approve or escalate.",
            missing.join(", ")
        ));
    }

    let raw_node_wrap = args
        .get("node")
        .map(|n| json!({ "node": n }))
        .or_else(|| args.get("payload").cloned());
    let normalized = super::org_settings::normalize_proposal_payload(db, "agent_addition", raw_node_wrap.as_ref())?;
    let node = normalized.get("node").cloned().unwrap_or_else(|| json!({}));

    let req_importance = str_alias(args, "importance", "");
    let (eff_importance, floor_reason) = compute_effective_importance(&req_importance, &node, &estimated_cost);
    let auto_approve = super::org_settings::should_auto_approve_proposal(db, "agent_addition");
    let requires_operator = !auto_approve && matches!(eff_importance, "high" | "critical");

    let (requester_node_id, requester_label, _) = resolve_requester_label(db, caller_chat_id);
    let emp_name = str_alias(&node, "employeeName", "employee_name");
    let title = str_alias(&node, "title", "");
    let req_id = format!("hire-{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let report = json!({
        "justification": justification,
        "currentWorkload": current_workload,
        "expectedDeliverables": expected_deliverables,
        "alternativesConsidered": alternatives_considered,
        "estimatedCost": estimated_cost,
        "duration": duration,
    });
    let req_item = json!({
        "id": req_id,
        "requesterNodeId": requester_node_id,
        "requestedBy": requester_label,
        "summary": format!("Hire {title} ({emp_name})"),
        "node": node,
        "report": report,
        "requestedImportance": normalize_importance(&req_importance),
        "importance": eff_importance,
        "floorReason": floor_reason,
        "requiresOperatorApproval": requires_operator,
        "status": "pending_ceo_review",
        "ceoNote": "",
        "proposalId": Value::Null,
        "chatId": caller_chat_id,
        "createdAt": now_local_stamp(),
        "reviewedAt": Value::Null,
    });

    let mut list = load_ceo_requests(db);
    list.insert(0, req_item.clone());
    save_ceo_requests(db, &list)?;
    let _ = events_tx.send(json!({ "type": "org_updated", "ceoRequest": req_item }));
    Ok(req_item)
}

/// CEO reviews a Manager's hire report:
/// - `approve_direct`: only permitted for `low`/`medium` importance (or when `autoApproveRecruit` is enabled).
/// - `escalate_to_operator`: forwards full report + CEO review note to operator approval queue.
/// - `reject`: declines request with mandatory feedback note.
pub(crate) fn review_employee_request(
    db: &ZetoDb,
    events_tx: &broadcast::Sender<Value>,
    caller_chat_id: &str,
    caller_is_ceo: bool,
    args: &Value,
) -> Result<Value, String> {
    if !caller_is_ceo {
        return Err("Only the CEO may review Manager employee hire requests.".to_string());
    }
    let request_id = str_alias(args, "request_id", "requestId");
    if request_id.is_empty() {
        return Err("Missing 'request_id'.".to_string());
    }
    let action = str_alias(args, "action", "").to_ascii_lowercase();
    let ceo_note = {
        let n = str_alias(args, "ceo_note", "ceoNote");
        if n.is_empty() { str_alias(args, "note", "") } else { n }
    };

    let mut list = load_ceo_requests(db);
    let Some(idx) = list.iter().position(|r| r.get("id").and_then(|v| v.as_str()) == Some(request_id.as_str())) else {
        return Err(format!("Employee request '{request_id}' not found."));
    };
    let status_cur = list[idx].get("status").and_then(|v| v.as_str()).unwrap_or("");
    if status_cur != "pending_ceo_review" {
        return Err(format!("Employee request '{request_id}' is already '{status_cur}'."));
    }

    let eff_importance = list[idx].get("importance").and_then(|v| v.as_str()).unwrap_or("medium").to_string();
    let requested_by = list[idx].get("requestedBy").and_then(|v| v.as_str()).unwrap_or("Manager").to_string();
    let summary = list[idx].get("summary").and_then(|v| v.as_str()).unwrap_or("Hire Employee").to_string();
    let node = list[idx].get("node").cloned().unwrap_or_else(|| json!({}));
    let report = list[idx].get("report").cloned().unwrap_or_else(|| json!({}));
    let floor_reason = list[idx].get("floorReason").cloned().unwrap_or(Value::Null);
    let estimated_cost = report.get("estimatedCost").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let auto_approve = super::org_settings::should_auto_approve_proposal(db, "agent_addition");

    match action.as_str() {
        "approve_direct" => {
            if matches!(eff_importance.as_str(), "high" | "critical") && !auto_approve {
                return Err(format!(
                    "Role importance is '{eff_importance}' — CEO cannot approve this directly. Call org_review_employee_request with action: 'escalate_to_operator' to request operator approval."
                ));
            }
            let updated_nodes = apply_node_addition_to_org(db, &node)?;
            let now = now_local_stamp();
            let note_final = if ceo_note.is_empty() {
                format!("Approved directly by CEO ({eff_importance} importance).")
            } else {
                ceo_note.clone()
            };
            let audit_prop = json!({
                "id": format!("prop-{}", uuid::Uuid::new_v4().simple()),
                "category": "agent_addition",
                "title": summary,
                "requestedBy": requested_by,
                "proposedBy": "CEO",
                "rationale": report.get("justification").and_then(|v| v.as_str()).unwrap_or(""),
                "estimatedCost": estimated_cost,
                "payload": {
                    "node": node,
                    "report": report,
                    "importance": eff_importance,
                    "floorReason": floor_reason,
                    "ceoNote": note_final,
                    "requestId": request_id,
                },
                "status": "approved",
                "decisionNote": note_final,
                "chatId": caller_chat_id,
                "createdAt": now,
                "decidedAt": now,
            });
            let _ = append_proposal_audit(db, audit_prop);
            if let Some(m) = list[idx].as_object_mut() {
                m.insert("status".into(), json!("approved_by_ceo"));
                m.insert("ceoNote".into(), json!(note_final));
                m.insert("reviewedAt".into(), json!(now_local_stamp()));
            }
            let updated_req = list[idx].clone();
            save_ceo_requests(db, &list)?;
            let _ = events_tx.send(json!({ "type": "org_updated", "ceoRequest": updated_req, "nodes": updated_nodes }));
            Ok(json!({ "ok": true, "decision": "approved_by_ceo", "request": updated_req }))
        }
        "escalate_to_operator" => {
            let rationale = if ceo_note.is_empty() {
                report.get("justification").and_then(|v| v.as_str()).unwrap_or("").to_string()
            } else {
                format!("{ceo_note} — Manager report: {}", report.get("justification").and_then(|v| v.as_str()).unwrap_or(""))
            };
            let proposal_args = json!({
                "category": "agent_addition",
                "title": summary,
                "requested_by": requested_by,
                "rationale": rationale,
                "estimated_cost": estimated_cost,
                "payload": {
                    "node": node,
                    "report": report,
                    "importance": eff_importance,
                    "floorReason": floor_reason,
                    "ceoNote": ceo_note,
                    "requestId": request_id,
                }
            });
            let prop = create_org_proposal(db, events_tx, &proposal_args, caller_chat_id)?;
            let prop_id = prop.get("id").cloned().unwrap_or(Value::Null);
            let next_status = if prop.get("status").and_then(|v| v.as_str()) == Some("approved") {
                "approved_by_ceo"
            } else {
                "escalated_to_operator"
            };
            if let Some(m) = list[idx].as_object_mut() {
                m.insert("status".into(), json!(next_status));
                m.insert("ceoNote".into(), json!(ceo_note));
                m.insert("proposalId".into(), prop_id);
                m.insert("reviewedAt".into(), json!(now_local_stamp()));
            }
            let updated_req = list[idx].clone();
            save_ceo_requests(db, &list)?;
            let _ = events_tx.send(json!({ "type": "org_updated", "ceoRequest": updated_req, "proposal": prop }));
            Ok(json!({ "ok": true, "decision": next_status, "request": updated_req, "proposal": prop }))
        }
        "reject" => {
            if ceo_note.is_empty() {
                return Err("Rejecting a Manager hire request requires a 'ceo_note' explaining why or what evidence is missing.".to_string());
            }
            if let Some(m) = list[idx].as_object_mut() {
                m.insert("status".into(), json!("rejected_by_ceo"));
                m.insert("ceoNote".into(), json!(ceo_note));
                m.insert("reviewedAt".into(), json!(now_local_stamp()));
            }
            let updated_req = list[idx].clone();
            save_ceo_requests(db, &list)?;
            let _ = events_tx.send(json!({ "type": "org_updated", "ceoRequest": updated_req }));
            Ok(json!({ "ok": true, "decision": "rejected_by_ceo", "request": updated_req }))
        }
        _ => Err("Invalid action. Use 'approve_direct', 'escalate_to_operator', or 'reject'.".to_string()),
    }
}

pub(super) async fn list_ceo_requests_api(State(st): State<AppState>) -> Response {
    ok_json(json!({ "ok": true, "requests": list_ceo_requests(&st.db) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_db() -> (ZetoDb, broadcast::Sender<Value>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("zeto-org-req-{}", uuid::Uuid::new_v4().simple()));
        let _ = std::fs::create_dir_all(&dir);
        let db = ZetoDb::open(Some(dir.clone())).expect("db");
        let (tx, _rx) = broadcast::channel(16);
        db.set_kv(
            ORG_KV_KEY,
            &json!([
                { "id": "ceo", "parentId": null, "title": "CEO", "role": "Chief Executive Officer", "tier": "executive", "modelId": "m-exec", "reasoning": "high", "permissionLevel": "standard", "responsibilities": "Lead company." },
                { "id": "eng-mgr", "parentId": "ceo", "title": "Engineering Manager", "employeeName": "Sam", "role": "Delivery Lead", "tier": "manager", "modelId": "m-mid", "reasoning": "medium", "permissionLevel": "standard", "responsibilities": "Ship code." }
            ]),
        ).unwrap();
        db.upsert_chat(&json!({ "id": "chat-mgr", "isOrgChat": true, "orgNodeId": "eng-mgr", "messages": [] })).unwrap();
        db.upsert_chat(&json!({ "id": "chat-ceo", "isOrgChat": true, "orgNodeId": "ceo", "orgRole": "ceo", "messages": [] })).unwrap();
        (db, tx, dir)
    }

    fn full_worker_req(importance: &str, estimated_cost: &str, title: &str, tier: &str) -> Value {
        json!({
            "importance": importance,
            "node": {
                "parentId": "eng-mgr",
                "employeeName": "Pat",
                "title": title,
                "role": "Task execution",
                "tier": tier,
                "modelId": "m-small",
                "reasoning": "medium",
                "permissionLevel": "sandbox",
                "responsibilities": "Handle assigned queue items accurately."
            },
            "report": {
                "justification": "Ticket backlog doubled over two weeks and existing staff cannot absorb overflow.",
                "currentWorkload": "Current workers are running at 98% capacity with delayed deliveries.",
                "expectedDeliverables": "Clear 40 queued items weekly and cut turnaround under 24 hours.",
                "alternativesConsidered": "Evaluated rebalancing shifts and batching scripts; still short by one worker.",
                "estimatedCost": estimated_cost,
                "duration": "ongoing"
            }
        })
    }

    #[test]
    fn rejects_incomplete_report_and_enforces_importance_floors() {
        let (db, tx, dir) = setup_db();
        let bad = json!({
            "importance": "low",
            "node": { "parentId": "eng-mgr", "employeeName": "A", "title": "Ops", "role": "Ops", "tier": "worker", "modelId": "m", "responsibilities": "Work." },
            "report": { "justification": "Need help" }
        });
        assert!(submit_employee_request(&db, &tx, "chat-mgr", true, &bad).unwrap_err().contains("Incomplete hire report"));

        let legal_downgraded = full_worker_req("low", "$10/mo", "Legal Counsel", "worker");
        let created = submit_employee_request(&db, &tx, "chat-mgr", true, &legal_downgraded).unwrap();
        assert_eq!(created["importance"], json!("high"));
        assert_eq!(created["requiresOperatorApproval"], json!(true));
        assert!(created["floorReason"].as_str().unwrap_or("").contains("Sensitive domain"));

        let mgr_tier = full_worker_req("low", "$5/mo", "Sub Manager", "manager");
        let created_mgr = submit_employee_request(&db, &tx, "chat-mgr", true, &mgr_tier).unwrap();
        assert_eq!(created_mgr["importance"], json!("high"));

        let costly = full_worker_req("low", "$120/mo", "Helper", "worker");
        let created_costly = submit_employee_request(&db, &tx, "chat-mgr", true, &costly).unwrap();
        assert_eq!(created_costly["importance"], json!("high"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ceo_approves_low_directly_but_must_escalate_high_roles() {
        let (db, tx, dir) = setup_db();

        // Low-importance worker -> CEO can approve directly
        let low_req = submit_employee_request(&db, &tx, "chat-mgr", true, &full_worker_req("low", "$10/mo", "Queue Worker", "worker")).unwrap();
        let low_id = low_req["id"].as_str().unwrap();

        // Non-CEO cannot review
        assert!(review_employee_request(&db, &tx, "chat-mgr", false, &json!({ "request_id": low_id, "action": "approve_direct" })).is_err());

        let approved = review_employee_request(&db, &tx, "chat-ceo", true, &json!({
            "request_id": low_id, "action": "approve_direct", "ceo_note": "Justified backlog."
        })).unwrap();
        assert_eq!(approved["decision"], json!("approved_by_ceo"));
        let nodes = db.get_kv(ORG_KV_KEY).unwrap().unwrap();
        assert_eq!(nodes.as_array().unwrap().len(), 3);

        // High-importance role -> direct approval BLOCKED, must escalate to operator
        let high_req = submit_employee_request(&db, &tx, "chat-mgr", true, &full_worker_req("high", "$40/mo", "Security Reviewer", "reviewer")).unwrap();
        let high_id = high_req["id"].as_str().unwrap();
        let block = review_employee_request(&db, &tx, "chat-ceo", true, &json!({
            "request_id": high_id, "action": "approve_direct"
        })).unwrap_err();
        assert!(block.contains("escalate_to_operator"));

        let esc = review_employee_request(&db, &tx, "chat-ceo", true, &json!({
            "request_id": high_id, "action": "escalate_to_operator", "ceo_note": "Endorsed; requesting owner sign-off."
        })).unwrap();
        assert_eq!(esc["decision"], json!("escalated_to_operator"));
        assert_eq!(esc["proposal"]["requestedBy"], json!("Engineering Manager (Sam)"));
        assert_eq!(esc["proposal"]["proposedBy"], json!("CEO"));
        assert_eq!(esc["proposal"]["payload"]["importance"], json!("high"));
        assert_eq!(esc["proposal"]["payload"]["report"]["duration"], json!("ongoing"));

        // Reject requires ceo_note
        let rej_req = submit_employee_request(&db, &tx, "chat-mgr", true, &full_worker_req("low", "$5/mo", "Temp Helper", "worker")).unwrap();
        let rej_id = rej_req["id"].as_str().unwrap();
        assert!(review_employee_request(&db, &tx, "chat-ceo", true, &json!({ "request_id": rej_id, "action": "reject" })).is_err());
        let rej = review_employee_request(&db, &tx, "chat-ceo", true, &json!({
            "request_id": rej_id, "action": "reject", "ceo_note": "Rebalance existing queue first."
        })).unwrap();
        assert_eq!(rej["decision"], json!("rejected_by_ceo"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
