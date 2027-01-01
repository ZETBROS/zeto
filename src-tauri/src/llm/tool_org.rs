use super::*;
use crate::server::org_finance::{compute_finance_summary, finance_lock, record_finance_entry};
use crate::server::org_governance::{
    compute_wgo_snapshot, create_org_proposal, is_org_chat_record, org_state_lock,
};

fn matches_finance_label(raw: &str) -> bool {
    let low = raw.trim().to_ascii_lowercase();
    low.contains("accountant")
        || low.contains("finance")
        || low.contains("bookkeep")
        || low.contains("cfo")
        || low.contains("controller")
}

pub(super) fn is_finance_node_id(db: &ZetoDb, node_id: &str, org_role: &str) -> bool {
    if matches_finance_label(org_role) || matches_finance_label(node_id) {
        return true;
    }
    if node_id.trim().is_empty() {
        return false;
    }
    let Some(Value::Array(nodes)) = db.get_kv("my_org_v1").ok().flatten() else {
        return false;
    };
    nodes.iter().any(|n| {
        if n.get("id").and_then(|v| v.as_str()) != Some(node_id.trim()) {
            return false;
        }
        let title = n.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let role = n.get("role").and_then(|v| v.as_str()).unwrap_or("");
        matches_finance_label(title) || matches_finance_label(role)
    })
}

pub(super) fn resolve_org_prompt_role(db: &ZetoDb, chat_id: &str) -> (String, super::prompts::OrgRoleKind) {
    let chat = db.get_chat(chat_id).ok().flatten();
    let node_id = chat
        .as_ref()
        .and_then(|c| c.get("orgNodeId").and_then(|v| v.as_str()))
        .unwrap_or("")
        .trim();
    let org_role = chat
        .as_ref()
        .and_then(|c| c.get("orgRole").and_then(|v| v.as_str()))
        .unwrap_or("")
        .trim();
    if let Some(Value::Array(nodes)) = db.get_kv("my_org_v1").ok().flatten() {
        let matched = if !node_id.is_empty() {
            nodes.iter().find(|n| n.get("id").and_then(|v| v.as_str()) == Some(node_id))
        } else {
            nodes.iter().find(|n| n.get("parentId").map(|v| v.is_null()).unwrap_or(false))
        };
        if let Some(node) = matched {
            let title = node.get("title").and_then(|v| v.as_str()).unwrap_or("Employee").trim();
            let emp = node.get("employeeName").and_then(|v| v.as_str()).unwrap_or("").trim();
            let tier = node.get("tier").and_then(|v| v.as_str()).unwrap_or("worker").trim();
            let role = node.get("role").and_then(|v| v.as_str()).unwrap_or("").trim();
            let pid = node.get("parentId").and_then(|v| v.as_str()).unwrap_or("").trim();
            let reports_to = if pid.is_empty() {
                "You".to_string()
            } else {
                nodes
                    .iter()
                    .find(|p| p.get("id").and_then(|v| v.as_str()) == Some(pid))
                    .and_then(|p| p.get("title").and_then(|v| v.as_str()))
                    .unwrap_or(pid)
                    .to_string()
            };
            let emp_tag = if emp.is_empty() { String::new() } else { format!(" ({emp})") };
            let header = format!("You are {title}{emp_tag} [{tier}], reporting to {reports_to}.");
            let kind = if pid.is_empty() || org_role.eq_ignore_ascii_case("ceo") {
                super::prompts::OrgRoleKind::Ceo
            } else if matches_finance_label(title) || matches_finance_label(role) || matches_finance_label(node_id) {
                super::prompts::OrgRoleKind::Finance
            } else if tier.eq_ignore_ascii_case("manager") {
                super::prompts::OrgRoleKind::Manager
            } else {
                super::prompts::OrgRoleKind::Member
            };
            return (header, kind);
        }
    }
    let kind = if org_role.is_empty() || org_role.eq_ignore_ascii_case("ceo") {
        super::prompts::OrgRoleKind::Ceo
    } else if matches_finance_label(org_role) {
        super::prompts::OrgRoleKind::Finance
    } else {
        super::prompts::OrgRoleKind::Member
    };
    let header = match kind {
        super::prompts::OrgRoleKind::Ceo => "You are CEO [executive], reporting to You.".to_string(),
        _ => format!("You are {} inside My Org.", if org_role.is_empty() { "an employee" } else { org_role }),
    };
    (header, kind)
}

impl LlmService {
    pub(super) async fn execute_org_tool(
        &self,
        name: &str,
        args: &Value,
        chat_id: &str,
        step_id: &str,
        started: std::time::Instant,
    ) -> (Value, Value) {
        match name {
            "org_get_status" => {
                let mut snap = compute_wgo_snapshot(&self.db, self);
                let ceo_reqs = crate::server::org_requests::list_ceo_requests(&self.db);
                let pending_hire_reports = ceo_reqs
                    .iter()
                    .filter(|r| r.get("status").and_then(|v| v.as_str()) == Some("pending_ceo_review"))
                    .count();
                if let Some(obj) = snap.as_object_mut() {
                    obj.insert("ceoRequests".into(), Value::Array(ceo_reqs));
                }
                let working = snap
                    .get("running")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                let pending = snap
                    .get("proposals")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter(|p| p.get("status").and_then(|v| v.as_str()) == Some("pending"))
                            .count()
                    })
                    .unwrap_or(0);
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": "Checked org roster & spend",
                    "detail": format!("{working} active · {pending} pending approval · {pending_hire_reports} hire report(s)"),
                    "duration": format!("{}ms", started.elapsed().as_millis()),
                });
                (snap, step)
            }
            "org_get_finance" => {
                let snap = compute_wgo_snapshot(&self.db, self);
                let finance = snap.get("finance").cloned().unwrap_or_else(|| {
                    compute_finance_summary(&self.db, &std::collections::HashMap::new())
                });
                let pnl = finance
                    .pointer("/monthly/profitLoss")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": "Checked org revenue & spend ledger",
                    "detail": format!("Monthly P&L: ${pnl:.2}"),
                    "duration": format!("{}ms", started.elapsed().as_millis()),
                });
                (json!({ "ok": true, "finance": finance }), step)
            }
            "org_record_finance" => {
                let chat_opt = self.db.get_chat(chat_id).ok().flatten();
                let is_org_allowed = chat_opt
                    .as_ref()
                    .map(|c| is_org_chat_record(c))
                    .unwrap_or(false);
                if !is_org_allowed {
                    let result = json!({
                        "ok": false,
                        "error": "org_record_finance is restricted to the Finance / Accountant role inside My Org."
                    });
                    let step = json!({
                        "id": step_id,
                        "kind": "tool",
                        "label": "Blocked finance write outside My Org",
                        "detail": "Restricted to My Org",
                        "duration": format!("{}ms", started.elapsed().as_millis()),
                    });
                    return (result, step);
                }
                let node_id = chat_opt
                    .as_ref()
                    .and_then(|c| c.get("orgNodeId").and_then(|v| v.as_str()))
                    .unwrap_or("")
                    .trim();
                let org_role = chat_opt
                    .as_ref()
                    .and_then(|c| c.get("orgRole").and_then(|v| v.as_str()))
                    .unwrap_or("")
                    .trim();
                let is_finance_role = is_finance_node_id(&self.db, node_id, org_role);
                if !is_finance_role {
                    let result = json!({
                        "ok": false,
                        "blocked": true,
                        "error": "Only the Finance / Accountant employee may record ledger entries with org_record_finance. Route ledger updates to Finance / Accountant."
                    });
                    let step = json!({
                        "id": step_id,
                        "kind": "tool",
                        "label": "Blocked finance write (non-Finance role)",
                        "detail": "Requires Accountant / Finance role",
                        "duration": format!("{}ms", started.elapsed().as_millis()),
                    });
                    return (result, step);
                }
                let _guard = finance_lock().lock().await;
                let result = match record_finance_entry(&self.db, &self.events_tx, args, "Accountant") {
                    Ok(entry) => json!({
                        "ok": true,
                        "entry": entry,
                        "note": "Recorded in My Org / WGO Revenue & Spend ledger."
                    }),
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("entry");
                let cat = args.get("category").and_then(|v| v.as_str()).unwrap_or("Other");
                let amt = args
                    .get("amountUsd")
                    .or_else(|| args.get("amount_usd"))
                    .or_else(|| args.get("amount"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let ok = result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Recorded {kind} ({cat}): ${amt:.2}"),
                    "detail": if ok {
                        "Updated WGO Revenue & Spend graph"
                    } else {
                        result.get("error").and_then(|v| v.as_str()).unwrap_or("Failed")
                    },
                    "duration": format!("{}ms", started.elapsed().as_millis()),
                });
                (result, step)
            }
            "org_request_employee" => {
                let (_, role_kind) = resolve_org_prompt_role(&self.db, chat_id);
                let is_mgr_or_ceo = matches!(
                    role_kind,
                    super::prompts::OrgRoleKind::Ceo | super::prompts::OrgRoleKind::Manager
                );
                let _guard = org_state_lock().lock().await;
                let result = match crate::server::org_requests::submit_employee_request(
                    &self.db,
                    &self.events_tx,
                    chat_id,
                    is_mgr_or_ceo,
                    args,
                ) {
                    Ok(req) => json!({
                        "ok": true,
                        "status": "pending_ceo_review",
                        "request": req,
                        "note": "Submitted evidence-backed hire report to the CEO inbox for review. The CEO will approve low/medium-importance roles directly or escalate high/critical roles to the operator."
                    }),
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let ok = result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": "Submitted hire report to CEO",
                    "detail": if ok {
                        result.pointer("/request/importance").and_then(|v| v.as_str()).map(|imp| format!("Pending CEO review ({imp} importance)")).unwrap_or_else(|| "Pending CEO review".to_string())
                    } else {
                        result.get("error").and_then(|v| v.as_str()).unwrap_or("Failed").to_string()
                    },
                    "duration": format!("{}ms", started.elapsed().as_millis()),
                });
                (result, step)
            }
            "org_review_employee_request" => {
                let (_, role_kind) = resolve_org_prompt_role(&self.db, chat_id);
                let is_ceo = role_kind == super::prompts::OrgRoleKind::Ceo;
                let _guard = org_state_lock().lock().await;
                let result = match crate::server::org_requests::review_employee_request(
                    &self.db,
                    &self.events_tx,
                    chat_id,
                    is_ceo,
                    args,
                ) {
                    Ok(v) => v,
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let ok = result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let decision = result.get("decision").and_then(|v| v.as_str()).unwrap_or("failed");
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Reviewed hire request: {decision}"),
                    "detail": if ok {
                        result.pointer("/request/summary").and_then(|v| v.as_str()).unwrap_or("Updated").to_string()
                    } else {
                        result.get("error").and_then(|v| v.as_str()).unwrap_or("Failed").to_string()
                    },
                    "duration": format!("{}ms", started.elapsed().as_millis()),
                });
                (result, step)
            }
            "org_propose_action" => {
                let (_, role_kind) = resolve_org_prompt_role(&self.db, chat_id);
                let cat_check = args.get("category").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
                if cat_check == "agent_addition" && role_kind != super::prompts::OrgRoleKind::Ceo {
                    let result = json!({
                        "ok": false,
                        "error": "Managers cannot submit new-hire proposals directly to the operator. Submit an evidence-backed report to the CEO via `org_request_employee` instead."
                    });
                    let step = json!({
                        "id": step_id,
                        "kind": "tool",
                        "label": "Redirected hire proposal to CEO inbox",
                        "detail": "Use org_request_employee",
                        "duration": format!("{}ms", started.elapsed().as_millis()),
                    });
                    return (result, step);
                }
                let _guard = org_state_lock().lock().await;
                let result = match create_org_proposal(&self.db, &self.events_tx, args, chat_id) {
                    Ok(prop) => {
                        let auto_ok = prop.get("status").and_then(|v| v.as_str()) == Some("approved");
                        json!({
                            "ok": true,
                            "status": if auto_ok { "auto_approved" } else { "pending_operator_approval" },
                            "proposal": prop,
                            "note": if auto_ok {
                                "Auto-approved and applied per My Org Settings."
                            } else {
                                "Submitted to CEO Chat and WGO for operator approval. Briefly summarize the proposed role and ask You to open the approval card to review and approve or reject."
                            }
                        })
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let title = args
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("org action");
                let cat = args
                    .get("category")
                    .and_then(|v| v.as_str())
                    .unwrap_or("action");
                let auto_ok = result.get("status").and_then(|v| v.as_str()) == Some("auto_approved");
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("{} ({cat}): {title}", if auto_ok { "Auto-approved" } else { "Proposed" }),
                    "detail": if auto_ok {
                        "Applied via My Org Settings"
                    } else if result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                        "Awaiting operator approval in My Org / WGO"
                    } else {
                        result.get("error").and_then(|v| v.as_str()).unwrap_or("Failed")
                    },
                    "duration": format!("{}ms", started.elapsed().as_millis()),
                });
                (result, step)
            }
            "org_delegate_plugin_mcp" => {
                let caller_opt = self
                    .db
                    .get_chat(chat_id)
                    .ok()
                    .flatten()
                    .filter(|c| is_org_chat_record(c))
                    .and_then(|c| {
                        c.get("orgNodeId")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToString::to_string)
                    });
                let Some(caller_node_id) = caller_opt else {
                    let result = json!({
                        "ok": false,
                        "error": "org_delegate_plugin_mcp can only be called from a My Org thread assigned to an org role node."
                    });
                    let step = json!({
                        "id": step_id,
                        "kind": "tool",
                        "label": "Blocked plugin/MCP delegation outside My Org",
                        "detail": "Missing orgNodeId",
                        "duration": format!("{}ms", started.elapsed().as_millis()),
                    });
                    return (result, step);
                };
                let target_node_id = args
                    .get("target_node_id")
                    .or_else(|| args.get("targetNodeId"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                let action = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("grant");
                let item_ids: Vec<String> = args
                    .get("item_ids")
                    .or_else(|| args.get("itemIds"))
                    .or_else(|| args.get("plugin_mcp_ids"))
                    .or_else(|| args.get("pluginMcpIds"))
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(ToString::to_string)).collect())
                    .unwrap_or_default();
                let _guard = org_state_lock().lock().await;
                let result = match crate::server::org_plugins_mcp::delegate_plugin_mcp_access(
                    &self.db,
                    &self.events_tx,
                    &caller_node_id,
                    target_node_id,
                    &item_ids,
                    action,
                ) {
                    Ok(v) => v,
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let ok = result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Delegated plugins/MCP ({action}) → {target_node_id}"),
                    "detail": if ok {
                        format!("{} plugin/MCP item(s) assigned", result.get("pluginMcpIds").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0))
                    } else {
                        result.get("error").and_then(|v| v.as_str()).unwrap_or("Failed").to_string()
                    },
                    "duration": format!("{}ms", started.elapsed().as_millis()),
                });
                (result, step)
            }
            "org_assign_task" => {
                let caller = self.db.get_chat(chat_id).ok().flatten().filter(|c| is_org_chat_record(c)).and_then(|c| c.get("orgNodeId").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(ToString::to_string));
                let Some(caller_id) = caller else {
                    return (json!({ "ok": false, "error": "org_assign_task requires a My Org chat with orgNodeId." }), json!({ "id": step_id, "kind": "tool", "label": "Blocked org_assign_task", "detail": "Missing orgNodeId", "duration": format!("{}ms", started.elapsed().as_millis()) }));
                };
                let _guard = org_state_lock().lock().await;
                let res = match crate::server::org_handoff::assign_org_task(&self.db, &self.events_tx, &caller_id, args) {
                    Ok(v) => json!({ "ok": true, "task": v }),
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let ok = res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                (res.clone(), json!({ "id": step_id, "kind": "tool", "label": if ok { "Assigned org task" } else { "Task assignment denied" }, "detail": if ok { res.pointer("/task/title").and_then(|v| v.as_str()).unwrap_or("Created").to_string() } else { res.get("error").and_then(|v| v.as_str()).unwrap_or("Failed").to_string() }, "duration": format!("{}ms", started.elapsed().as_millis()) }))
            }
            "org_list_tasks" => {
                let viewer = self.db.get_chat(chat_id).ok().flatten().filter(|c| is_org_chat_record(c)).and_then(|c| c.get("orgNodeId").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(ToString::to_string)).unwrap_or_default();
                let res = match crate::server::org_handoff::list_org_tasks(&self.db, &viewer) {
                    Ok(tasks) => json!({ "ok": true, "tasks": tasks }),
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let count = res.get("tasks").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                (res, json!({ "id": step_id, "kind": "tool", "label": "Listed org tasks", "detail": format!("{count} visible task(s)"), "duration": format!("{}ms", started.elapsed().as_millis()) }))
            }
            "org_update_task" => {
                let caller = self.db.get_chat(chat_id).ok().flatten().filter(|c| is_org_chat_record(c)).and_then(|c| c.get("orgNodeId").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(ToString::to_string));
                let Some(caller_id) = caller else {
                    return (json!({ "ok": false, "error": "org_update_task requires a My Org chat with orgNodeId." }), json!({ "id": step_id, "kind": "tool", "label": "Blocked org_update_task", "detail": "Missing orgNodeId", "duration": format!("{}ms", started.elapsed().as_millis()) }));
                };
                let task_id = args.get("task_id").or_else(|| args.get("taskId")).and_then(|v| v.as_str()).unwrap_or("").trim();
                let status = args.get("status").and_then(|v| v.as_str()).unwrap_or("").trim();
                let summary = args.get("result_summary").or_else(|| args.get("resultSummary")).and_then(|v| v.as_str());
                let _guard = org_state_lock().lock().await;
                let res = match crate::server::org_handoff::update_org_task_status(&self.db, &self.events_tx, &caller_id, task_id, status, summary) {
                    Ok(v) => json!({ "ok": true, "task": v }),
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let ok = res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                (res.clone(), json!({ "id": step_id, "kind": "tool", "label": format!("Updated org task ({status})"), "detail": if ok { task_id.to_string() } else { res.get("error").and_then(|v| v.as_str()).unwrap_or("Failed").to_string() }, "duration": format!("{}ms", started.elapsed().as_millis()) }))
            }
            _ => {
                let result = json!({ "ok": false, "error": format!("Unknown org tool: {name}") });
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Unknown org tool: {name}"),
                    "detail": "",
                    "duration": format!("{}ms", started.elapsed().as_millis()),
                });
                (result, step)
            }
        }
    }
}

pub(super) fn org_tool_defs() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        (
            "org_get_status",
            "Inspect the My Org roster, live working employees, token/estimated cost spend, governance proposals, and pending Manager hire reports (`ceoRequests`).",
            json!({ "type": "object", "properties": {} }),
        ),
        (
            "org_get_finance",
            "Inspect the My Org Revenue, Profit/Loss, category spend breakdown, and Accountant ledger (weekly & monthly).",
            json!({ "type": "object", "properties": {} }),
        ),
        (
            "org_record_finance",
            "Accountant / Finance tool: add a revenue or spend entry (including custom spend categories or employee salary costs) to the WGO Revenue & Spend graph.",
            json!({
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["revenue", "spend"], "description": "Entry type: 'revenue' or 'spend'." },
                    "category": { "type": "string", "description": "Category name (e.g. 'API / Compute', 'Marketing', 'Promo', 'Payroll / Salaries', 'Client Revenue', or any new custom category)." },
                    "amountUsd": { "type": "number", "description": "Positive amount in USD (e.g. 240.50)." },
                    "description": { "type": "string", "description": "Brief line-item note." },
                    "employeeId": { "type": "string", "description": "Optional org node ID if this spend is attributed to a specific employee." },
                    "date": { "type": "string", "description": "Optional YYYY-MM-DD date (defaults to today)." }
                },
                "required": ["kind", "category", "amountUsd"]
            }),
        ),
        (
            "org_request_employee",
            "Manager tool: submit an evidence-backed employee hire report to the CEO inbox. Call `list_available_models` first. The CEO approves low/medium-importance roles directly or escalates high/critical (or manager/specialist/reviewer/legal/finance/security/cost>=$100) roles to the operator.",
            json!({
                "type": "object",
                "properties": {
                    "importance": { "type": "string", "enum": ["low", "medium", "high", "critical"], "description": "Estimated role importance (server enforces minimum floors for sensitive tiers/domains/cost)." },
                    "node": { "type": "object", "description": "Full employee spec: {parentId,employeeName,title,role,tier,modelId,reasoning,responsibilities,permissionLevel:'sandbox'|'standard',pluginMcpIds?:string[]}." },
                    "report": { "type": "object", "description": "Required evidence: {justification (>=20 chars), currentWorkload (>=15 chars), expectedDeliverables (>=15 chars), alternativesConsidered (>=15 chars), estimatedCost, duration}." }
                },
                "required": ["importance", "node", "report"]
            }),
        ),
        (
            "org_review_employee_request",
            "CEO-only tool: review a pending Manager hire report from `org_get_status.ceoRequests`. `approve_direct` works only for low/medium importance (or if auto-approve recruit is enabled); high/critical roles must use `escalate_to_operator`.",
            json!({
                "type": "object",
                "properties": {
                    "request_id": { "type": "string", "description": "Exact ID from `ceoRequests`." },
                    "action": { "type": "string", "enum": ["approve_direct", "escalate_to_operator", "reject"] },
                    "ceo_note": { "type": "string", "description": "CEO review summary (required for `reject`)." }
                },
                "required": ["request_id", "action"]
            }),
        ),
        (
            "org_propose_action",
            "Submit an approval proposal shown in both CEO Chat and WGO for firing/changing employees, payments, rules changes, promos, marketing, or CEO-initiated hires (Managers must use `org_request_employee` for new hires). Call `list_available_models` first for hire/swap specs.",
            json!({
                "type": "object",
                "properties": {
                    "category": { "type": "string", "enum": ["agent_addition", "agent_deletion", "agent_change", "payment", "rules_change", "promo", "marketing"] },
                    "title": { "type": "string", "description": "Short summary of the proposed action." },
                    "requested_by": { "type": "string", "description": "Role requesting this action (e.g. Engineering Manager, CEO)." },
                    "rationale": { "type": "string", "description": "Why this action is recommended, including cost/spend or performance evidence." },
                    "estimated_cost": { "type": "string", "description": "Estimated budget/cost impact (e.g. 'API usage only' or '$500/mo')." },
                    "payload": { "type": "object", "description": "For agent_addition pass {node:{parentId,employeeName,title,role,tier,modelId,reasoning,responsibilities,permissionLevel:'sandbox'|'standard',pluginMcpIds?:string[]}}; for agent_change pass {nodeId,patch:{...}}; for agent_deletion pass {nodeId}; for rules_change pass {rules:{...}}." }
                },
                "required": ["category", "title", "rationale"]
            }),
        ),
        (
            "org_delegate_plugin_mcp",
            "Grant, revoke, or replace Plugin / MCP access on a direct report one level below your org node. Only items you hold can be passed down, and revokes cascade to descendants.",
            json!({
                "type": "object",
                "properties": {
                    "target_node_id": { "type": "string", "description": "Exact org node ID of a direct report below your node." },
                    "item_ids": { "type": "array", "items": { "type": "string" }, "description": "Plugin or MCP server IDs from Included Org Plugins / MCP." },
                    "action": { "type": "string", "enum": ["grant", "revoke", "set"], "description": "Default 'grant'." }
                },
                "required": ["target_node_id", "item_ids"]
            }),
        ),
        (
            "org_assign_task",
            "Assign a task top-down inside My Org (CEO -> anyone, Manager -> descendants only). Optionally syncs a linked Kanban card in Todo.",
            json!({
                "type": "object",
                "properties": {
                    "assigneeNodeId": { "type": "string", "description": "Target employee node ID below your reporting line." },
                    "title": { "type": "string" },
                    "description": { "type": "string" },
                    "priority": { "type": "string", "enum": ["low", "medium", "high", "critical"] },
                    "syncKanban": { "type": "boolean", "description": "If true, creates a linked Kanban card in Todo." }
                },
                "required": ["assigneeNodeId", "title"]
            }),
        ),
        (
            "org_list_tasks",
            "List My Org tasks visible to your role (CEO sees all, Manager sees own + subtree, Worker sees own only).",
            json!({ "type": "object", "properties": {} }),
        ),
        (
            "org_update_task",
            "Update status and result summary for an org task within your scope (queued, in_progress, review, blocked, done, cancelled).",
            json!({
                "type": "object",
                "properties": {
                    "taskId": { "type": "string" },
                    "status": { "type": "string", "enum": ["queued", "in_progress", "review", "blocked", "done", "cancelled"] },
                    "resultSummary": { "type": "string" }
                },
                "required": ["taskId", "status"]
            }),
        ),
    ]
}
