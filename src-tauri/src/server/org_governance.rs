use super::org::{validate_org_nodes, ORG_KV_KEY};
use super::org_finance::{
    compute_finance_summary, estimate_cost_usd_with_rates, extract_iso_date,
    load_finance_entries, load_model_pricing,
};
#[cfg(test)]
use super::org_finance::ORG_MODEL_PRICING_KV_KEY;
use super::{err_json, ok_json, AppState};
use crate::db::{now_local_stamp, ZetoDb};
use crate::llm::LlmService;
use axum::extract::{Path as AxPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{Datelike, Duration, Local, NaiveDate};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use tokio::sync::{broadcast, Mutex};

pub(crate) const ORG_PROPOSALS_KV_KEY: &str = "my_org_proposals_v1";
pub(crate) const ORG_RULES_KV_KEY: &str = "my_org_rules_v1";
const ORG_MAX_PROPOSALS: usize = 120;

pub(crate) const APPROVAL_CATEGORIES: &[&str] = &[
    "agent_addition",
    "agent_deletion",
    "agent_change",
    "payment",
    "rules_change",
    "promo",
    "marketing",
];

pub(crate) fn org_state_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn load_proposals(db: &ZetoDb) -> Vec<Value> {
    db.get_kv(ORG_PROPOSALS_KV_KEY)
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

fn save_proposals(db: &ZetoDb, list: &[Value]) -> Result<(), String> {
    let trimmed: Vec<Value> = list.iter().take(ORG_MAX_PROPOSALS).cloned().collect();
    db.set_kv(ORG_PROPOSALS_KV_KEY, &Value::Array(trimmed))
}

fn load_rules(db: &ZetoDb) -> Value {
    db.get_kv(ORG_RULES_KV_KEY)
        .ok()
        .flatten()
        .filter(|v| v.is_object())
        .unwrap_or_else(|| {
            json!({
                "ceoPillars": ["Law / Legal", "Competitors", "Marketing", "Progress", "Revenue", "Profit"],
                "approvalCategories": APPROVAL_CATEGORIES,
                "managerAutonomy": "Managers may request recruiting or firing workers under CEO permission and propose swapping underperforming or high-cost employees based on spend.",
                "updatedAt": ""
            })
        })
}

fn truncate_preview(s: &str, max_chars: usize) -> String {
    let flat: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    for (idx, ch) in flat.chars().enumerate() {
        if idx >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

pub(crate) fn is_org_chat_record(chat: &Value) -> bool {
    if chat.get("id").and_then(|v| v.as_str()) == Some("head-assistant") {
        return false;
    }
    chat.get("isOrgChat").and_then(|v| v.as_bool()) == Some(true)
}

pub(crate) fn is_non_ceo_org_chat(id: &str, chat: &Value) -> bool {
    if !is_org_chat_record(chat) {
        return false;
    }
    let is_agent = id.starts_with("agent-")
        || chat.get("isAgentChat").and_then(|v| v.as_bool()).unwrap_or(false);
    let org_role = chat.get("orgRole").and_then(|v| v.as_str()).unwrap_or("").trim();
    is_agent || (!org_role.is_empty() && !org_role.eq_ignore_ascii_case("ceo"))
}

fn match_employee_node_id(nodes: &[Value], name_or_id: &str) -> Option<String> {
    let needle = name_or_id.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    for n in nodes {
        let id = n.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
        let emp = n.get("employeeName").and_then(|v| v.as_str()).unwrap_or("").trim();
        let title = n.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
        if (!id.is_empty() && id.eq_ignore_ascii_case(&needle))
            || (!emp.is_empty() && emp.eq_ignore_ascii_case(&needle))
            || (!title.is_empty() && title.eq_ignore_ascii_case(&needle))
        {
            return Some(id.to_string());
        }
    }
    None
}

fn round4(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 10_000.0).round() / 10_000.0
}

#[derive(Default)]
struct EmployeeAcc {
    status: &'static str,
    active_task: String,
    weekly_tokens: u64,
    monthly_tokens: u64,
    total_tokens: u64,
    weekly_api_cost: f64,
    monthly_api_cost: f64,
    total_api_cost: f64,
    weekly_manual_cost: f64,
    monthly_manual_cost: f64,
    total_manual_cost: f64,
    message_count: usize,
}

pub(crate) fn compute_wgo_snapshot(db: &ZetoDb, llm: &LlmService) -> Value {
    let active_turns = llm.list_active_work_snapshot();
    compute_wgo_snapshot_from_active(db, &active_turns)
}

pub(crate) fn compute_wgo_snapshot_from_active(db: &ZetoDb, active_turns: &[Value]) -> Value {
    let today = Local::now().date_naive();
    let week_start = today - Duration::days(6);
    let month_start = NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today);

    let active_by_chat: HashMap<String, Value> = active_turns
        .iter()
        .filter_map(|t| {
            let cid = t.get("chatId").and_then(|v| v.as_str())?.to_string();
            Some((cid, t.clone()))
        })
        .collect();

    let (pricing_rates, default_pricing_rate) = load_model_pricing(db);
    let org_nodes: Vec<Value> = db
        .get_kv(ORG_KV_KEY)
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();

    let ceo_node_id: String = org_nodes
        .iter()
        .find(|n| n.get("parentId").map(|v| v.is_null()).unwrap_or(false))
        .and_then(|n| n.get("id").and_then(|v| v.as_str()))
        .unwrap_or("ceo")
        .to_string();
    let ceo_employee_name: String = org_nodes
        .iter()
        .find(|n| n.get("parentId").map(|v| v.is_null()).unwrap_or(false))
        .and_then(|n| n.get("employeeName").and_then(|v| v.as_str()))
        .unwrap_or("")
        .trim()
        .to_string();
    let mut node_emp_names: HashMap<String, String> = HashMap::new();
    for n in &org_nodes {
        if let Some(id) = n.get("id").and_then(|v| v.as_str()) {
            let emp = n.get("employeeName").and_then(|v| v.as_str()).unwrap_or("").trim();
            if !emp.is_empty() {
                node_emp_names.insert(id.to_string(), emp.to_string());
            }
        }
    }

    let mut emp_acc: HashMap<String, EmployeeAcc> = HashMap::new();
    for n in &org_nodes {
        if let Some(id) = n.get("id").and_then(|v| v.as_str()) {
            emp_acc.insert(id.to_string(), EmployeeAcc::default());
        }
    }

    let chats = db.list_chats().unwrap_or_default();
    let mut working_agents: Vec<Value> = Vec::new();
    let mut seen_working_keys: HashSet<String> = HashSet::new();
    let mut conversations: Vec<Value> = Vec::new();
    let mut running_items: Vec<Value> = Vec::new();
    let mut agent_spend: Vec<Value> = Vec::new();
    let mut api_cost_by_date: HashMap<String, f64> = HashMap::new();

    for chat in &chats {
        if chat.get("archived").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        // Strict My Org isolation: WGO never includes personal standalone chats or Main Assistant.
        if !is_org_chat_record(chat) {
            continue;
        }
        let cid = chat.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if cid.is_empty() {
            continue;
        }
        let title = chat.get("title").and_then(|v| v.as_str()).unwrap_or("Org · Task").to_string();
        let is_agent_chat = chat.get("isAgentChat").and_then(|v| v.as_bool()).unwrap_or(false)
            || cid.starts_with("agent-");
        let org_role = chat.get("orgRole").and_then(|v| v.as_str()).unwrap_or("").trim();
        let is_ceo_thread = !is_agent_chat
            && (org_role.is_empty() || org_role.eq_ignore_ascii_case("ceo"));
        let agent_name = chat
            .get("agentName")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("CEO")
            .to_string();
        let agent_emoji = chat.get("agentEmoji").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let model_id = chat.get("modelId").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let reasoning = chat.get("reasoningEffort").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let active_snap = active_by_chat.get(&cid);
        let is_running = active_snap.is_some();

        let target_node_id = chat
            .get("orgNodeId")
            .and_then(|v| v.as_str())
            .map(ToString::to_string)
            .or_else(|| if is_ceo_thread { Some(ceo_node_id.clone()) } else { match_employee_node_id(&org_nodes, &agent_name) });

        let msgs = chat.get("messages").and_then(|v| v.as_array());
        let msg_count = msgs.map(|a| a.len()).unwrap_or(0);
        let mut thinking_tokens: u64 = 0;
        let mut answer_tokens: u64 = 0;
        let mut chat_api_cost: f64 = 0.0;
        let mut sub_agent_count: usize = 0;
        let mut last_preview = String::new();
        let mut last_author = String::new();

        if let Some(arr) = msgs {
            for m in arr {
                let mt = m.get("thinkingTokens").and_then(|v| v.as_u64()).unwrap_or(0);
                let ma = m.get("answerTokens").and_then(|v| v.as_u64()).unwrap_or(0);
                let msg_tok = mt + ma;
                thinking_tokens += mt;
                answer_tokens += ma;

                let msg_model = m
                    .get("modelId")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(&model_id);
                let msg_cost = estimate_cost_usd_with_rates(msg_model, msg_tok, &pricing_rates, default_pricing_rate);
                chat_api_cost += msg_cost;
                let msg_date = m
                    .get("sentAt")
                    .and_then(|v| v.as_str())
                    .and_then(extract_iso_date);
                let msg_date_str = msg_date.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();

                if msg_cost > 0.0 {
                    *api_cost_by_date.entry(msg_date_str.clone()).or_insert(0.0) += msg_cost;
                }
                if let Some(ref nid) = target_node_id {
                    let acc = emp_acc.entry(nid.clone()).or_default();
                    acc.total_tokens += msg_tok;
                    acc.total_api_cost += msg_cost;
                    acc.message_count += 1;
                    if let Some(md) = msg_date {
                        if md >= week_start && md <= today {
                            acc.weekly_tokens += msg_tok;
                            acc.weekly_api_cost += msg_cost;
                        }
                        if md >= month_start && md <= today {
                            acc.monthly_tokens += msg_tok;
                            acc.monthly_api_cost += msg_cost;
                        }
                    }
                }

                // Attribute embedded sub-agent token/cost spend to matching org employees.
                if let Some(sas) = m.get("subAgents").and_then(|v| v.as_array()) {
                    sub_agent_count += sas.len();
                    for sa in sas {
                        let st_tok = sa.get("thinkingTokens").and_then(|v| v.as_u64()).unwrap_or(0)
                            + sa.get("answerTokens").and_then(|v| v.as_u64()).unwrap_or(0);
                        let sa_total = sa.get("totalTokens").and_then(|v| v.as_u64()).unwrap_or(st_tok);
                        let sa_model = sa.get("modelId").and_then(|v| v.as_str()).unwrap_or(&model_id);
                        let sa_cost = estimate_cost_usd_with_rates(sa_model, sa_total, &pricing_rates, default_pricing_rate);
                        let sa_date = sa
                            .get("sentAt")
                            .or_else(|| sa.get("startedAt"))
                            .and_then(|v| v.as_str())
                            .and_then(extract_iso_date)
                            .or(msg_date);
                        if sa_cost > 0.0 {
                            let sa_date_key = sa_date.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();
                            *api_cost_by_date.entry(sa_date_key).or_insert(0.0) += sa_cost;
                        }
                        let sa_name = sa
                            .get("name")
                            .or_else(|| sa.get("id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        if let Some(emp_id) = match_employee_node_id(&org_nodes, sa_name) {
                            let acc = emp_acc.entry(emp_id).or_default();
                            acc.total_tokens += sa_total;
                            acc.total_api_cost += sa_cost;
                            if let Some(sd) = sa_date {
                                if sd >= week_start && sd <= today {
                                    acc.weekly_tokens += sa_total;
                                    acc.weekly_api_cost += sa_cost;
                                }
                                if sd >= month_start && sd <= today {
                                    acc.monthly_tokens += sa_total;
                                    acc.monthly_api_cost += sa_cost;
                                }
                            }
                        }
                    }
                }
            }
            if let Some(last) = arr.last() {
                last_preview = truncate_preview(last.get("text").and_then(|v| v.as_str()).unwrap_or(""), 140);
                last_author = last
                    .get("author")
                    .or_else(|| last.get("role"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
            }
        }

        let total_tokens = thinking_tokens + answer_tokens;
        let est_cost = round4(chat_api_cost);

        let mut active_work = String::new();
        if let Some(snap) = active_snap {
            let step = snap.get("currentStep").and_then(|v| v.as_str()).unwrap_or("");
            let prompt = snap.get("userPrompt").and_then(|v| v.as_str()).unwrap_or("");
            active_work = if !step.is_empty() {
                truncate_preview(step, 120)
            } else {
                truncate_preview(prompt, 120)
            };
            if let Some(sas) = snap.get("subAgents").and_then(|v| v.as_array()) {
                sub_agent_count = sub_agent_count.max(sas.len());
                for sa in sas {
                    if sa.get("status").and_then(|v| v.as_str()) == Some("running") {
                        let sa_id = sa.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let sa_name = sa.get("name").and_then(|v| v.as_str()).unwrap_or("Employee");
                        let key = format!("sa:{cid}:{sa_id}");
                        if seen_working_keys.insert(key) {
                            let sa_step = sa
                                .get("steps")
                                .and_then(|v| v.as_array())
                                .and_then(|a| a.last())
                                .and_then(|s| s.get("label").and_then(|v| v.as_str()))
                                .unwrap_or("");
                            let sa_task = sa
                                .get("question")
                                .or_else(|| sa.get("task"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            let sa_model = sa.get("modelId").and_then(|v| v.as_str()).unwrap_or(&model_id);
                            let task_preview = truncate_preview(if !sa_task.is_empty() { sa_task } else { &title }, 120);
                            let step_preview = truncate_preview(if !sa_step.is_empty() { sa_step } else { "Working…" }, 100);
                            if let Some(emp_id) = match_employee_node_id(&org_nodes, sa_name) {
                                let acc = emp_acc.entry(emp_id).or_default();
                                acc.status = "running";
                                acc.active_task = task_preview.clone();
                            }
                            let item = json!({
                                "id": sa_id,
                                "chatId": cid,
                                "parentChatId": cid,
                                "name": sa_name,
                                "emoji": sa.get("emoji").and_then(|v| v.as_str()).unwrap_or(""),
                                "modelId": sa_model,
                                "reasoningEffort": sa.get("reasoningEffort").and_then(|v| v.as_str()).unwrap_or(""),
                                "kind": "subagent",
                                "isCeo": false,
                                "canDirectChat": false,
                                "workingOn": task_preview,
                                "currentStep": step_preview,
                                "totalTokens": 0,
                                "estimatedCostUsd": 0.0,
                            });
                            working_agents.push(item.clone());
                            running_items.push(item);
                        }
                    }
                }
            }
        }

        if is_running {
            if let Some(ref nid) = target_node_id {
                let acc = emp_acc.entry(nid.clone()).or_default();
                acc.status = "running";
                acc.active_task = if !active_work.is_empty() {
                    active_work.clone()
                } else {
                    truncate_preview(&title, 100)
                };
            }
            let key = format!("chat:{cid}");
            if seen_working_keys.insert(key) {
                let emp_name_display = if is_ceo_thread {
                    ceo_employee_name.clone()
                } else {
                    target_node_id
                        .as_ref()
                        .and_then(|id| node_emp_names.get(id))
                        .cloned()
                        .unwrap_or_default()
                };
                let item = json!({
                    "id": cid,
                    "chatId": cid,
                    "parentChatId": Value::Null,
                    "name": if is_ceo_thread { "CEO".to_string() } else { agent_name.clone() },
                    "employeeName": emp_name_display,
                    "emoji": agent_emoji,
                    "modelId": model_id,
                    "reasoningEffort": reasoning,
                    "kind": if is_ceo_thread { "ceo" } else { "agent" },
                    "isCeo": is_ceo_thread,
                    "canDirectChat": is_ceo_thread,
                    "workingOn": truncate_preview(&title, 100),
                    "currentStep": if !active_work.is_empty() { active_work.clone() } else { "Running…".to_string() },
                    "totalTokens": total_tokens,
                    "estimatedCostUsd": est_cost,
                });
                working_agents.push(item.clone());
                running_items.push(item);
            }
        }

        agent_spend.push(json!({
            "chatId": cid,
            "name": agent_name,
            "title": title,
            "modelId": model_id,
            "reasoningEffort": reasoning,
            "status": if is_running { "running" } else { "idle" },
            "thinkingTokens": thinking_tokens,
            "answerTokens": answer_tokens,
            "totalTokens": total_tokens,
            "estimatedCostUsd": est_cost,
            "messageCount": msg_count,
            "canDirectChat": is_ceo_thread,
        }));

        let act_emp_name = if is_ceo_thread {
            ceo_employee_name.clone()
        } else {
            target_node_id
                .as_ref()
                .and_then(|id| node_emp_names.get(id))
                .cloned()
                .unwrap_or_default()
        };
        conversations.push(json!({
            "id": cid,
            "title": title,
            "isOrgChat": true,
            "isAgentChat": is_agent_chat,
            "isCeo": is_ceo_thread,
            "canDirectChat": is_ceo_thread,
            "agentName": agent_name,
            "employeeName": act_emp_name,
            "agentEmoji": agent_emoji,
            "modelId": model_id,
            "reasoningEffort": reasoning,
            "status": if is_running { "running" } else { "idle" },
            "messageCount": msg_count,
            "lastMessagePreview": last_preview,
            "lastAuthor": last_author,
            "lastUsedAt": chat.get("lastUsedAt").and_then(|v| v.as_str()).unwrap_or(""),
            "thinkingTokens": thinking_tokens,
            "answerTokens": answer_tokens,
            "totalTokens": total_tokens,
            "estimatedCostUsd": est_cost,
            "subAgentCount": sub_agent_count,
            "activeWork": active_work,
        }));
    }

    // Fold manual Accountant spend entries tagged with `employeeId` into per-employee salary totals.
    for entry in load_finance_entries(db) {
        if entry.get("kind").and_then(|v| v.as_str()) != Some("spend") {
            continue;
        }
        let Some(raw_emp_id) = entry.get("employeeId").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) else {
            continue;
        };
        let resolved_emp_id = match_employee_node_id(&org_nodes, raw_emp_id)
            .unwrap_or_else(|| raw_emp_id.trim().to_string());
        let amount = entry.get("amountUsd").and_then(|v| v.as_f64()).unwrap_or(0.0);
        if !amount.is_finite() || amount <= 0.0 {
            continue;
        }
        let entry_date = entry
            .get("date")
            .and_then(|v| v.as_str())
            .and_then(extract_iso_date);
        let acc = emp_acc.entry(resolved_emp_id).or_default();
        acc.total_manual_cost += amount;
        if let Some(ed) = entry_date {
            if ed >= week_start && ed <= today {
                acc.weekly_manual_cost += amount;
            }
            if ed >= month_start && ed <= today {
                acc.monthly_manual_cost += amount;
            }
        }
    }

    // Build employee title lookup for Reports To column.
    let mut node_titles: HashMap<String, String> = HashMap::new();
    for n in &org_nodes {
        if let Some(id) = n.get("id").and_then(|v| v.as_str()) {
            let t = n.get("title").and_then(|v| v.as_str()).unwrap_or(id);
            node_titles.insert(id.to_string(), t.to_string());
        }
    }

    let employees: Vec<Value> = org_nodes
        .iter()
        .map(|n| {
            let id = n.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let pid = n.get("parentId").and_then(|v| v.as_str());
            let is_ceo = pid.is_none();
            let reports_to = match pid {
                Some(p) => node_titles.get(p).cloned().unwrap_or_else(|| p.to_string()),
                None => "You".to_string(),
            };
            let acc = emp_acc.get(&id);
            let weekly_cost = acc.map(|a| a.weekly_api_cost + a.weekly_manual_cost).unwrap_or(0.0);
            let monthly_cost = acc.map(|a| a.monthly_api_cost + a.monthly_manual_cost).unwrap_or(0.0);
            let total_cost = acc.map(|a| a.total_api_cost + a.total_manual_cost).unwrap_or(0.0);
            json!({
                "id": id,
                "parentId": pid.map(|s| json!(s)).unwrap_or(Value::Null),
                "employeeName": n.get("employeeName").and_then(|v| v.as_str()).unwrap_or(""),
                "title": n.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled"),
                "role": n.get("role").and_then(|v| v.as_str()).unwrap_or(""),
                "tier": n.get("tier").and_then(|v| v.as_str()).unwrap_or("worker"),
                "reportsTo": reports_to,
                "modelId": n.get("modelId").and_then(|v| v.as_str()).unwrap_or(""),
                "reasoning": n.get("reasoning").and_then(|v| v.as_str()).unwrap_or(""),
                "permissionLevel": n.get("permissionLevel").and_then(|v| v.as_str()).unwrap_or("standard"),
                "isCeo": is_ceo,
                "canDirectChat": is_ceo,
                "status": acc.map(|a| if a.status == "running" { "running" } else { "idle" }).unwrap_or("idle"),
                "activeTask": acc.map(|a| a.active_task.as_str()).unwrap_or(""),
                "weeklyTokens": acc.map(|a| a.weekly_tokens).unwrap_or(0),
                "monthlyTokens": acc.map(|a| a.monthly_tokens).unwrap_or(0),
                "totalTokens": acc.map(|a| a.total_tokens).unwrap_or(0),
                "weeklyApiCostUsd": round4(acc.map(|a| a.weekly_api_cost).unwrap_or(0.0)),
                "monthlyApiCostUsd": round4(acc.map(|a| a.monthly_api_cost).unwrap_or(0.0)),
                "weeklyManualCostUsd": round4(acc.map(|a| a.weekly_manual_cost).unwrap_or(0.0)),
                "monthlyManualCostUsd": round4(acc.map(|a| a.monthly_manual_cost).unwrap_or(0.0)),
                "weeklyCostUsd": round4(weekly_cost),
                "monthlyCostUsd": round4(monthly_cost),
                "totalCostUsd": round4(total_cost),
                "messageCount": acc.map(|a| a.message_count).unwrap_or(0),
            })
        })
        .collect();

    conversations.sort_by(|a, b| {
        let ra = a.get("status").and_then(|v| v.as_str()) == Some("running");
        let rb = b.get("status").and_then(|v| v.as_str()) == Some("running");
        rb.cmp(&ra)
    });

    agent_spend.sort_by(|a, b| {
        let ta = a.get("totalTokens").and_then(|v| v.as_u64()).unwrap_or(0);
        let tb = b.get("totalTokens").and_then(|v| v.as_u64()).unwrap_or(0);
        tb.cmp(&ta)
    });
    agent_spend.truncate(40);

    let mut proposals = load_proposals(db);
    proposals.sort_by(|a, b| {
        let pa = a.get("status").and_then(|v| v.as_str()) == Some("pending");
        let pb = b.get("status").and_then(|v| v.as_str()) == Some("pending");
        pb.cmp(&pa)
    });

    let nodes = db.get_kv(ORG_KV_KEY).ok().flatten().unwrap_or(Value::Null);
    let finance = compute_finance_summary(db, &api_cost_by_date);

    json!({
        "ok": true,
        "workingAgents": working_agents,
        "running": running_items,
        "activities": conversations,
        "conversations": conversations,
        "employees": employees,
        "agentSpend": agent_spend,
        "finance": finance,
        "proposals": proposals,
        "rules": load_rules(db),
        "nodes": nodes,
    })
}

pub(crate) fn create_org_proposal(
    db: &ZetoDb,
    events_tx: &broadcast::Sender<Value>,
    args: &Value,
    chat_id: &str,
) -> Result<Value, String> {
    let category = args
        .get("category")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !APPROVAL_CATEGORIES.contains(&category.as_str()) {
        return Err(format!(
            "Invalid category '{category}'. Expected one of: {}.",
            APPROVAL_CATEGORIES.join(", ")
        ));
    }
    let title = args
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if title.is_empty() || title.chars().count() > 240 {
        return Err("Proposal 'title' must be 1..=240 characters.".to_string());
    }
    let rationale = args
        .get("rationale")
        .or_else(|| args.get("reason"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if rationale.chars().count() > 2000 {
        return Err("Proposal 'rationale' exceeds 2000 characters.".to_string());
    }
    let requested_by = args
        .get("requested_by")
        .or_else(|| args.get("requestedBy"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("CEO")
        .to_string();
    let estimated_cost = args
        .get("estimated_cost")
        .or_else(|| args.get("estimatedCost"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let payload = super::org_settings::normalize_proposal_payload(db, &category, args.get("payload"))?;

    let mut prop = json!({
        "id": format!("prop-{}", uuid::Uuid::new_v4().simple()),
        "category": category,
        "title": title,
        "requestedBy": requested_by,
        "proposedBy": "CEO",
        "rationale": rationale,
        "estimatedCost": estimated_cost,
        "payload": payload,
        "status": "pending",
        "decisionNote": "",
        "chatId": chat_id,
        "createdAt": now_local_stamp(),
        "decidedAt": Value::Null,
    });
    let mut updated_nodes: Option<Vec<Value>> = None;
    if super::org_settings::should_auto_approve_proposal(db, &category) {
        if let Ok((nodes_opt, _)) = apply_approved_proposal(db, &prop) {
            updated_nodes = nodes_opt;
            if let Some(m) = prop.as_object_mut() {
                m.insert("status".into(), json!("approved"));
                m.insert("decisionNote".into(), json!("Auto-approved by My Org Settings"));
                m.insert("decidedAt".into(), json!(now_local_stamp()));
            }
        }
    }

    let mut list = load_proposals(db);
    list.insert(0, prop.clone());
    save_proposals(db, &list)?;
    let _ = events_tx.send(json!({ "type": "org_updated", "proposal": prop, "nodes": updated_nodes }));
    Ok(prop)
}

fn collect_subtree(nodes: &[Value], root_id: &str) -> HashSet<String> {
    let mut by_parent: HashMap<String, Vec<String>> = HashMap::new();
    for n in nodes {
        if let (Some(id), Some(pid)) = (
            n.get("id").and_then(|v| v.as_str()),
            n.get("parentId").and_then(|v| v.as_str()),
        ) {
            by_parent.entry(pid.to_string()).or_default().push(id.to_string());
        }
    }
    let mut drop_set = HashSet::new();
    let mut stack = vec![root_id.to_string()];
    while let Some(cur) = stack.pop() {
        if drop_set.insert(cur.clone()) {
            if let Some(children) = by_parent.get(&cur) {
                for ch in children {
                    stack.push(ch.clone());
                }
            }
        }
    }
    drop_set
}

fn opt_str_field(obj: &Value, k1: &str, k2: &str, default_val: &str) -> Result<String, String> {
    let raw = obj.get(k1).or_else(|| if k2.is_empty() { None } else { obj.get(k2) });
    match raw {
        None | Some(Value::Null) => Ok(default_val.to_string()),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(_) => Err(format!("Field '{k1}' must be a string.")),
    }
}

fn apply_approved_proposal(db: &ZetoDb, prop: &Value) -> Result<(Option<Vec<Value>>, Option<Value>), String> {
    let category = prop.get("category").and_then(|v| v.as_str()).unwrap_or("");
    let payload = prop.get("payload").unwrap_or(&Value::Null);

    match category {
        "agent_addition" => {
            let prev_val = db.get_kv(ORG_KV_KEY).ok().flatten();
            let mut nodes = prev_val
                .as_ref()
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default();
            if nodes.is_empty() {
                return Err("Organization roster is not saved yet; save My Org first.".to_string());
            }
            let src = payload.get("node").unwrap_or(payload);
            let parent_id = opt_str_field(src, "parentId", "", "")?;
            let parent_id = if parent_id.trim().is_empty() {
                opt_str_field(payload, "parentId", "", "")?
            } else {
                parent_id
            };
            let parent_id = parent_id.trim().to_string();
            if parent_id.is_empty() {
                return Err("agent_addition payload requires 'parentId'.".to_string());
            }
            let raw_id = opt_str_field(src, "id", "", "")?;
            let new_id = if raw_id.trim().is_empty() {
                format!("node-{}", &uuid::Uuid::new_v4().simple().to_string()[..8])
            } else {
                raw_id.trim().to_string()
            };
            let pm_ids = super::org_plugins_mcp::sanitize_plugin_mcp_id_list(src.get("pluginMcpIds").or_else(|| src.get("plugin_mcp_ids")))?;
            let perm = super::org_settings::clamp_org_permission(&opt_str_field(src, "permissionLevel", "permission_level", "standard")?);
            nodes.push(json!({
                "id": new_id, "parentId": parent_id, "permissionLevel": perm, "pluginMcpIds": pm_ids,
                "employeeName": opt_str_field(src, "employeeName", "employee_name", "")?,
                "title": opt_str_field(src, "title", "", "New Worker")?,
                "role": opt_str_field(src, "role", "", "Specialist Worker")?,
                "tier": opt_str_field(src, "tier", "", "worker")?,
                "modelId": opt_str_field(src, "modelId", "model_id", "")?,
                "reasoning": opt_str_field(src, "reasoning", "reasoning_effort", "")?,
                "responsibilities": opt_str_field(src, "responsibilities", "", "")?,
            }));
            let mut validated = validate_org_nodes(&Value::Array(nodes))?;
            let inc = super::org_plugins_mcp::load_included_plugin_mcp_ids(db);
            super::org_plugins_mcp::enforce_org_plugin_mcp_hierarchy(&mut validated, &inc);
            db.set_kv(ORG_KV_KEY, &Value::Array(validated.clone()))?; let _ = super::org_workspace::sync_org_workspace_layout(db);
            Ok((Some(validated), prev_val))
        }
        "agent_deletion" => {
            let prev_val = db.get_kv(ORG_KV_KEY).ok().flatten();
            let nodes = prev_val
                .as_ref()
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default();
            let target_id = opt_str_field(payload, "nodeId", "id", "")?;
            let target_id = target_id.trim();
            if target_id.is_empty() {
                return Err("agent_deletion payload requires 'nodeId'.".to_string());
            }
            let target = nodes
                .iter()
                .find(|n| n.get("id").and_then(|v| v.as_str()) == Some(target_id))
                .ok_or_else(|| format!("Node '{target_id}' not found in org."))?;
            if target.get("parentId").map(|v| v.is_null()).unwrap_or(true) {
                return Err("Root CEO node cannot be deleted.".to_string());
            }
            let drop_ids = collect_subtree(&nodes, target_id);
            let remaining: Vec<Value> = nodes
                .into_iter()
                .filter(|n| n.get("id").and_then(|v| v.as_str()).map(|id| !drop_ids.contains(id)).unwrap_or(false))
                .collect();
            let validated = validate_org_nodes(&Value::Array(remaining))?;
            db.set_kv(ORG_KV_KEY, &Value::Array(validated.clone()))?; let _ = super::org_workspace::sync_org_workspace_layout(db);
            Ok((Some(validated), prev_val))
        }
        "agent_change" => {
            let prev_val = db.get_kv(ORG_KV_KEY).ok().flatten();
            let mut nodes = prev_val
                .as_ref()
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default();
            let target_id = opt_str_field(payload, "nodeId", "id", "")?;
            let target_id = target_id.trim();
            if target_id.is_empty() {
                return Err("agent_change payload requires 'nodeId'.".to_string());
            }
            let patch = payload.get("patch").unwrap_or(payload);
            let mut found = false;
            for n in &mut nodes {
                if n.get("id").and_then(|v| v.as_str()) == Some(target_id) {
                    found = true;
                    let is_root = n.get("parentId").map(|p| p.is_null()).unwrap_or(true);
                    if let Some(m) = n.as_object_mut() {
                        for (src_k, dst_k) in [
                            ("employeeName", "employeeName"),
                            ("employee_name", "employeeName"),
                            ("title", "title"),
                            ("role", "role"),
                            ("tier", "tier"),
                            ("modelId", "modelId"),
                            ("model_id", "modelId"),
                            ("reasoning", "reasoning"),
                            ("reasoning_effort", "reasoning"),
                            ("responsibilities", "responsibilities"),
                            ("permissionLevel", "permissionLevel"),
                            ("permission_level", "permissionLevel"),
                            ("parentId", "parentId"),
                        ] {
                            if let Some(v) = patch.get(src_k) {
                                if dst_k == "parentId" && is_root {
                                    if !v.is_null() {
                                        return Err("Root CEO node cannot be reparented.".to_string());
                                    }
                                    continue;
                                }
                                if !v.is_string() && !(dst_k == "parentId" && v.is_null()) {
                                    return Err(format!("Field '{src_k}' must be a string."));
                                }
                                m.insert(dst_k.to_string(), v.clone());
                            }
                        }
                    }
                }
            }
            if !found {
                return Err(format!("Node '{target_id}' not found in org."));
            }
            let validated = validate_org_nodes(&Value::Array(nodes))?;
            db.set_kv(ORG_KV_KEY, &Value::Array(validated.clone()))?; let _ = super::org_workspace::sync_org_workspace_layout(db);
            Ok((Some(validated), prev_val))
        }
        "rules_change" => {
            if let Some(new_rules) = payload.get("rules").filter(|v| v.is_object()) {
                let mut cur = load_rules(db);
                if let (Some(cm), Some(nm)) = (cur.as_object_mut(), new_rules.as_object()) {
                    for (k, v) in nm {
                        match k.as_str() {
                            "ceoPillars" | "approvalCategories" => {
                                if !v.as_array().map(|a| a.iter().all(|x| x.is_string())).unwrap_or(false) {
                                    return Err(format!("Rule field '{k}' must be an array of strings."));
                                }
                                cm.insert(k.clone(), v.clone());
                            }
                            "managerAutonomy" => {
                                if !v.is_string() {
                                    return Err("Rule field 'managerAutonomy' must be a string.".to_string());
                                }
                                cm.insert(k.clone(), v.clone());
                            }
                            other => return Err(format!("Unknown rule field '{other}'.")),
                        }
                    }
                    cm.insert("updatedAt".into(), json!(now_local_stamp()));
                }
                db.set_kv(ORG_RULES_KV_KEY, &cur)?;
            }
            Ok((None, None))
        }
        _ => Ok((None, None)),
    }
}

pub(super) async fn get_wgo_api(State(st): State<AppState>) -> Response {
    ok_json(compute_wgo_snapshot(&st.db, &st.llm))
}

pub(super) async fn list_proposals_api(State(st): State<AppState>) -> Response {
    ok_json(json!({ "ok": true, "proposals": load_proposals(&st.db) }))
}

pub(super) async fn create_proposal_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let _guard = org_state_lock().lock().await;
    let chat_id = body.get("chatId").and_then(|v| v.as_str()).unwrap_or("");
    match create_org_proposal(&st.db, &st.events_tx, &body, chat_id) {
        Ok(prop) => (StatusCode::CREATED, Json(json!({ "ok": true, "proposal": prop }))).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID_PROPOSAL", e),
    }
}

pub(super) async fn decide_proposal_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let decision = body
        .get("decision")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if decision != "approve" && decision != "reject" {
        return err_json(
            StatusCode::BAD_REQUEST,
            "INVALID_DECISION",
            "Decision must be 'approve' or 'reject'.",
        );
    }
    let note = body
        .get("note")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .take(500)
        .collect::<String>();

    let _guard = org_state_lock().lock().await;
    let mut list = load_proposals(&st.db);
    let Some(idx) = list.iter().position(|p| p.get("id").and_then(|v| v.as_str()) == Some(id.as_str())) else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Proposal not found.");
    };
    if list[idx].get("status").and_then(|v| v.as_str()) != Some("pending") {
        return err_json(StatusCode::CONFLICT, "ALREADY_DECIDED", "Proposal was already decided.");
    }

    let mut updated_nodes: Option<Vec<Value>> = None;
    let mut prev_nodes_rollback: Option<Value> = None;
    if decision == "approve" {
        match apply_approved_proposal(&st.db, &list[idx]) {
            Ok((nodes_opt, prev_opt)) => {
                updated_nodes = nodes_opt;
                prev_nodes_rollback = prev_opt;
            }
            Err(e) => return err_json(StatusCode::BAD_REQUEST, "APPLY_FAILED", e),
        }
    }

    if let Some(m) = list[idx].as_object_mut() {
        m.insert("status".into(), json!(if decision == "approve" { "approved" } else { "rejected" }));
        m.insert("decisionNote".into(), json!(note));
        m.insert("decidedAt".into(), json!(now_local_stamp()));
    }
    let decided_prop = list[idx].clone();
    if let Err(e) = save_proposals(&st.db, &list) {
        if let Some(prev) = prev_nodes_rollback {
            let _ = st.db.set_kv(ORG_KV_KEY, &prev);
        }
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e);
    }

    let _ = st.events_tx.send(json!({
        "type": "org_updated",
        "proposal": decided_prop,
        "nodes": updated_nodes,
    }));

    ok_json(json!({
        "ok": true,
        "proposal": decided_prop,
        "nodes": updated_nodes,
    }))
}

#[cfg(test)]
#[path = "org_governance_tests.rs"]
mod tests;
