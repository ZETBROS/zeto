use crate::credentials;
use crate::db::ZetoDb;
use chrono::Local;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

mod execution;
mod node_runner;

use self::node_runner::run_single_node;
pub use self::execution::{
    constant_time_eq, cron_field_matches, dispatch_app_event, execute_workflow,
    execute_workflow_with_ceiling, hmac_sha256_hex, next_schedule_runs, schedule_matches_now,
    should_catch_up_schedule, verify_webhook_request,
};
struct ActiveRun {
    workflow_id: String,
    cancelled: Arc<AtomicBool>,
    notify: Arc<tokio::sync::Notify>,
}

fn active_runs_map() -> &'static Mutex<HashMap<String, ActiveRun>> {
    static MAP: OnceLock<Mutex<HashMap<String, ActiveRun>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn running_workflow_ids() -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    if let Ok(map) = active_runs_map().lock() {
        for run in map.values() {
            if !ids.contains(&run.workflow_id) {
                ids.push(run.workflow_id.clone());
            }
        }
    }
    ids
}

pub fn stop_workflow(wf_id: &str) -> bool {
    let mut stopped = false;
    if let Ok(map) = active_runs_map().lock() {
        for run in map.values() {
            if run.workflow_id == wf_id {
                run.cancelled.store(true, Ordering::SeqCst);
                run.notify.notify_waiters();
                stopped = true;
            }
        }
    }
    stopped
}

struct ActiveRunGuard {
    exec_id: String,
    wf_id: String,
    events_tx: tokio::sync::broadcast::Sender<Value>,
}

impl Drop for ActiveRunGuard {
    fn drop(&mut self) {
        if let Ok(mut map) = active_runs_map().lock() {
            map.remove(&self.exec_id);
        }
        let still_running = running_workflow_ids().contains(&self.wf_id);
        if !still_running {
            let _ = self.events_tx.send(json!({
                "type": "workflow_run_state",
                "workflowId": self.wf_id,
                "executionId": self.exec_id,
                "running": false,
            }));
        }
    }
}

const WORKFLOWS_KV: &str = "zeto_workflows";
const EXECUTIONS_KV: &str = "zeto_workflow_executions";
const MAX_EXECUTIONS: usize = 60;
const MAX_NODE_STEPS: usize = 64;
const MAX_TEXT_FIELD: usize = 20_000;

pub fn list_workflows(db: &ZetoDb) -> Vec<Value> {
    db.get_kv(WORKFLOWS_KV)
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

pub fn save_workflows(db: &ZetoDb, list: &[Value]) -> Result<(), String> {
    db.set_kv(WORKFLOWS_KV, &json!(list))
}

pub fn get_workflow(db: &ZetoDb, id: &str) -> Option<Value> {
    list_workflows(db)
        .into_iter()
        .find(|w| w.get("id").and_then(|v| v.as_str()) == Some(id))
}

pub fn list_executions(db: &ZetoDb, workflow_id: Option<&str>) -> Vec<Value> {
    let all = db
        .get_kv(EXECUTIONS_KV)
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    match workflow_id {
        Some(wid) if !wid.trim().is_empty() => all
            .into_iter()
            .filter(|e| e.get("workflowId").and_then(|v| v.as_str()) == Some(wid))
            .collect(),
        _ => all,
    }
}

fn push_execution(db: &ZetoDb, exec: &Value) {
    let mut all = list_executions(db, None);
    all.insert(0, exec.clone());
    if all.len() > MAX_EXECUTIONS {
        all.truncate(MAX_EXECUTIONS);
    }
    let _ = db.set_kv(EXECUTIONS_KV, &json!(all));
}

pub fn clear_executions(db: &ZetoDb, workflow_id: &str) -> Result<(), String> {
    let kept: Vec<Value> = list_executions(db, None)
        .into_iter()
        .filter(|e| e.get("workflowId").and_then(|v| v.as_str()) != Some(workflow_id))
        .collect();
    db.set_kv(EXECUTIONS_KV, &json!(kept))
}

pub fn normalize_workflow(raw: &Value, existing_id: Option<&str>) -> Value {
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let id = existing_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            raw.get("id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
        })
        .unwrap_or_else(|| format!("wf-{}", uuid::Uuid::new_v4().simple()));

    let name = raw
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Untitled Workflow")
        .chars()
        .take(120)
        .collect::<String>();

    let description = raw
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .take(500)
        .collect::<String>();

    let active = raw.get("active").and_then(|v| v.as_bool()).unwrap_or(false);

    let nodes: Vec<Value> = raw
        .get("nodes")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .enumerate()
                .filter_map(|(idx, n)| {
                    let obj = n.as_object()?;
                    let nid = obj
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| format!("n{}", idx + 1));
                    let ntype = obj
                        .get("type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("trigger_manual")
                        .to_string();
                    let label = obj
                        .get("label")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&ntype)
                        .chars()
                        .take(80)
                        .collect::<String>();
                    let x = obj
                        .get("x")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(60.0 + (idx as f64) * 290.0);
                    let y = obj.get("y").and_then(|v| v.as_f64()).unwrap_or(180.0);
                    let config = obj
                        .get("config")
                        .filter(|v| v.is_object())
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    Some(json!({
                        "id": nid,
                        "type": ntype,
                        "label": label,
                        "x": x,
                        "y": y,
                        "config": config,
                    }))
                })
                .collect()
        })
        .unwrap_or_default();

    let node_ids: HashSet<String> = nodes
        .iter()
        .filter_map(|n| n.get("id").and_then(|v| v.as_str()).map(ToString::to_string))
        .collect();

    let mut edges: Vec<Value> = raw
        .get("edges")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|e| {
                    let obj = e.as_object()?;
                    let source = obj.get("source").and_then(|v| v.as_str())?.trim().to_string();
                    let target = obj.get("target").and_then(|v| v.as_str())?.trim().to_string();
                    if source == target || !node_ids.contains(&source) || !node_ids.contains(&target)
                    {
                        return None;
                    }
                    let port = match obj
                        .get("sourcePort")
                        .and_then(|v| v.as_str())
                        .unwrap_or("out")
                    {
                        "true" => "true",
                        "false" => "false",
                        _ => "out",
                    };
                    let eid = obj
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| format!("edge-{}", uuid::Uuid::new_v4().simple()));
                    Some(json!({
                        "id": eid,
                        "source": source,
                        "sourcePort": port,
                        "target": target,
                    }))
                })
                .collect()
        })
        .unwrap_or_default();

    // Auto-chain sequential nodes if the caller (e.g. Zeto LLM) omitted edges.
    if edges.is_empty() && raw.get("edges").is_none() && nodes.len() > 1 {
        for pair in nodes.windows(2) {
            let src_id = pair[0].get("id").and_then(|v| v.as_str()).unwrap_or("");
            let src_type = pair[0].get("type").and_then(|v| v.as_str()).unwrap_or("");
            let dst_id = pair[1].get("id").and_then(|v| v.as_str()).unwrap_or("");
            if !src_id.is_empty() && !dst_id.is_empty() {
                edges.push(json!({
                    "id": format!("edge-{}", uuid::Uuid::new_v4().simple()),
                    "source": src_id,
                    "sourcePort": if src_type == "if_condition" { "true" } else { "out" },
                    "target": dst_id,
                }));
            }
        }
    }

    let mut out = json!({
        "id": id,
        "name": name,
        "description": description,
        "active": active,
        "nodes": nodes,
        "edges": edges,
        "updatedAt": now,
    });
    if let Some(m) = out.as_object_mut() {
        for keep in ["lastRunAt", "lastStatus", "lastFiredMinute"] {
            if let Some(v) = raw.get(keep) {
                m.insert(keep.to_string(), v.clone());
            }
        }
    }
    out
}

pub fn upsert_workflow(db: &ZetoDb, raw: &Value, existing_id: Option<&str>) -> Result<Value, String> {
    let mut all = list_workflows(db);
    let mut wf = normalize_workflow(raw, existing_id);
    let id = wf.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if let Some(pos) = all
        .iter()
        .position(|w| w.get("id").and_then(|v| v.as_str()) == Some(id.as_str()))
    {
        if let (Some(nm), Some(om)) = (wf.as_object_mut(), all[pos].as_object()) {
            for keep in ["lastRunAt", "lastStatus", "lastFiredMinute"] {
                if !nm.contains_key(keep) {
                    if let Some(v) = om.get(keep) {
                        nm.insert(keep.to_string(), v.clone());
                    }
                }
            }
        }
        all[pos] = wf.clone();
    } else {
        all.insert(0, wf.clone());
    }
    save_workflows(db, &all)?;
    Ok(wf)
}

pub fn delete_workflow(db: &ZetoDb, id: &str) -> Result<bool, String> {
    let mut all = list_workflows(db);
    let before = all.len();
    all.retain(|w| w.get("id").and_then(|v| v.as_str()) != Some(id));
    if all.len() == before {
        return Ok(false);
    }
    save_workflows(db, &all)?;
    let _ = clear_executions(db, id);
    Ok(true)
}

pub(crate) fn mark_workflow_run_meta(db: &ZetoDb, id: &str, status: &str, fired_minute: Option<&str>) {
    let mut all = list_workflows(db);
    if let Some(pos) = all
        .iter()
        .position(|w| w.get("id").and_then(|v| v.as_str()) == Some(id))
    {
        if let Some(m) = all[pos].as_object_mut() {
            m.insert(
                "lastRunAt".into(),
                json!(Local::now().format("%Y-%m-%d %H:%M:%S").to_string()),
            );
            m.insert("lastStatus".into(), json!(status));
            if let Some(fm) = fired_minute {
                m.insert("lastFiredMinute".into(), json!(fm));
            }
        }
        let _ = save_workflows(db, &all);
    }
}

fn is_trigger_type(t: &str) -> bool {
    t.starts_with("trigger_")
}

fn lookup_path<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = root;
    for part in path.split('.').filter(|s| !s.is_empty()) {
        if let Some(obj) = cur.as_object() {
            cur = obj.get(part)?;
        } else if let Some(arr) = cur.as_array() {
            let idx = part.parse::<usize>().ok()?;
            cur = arr.get(idx)?;
        } else {
            return None;
        }
    }
    Some(cur)
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => serde_json::to_string_pretty(other).unwrap_or_else(|_| other.to_string()),
    }
}

pub fn render_template(tmpl: &str, input: &Value, steps: &Map<String, Value>) -> String {
    render_template_with_creds(tmpl, input, steps, None)
}

pub fn render_template_with_creds(
    tmpl: &str,
    input: &Value,
    steps: &Map<String, Value>,
    db: Option<&ZetoDb>,
) -> String {
    if !tmpl.contains("{{") {
        return tmpl.to_string();
    }
    let mut out = String::with_capacity(tmpl.len());
    let mut rest = tmpl;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let key = after[..end].trim();
        let replacement = if key == "json" {
            serde_json::to_string_pretty(input).unwrap_or_else(|_| input.to_string())
        } else if let Some(cred_ref) = key.strip_prefix("cred:") {
            match db {
                Some(zdb) => credentials::resolve_decrypted_credential(zdb, cred_ref)
                    .map(|(kind, data)| credentials::secret_string_from_credential(&kind, &data))
                    .unwrap_or_default(),
                None => String::new(),
            }
        } else if let Some(step_path) = key.strip_prefix("steps.") {
            let mut it = step_path.splitn(2, '.');
            let node_id = it.next().unwrap_or("");
            let sub = it.next().unwrap_or("");
            match steps.get(node_id) {
                Some(sv) if sub.is_empty() => value_to_string(sv),
                Some(sv) => lookup_path(sv, sub).map(value_to_string).unwrap_or_default(),
                None => String::new(),
            }
        } else {
            lookup_path(input, key)
                .map(value_to_string)
                .unwrap_or_default()
        };
        out.push_str(&replacement);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

fn eval_condition(input: &Value, steps: &Map<String, Value>, cfg: &Value) -> bool {
    let raw_field = cfg.get("field").and_then(|v| v.as_str()).unwrap_or("output").trim();
    let actual = if raw_field.contains("{{") {
        render_template(raw_field, input, steps)
    } else if let Some(v) = lookup_path(input, raw_field) {
        value_to_string(v)
    } else {
        String::new()
    };
    let op = cfg
        .get("operator")
        .and_then(|v| v.as_str())
        .unwrap_or("contains")
        .to_ascii_lowercase();
    let expected = render_template(
        cfg.get("value").and_then(|v| v.as_str()).unwrap_or(""),
        input,
        steps,
    );

    match op.as_str() {
        "contains" => actual.to_ascii_lowercase().contains(&expected.to_ascii_lowercase()),
        "not_contains" => !actual.to_ascii_lowercase().contains(&expected.to_ascii_lowercase()),
        "starts_with" => actual
            .trim()
            .to_ascii_lowercase()
            .starts_with(&expected.trim().to_ascii_lowercase()),
        "ends_with" => actual
            .trim()
            .to_ascii_lowercase()
            .ends_with(&expected.trim().to_ascii_lowercase()),
        "regex" => regex::Regex::new(&expected)
            .map(|re| re.is_match(&actual))
            .unwrap_or(false),
        "equals" => actual.trim() == expected.trim(),
        "not_equals" => actual.trim() != expected.trim(),
        "is_empty" => actual.trim().is_empty(),
        "not_empty" => !actual.trim().is_empty(),
        "gt" => actual
            .trim()
            .parse::<f64>()
            .ok()
            .zip(expected.trim().parse::<f64>().ok())
            .map(|(a, b)| a > b)
            .unwrap_or(false),
        "lt" => actual
            .trim()
            .parse::<f64>()
            .ok()
            .zip(expected.trim().parse::<f64>().ok())
            .map(|(a, b)| a < b)
            .unwrap_or(false),
        _ => false,
    }
}

fn clip_str(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut c: String = s.chars().take(max).collect();
        c.push_str("\n…[truncated]");
        c
    }
}
