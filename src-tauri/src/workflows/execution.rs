use super::*;
use crate::llm::LlmService;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
pub(super) fn eval_switch_port(input: &Value, steps: &Map<String, Value>, cfg: &Value) -> &'static str {
    let field = cfg.get("field").and_then(|v| v.as_str()).unwrap_or("output").trim();
    for (idx, port) in ["case1", "case2", "case3"].iter().enumerate() {
        let num = idx + 1;
        let val = cfg
            .get(&format!("case{num}Value"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if val.is_empty() {
            continue;
        }
        let op = cfg
            .get(&format!("case{num}Op"))
            .and_then(|v| v.as_str())
            .unwrap_or("equals");
        let cond = json!({
            "field": field,
            "operator": op,
            "value": val,
        });
        if eval_condition(input, steps, &cond) {
            return port;
        }
    }
    "default"
}

pub(super) fn extract_for_each_items(input: &Value, steps: &Map<String, Value>, cfg: &Value) -> Vec<Value> {
    let field = cfg
        .get("arrayField")
        .and_then(|v| v.as_str())
        .unwrap_or("items")
        .trim();
    let max_items = cfg
        .get("maxItems")
        .and_then(|v| v.as_u64())
        .unwrap_or(25)
        .clamp(1, 50) as usize;
    let raw_val = if field.is_empty() || field == "." {
        Some(input)
    } else if let Some(rest) = field.strip_prefix("steps.") {
        let mut parts = rest.splitn(2, '.');
        let sid = parts.next().unwrap_or("");
        let sub = parts.next().unwrap_or("");
        steps.get(sid).and_then(|s| if sub.is_empty() { Some(s) } else { lookup_path(s, sub) })
    } else {
        lookup_path(input, field)
    };
    let mut items: Vec<Value> = match raw_val {
        Some(Value::Array(arr)) => arr.clone(),
        Some(Value::String(s)) => s
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| json!(l))
            .collect(),
        Some(Value::Object(map)) => map
            .iter()
            .map(|(k, v)| json!({ "key": k, "value": v }))
            .collect(),
        Some(other) if !other.is_null() => vec![other.clone()],
        _ => Vec::new(),
    };
    items.truncate(max_items);
    items
}

fn parse_error_policy(cfg: Option<&Value>) -> (u32, u64, String) {
    let retries = cfg
        .and_then(|c| c.get("retries"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        .min(5) as u32;
    let base_delay_ms = cfg
        .and_then(|c| c.get("retryDelayMs"))
        .and_then(|v| v.as_u64())
        .unwrap_or(1000)
        .clamp(100, 30_000);
    let on_error = cfg
        .and_then(|c| c.get("onError"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "stop" | "continue" | "branch"))
        .unwrap_or_else(|| "stop".to_string());
    (retries, base_delay_ms, on_error)
}

fn retry_backoff_ms(base_delay_ms: u64, failed_attempt: u32) -> u64 {
    let mult = 1u64.checked_shl(failed_attempt.saturating_sub(1).min(4)).unwrap_or(16);
    base_delay_ms.saturating_mul(mult).min(30_000)
}

pub async fn execute_workflow(
    db: ZetoDb,
    llm: LlmService,
    events_tx: tokio::sync::broadcast::Sender<Value>,
    wf_id: &str,
    trigger_kind: &str,
    initial_payload: Value,
    fired_minute: Option<String>,
) -> Result<Value, String> {
    execute_workflow_with_ceiling(db, llm, events_tx, wf_id, trigger_kind, initial_payload, fired_minute, None).await
}

#[allow(clippy::too_many_arguments)]
pub async fn execute_workflow_with_ceiling(
    db: ZetoDb,
    llm: LlmService,
    events_tx: tokio::sync::broadcast::Sender<Value>,
    wf_id: &str,
    trigger_kind: &str,
    initial_payload: Value,
    fired_minute: Option<String>,
    caller_ceiling: Option<(crate::permissions::PermissionLevel, Option<String>)>,
) -> Result<Value, String> {
    let wf = get_workflow(&db, wf_id).ok_or_else(|| format!("Workflow '{wf_id}' not found."))?;
    let wf_name = wf
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Workflow")
        .to_string();
    let nodes = wf
        .get("nodes")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let edges = wf
        .get("edges")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let node_map: HashMap<String, Value> = nodes
        .iter()
        .filter_map(|n| {
            let nid = n.get("id")?.as_str()?.to_string();
            Some((nid, n.clone()))
        })
        .collect();

    let start_id = match trigger_kind {
        "schedule" => nodes
            .iter()
            .find(|n| n.get("type").and_then(|v| v.as_str()) == Some("trigger_schedule"))
            .and_then(|n| n.get("id").and_then(|v| v.as_str()).map(ToString::to_string)),
        "webhook" => nodes
            .iter()
            .find(|n| n.get("type").and_then(|v| v.as_str()) == Some("trigger_webhook"))
            .and_then(|n| n.get("id").and_then(|v| v.as_str()).map(ToString::to_string)),
        "schedule_catchup" => nodes
            .iter()
            .find(|n| n.get("type").and_then(|v| v.as_str()) == Some("trigger_schedule"))
            .and_then(|n| n.get("id").and_then(|v| v.as_str()).map(ToString::to_string)),
        "app_event" => nodes
            .iter()
            .find(|n| n.get("type").and_then(|v| v.as_str()) == Some("trigger_app_event"))
            .and_then(|n| n.get("id").and_then(|v| v.as_str()).map(ToString::to_string)),
        _ => nodes
            .iter()
            .find(|n| is_trigger_type(n.get("type").and_then(|v| v.as_str()).unwrap_or("")))
            .and_then(|n| n.get("id").and_then(|v| v.as_str()).map(ToString::to_string)),
    }
    .or_else(|| {
        nodes
            .first()
            .and_then(|n| n.get("id").and_then(|v| v.as_str()).map(ToString::to_string))
    });

    let Some(first_id) = start_id else {
        return Err("Workflow has no nodes to run.".into());
    };

    let started = Instant::now();
    let started_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let exec_id = format!("exec-{}", uuid::Uuid::new_v4().simple());
    let trigger_depth = initial_payload
        .get("triggerDepth")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let secrets_to_redact = credentials::collect_secret_values(&db);
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let cancel_notify = Arc::new(tokio::sync::Notify::new());
    if let Ok(mut map) = active_runs_map().lock() {
        map.insert(
            exec_id.clone(),
            ActiveRun {
                workflow_id: wf_id.to_string(),
                cancelled: cancel_flag.clone(),
                notify: cancel_notify.clone(),
            },
        );
    }
    let _run_guard = ActiveRunGuard {
        exec_id: exec_id.clone(),
        wf_id: wf_id.to_string(),
        events_tx: events_tx.clone(),
    };
    let _ = events_tx.send(json!({
        "type": "workflow_run_state",
        "workflowId": wf_id,
        "executionId": exec_id,
        "running": true,
    }));

    let mut queue: VecDeque<(String, Value)> = VecDeque::new();
    queue.push_back((first_id, initial_payload));

    let mut steps_map: Map<String, Value> = Map::new();
    let mut node_runs: Vec<Value> = Vec::new();
    let mut final_status: &'static str = "success";
    let mut count = 0usize;

    while let Some((nid, cur_input)) = queue.pop_front() {
        if cancel_flag.load(Ordering::SeqCst) {
            final_status = "cancelled";
            break;
        }
        if count >= MAX_NODE_STEPS {
            final_status = "error";
            node_runs.push(json!({
                "nodeId": nid,
                "nodeType": "guard",
                "label": "Cycle/step limit reached",
                "status": "error",
                "durationMs": 0,
                "input": cur_input,
                "output": Value::Null,
                "error": format!("Stopped after {MAX_NODE_STEPS} node steps."),
            }));
            break;
        }
        let Some(node) = node_map.get(&nid) else {
            continue;
        };
        count += 1;
        let ntype = node.get("type").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let nlabel = node.get("label").and_then(|v| v.as_str()).unwrap_or(&ntype).to_string();
        let (retries, base_delay_ms, on_error) = if ntype.starts_with("trigger_") {
            (0, 1000, "stop".to_string())
        } else {
            parse_error_policy(node.get("config"))
        };
        let _ = events_tx.send(json!({
            "type": "workflow_node_status",
            "workflowId": wf_id,
            "executionId": exec_id,
            "nodeId": nid,
            "status": "running",
        }));
        let ns = Instant::now();
        let mut attempts: u32 = 0;
        let step_result: Option<(Result<Value, String>, &'static str)> = loop {
            attempts += 1;
            let res_opt = tokio::select! {
                out = run_single_node(
                    &db,
                    &llm,
                    &events_tx,
                    wf_id,
                    &wf_name,
                    node,
                    &cur_input,
                    &steps_map,
                    trigger_kind,
                    caller_ceiling.as_ref().map(|(p, w)| (*p, w.as_deref())),
                ) => Some(out),
                _ = cancel_notify.notified() => None,
            };
            match res_opt {
                None => break None,
                Some((Ok(v), port)) => break Some((Ok(v), port)),
                Some((Err(e), port)) => {
                    if attempts <= retries {
                        let wait_ms = retry_backoff_ms(base_delay_ms, attempts);
                        let slept = tokio::select! {
                            _ = tokio::time::sleep(Duration::from_millis(wait_ms)) => true,
                            _ = cancel_notify.notified() => false,
                        };
                        if !slept {
                            break None;
                        }
                        continue;
                    }
                    break Some((Err(e), port));
                }
            }
        };
        let dur_ms = ns.elapsed().as_millis() as u64;

        let Some((res, out_port)) = step_result else {
            final_status = "cancelled";
            let safe_in = credentials::redact_value(&cur_input, &secrets_to_redact);
            node_runs.push(json!({
                "nodeId": nid,
                "nodeType": ntype,
                "label": nlabel,
                "status": "cancelled",
                "attempts": attempts,
                "durationMs": dur_ms,
                "input": safe_in,
                "output": Value::Null,
                "error": "Cancelled by user.",
            }));
            let _ = events_tx.send(json!({
                "type": "workflow_node_status",
                "workflowId": wf_id,
                "executionId": exec_id,
                "nodeId": nid,
                "status": "cancelled",
                "durationMs": dur_ms,
                "error": "Cancelled by user.",
            }));
            break;
        };

        match res {
            Ok(out_val) => {
                steps_map.insert(nid.clone(), out_val.clone());
                let safe_in = credentials::redact_value(&cur_input, &secrets_to_redact);
                let safe_out = credentials::redact_value(&out_val, &secrets_to_redact);
                node_runs.push(json!({
                    "nodeId": nid,
                    "nodeType": ntype,
                    "label": nlabel,
                    "status": "success",
                    "branch": out_port,
                    "attempts": attempts,
                    "durationMs": dur_ms,
                    "input": safe_in,
                    "output": safe_out,
                }));
                let _ = events_tx.send(json!({
                    "type": "workflow_node_status",
                    "workflowId": wf_id,
                    "executionId": exec_id,
                    "nodeId": nid,
                    "status": "success",
                    "branch": out_port,
                    "durationMs": dur_ms,
                }));
                for edge in &edges {
                    if edge.get("source").and_then(|v| v.as_str()) != Some(nid.as_str()) {
                        continue;
                    }
                    let eport = edge
                        .get("sourcePort")
                        .and_then(|v| v.as_str())
                        .unwrap_or("out");
                    if eport == "error" {
                        continue;
                    }
                    if (ntype == "if_condition" || ntype == "switch") && eport != out_port {
                        continue;
                    }
                    if let Some(target) = edge.get("target").and_then(|v| v.as_str()) {
                        if ntype == "for_each" {
                            if let Some(arr) = out_val.get("items").and_then(|v| v.as_array()) {
                                let total = arr.len();
                                for (idx, item) in arr.iter().enumerate() {
                                    let item_str = match item {
                                        Value::String(s) => s.clone(),
                                        other => serde_json::to_string(other).unwrap_or_default(),
                                    };
                                    queue.push_back((
                                        target.to_string(),
                                        json!({
                                            "item": item,
                                            "index": idx,
                                            "total": total,
                                            "output": item_str,
                                        }),
                                    ));
                                }
                                continue;
                            }
                        }
                        queue.push_back((target.to_string(), out_val.clone()));
                    }
                }
            }
            Err(err_msg) => {
                let safe_in = credentials::redact_value(&cur_input, &secrets_to_redact);
                let safe_err = credentials::redact_string(&err_msg, &secrets_to_redact);
                let err_payload = json!({
                    "error": safe_err,
                    "output": safe_err,
                    "previous": safe_in,
                });
                node_runs.push(json!({
                    "nodeId": nid,
                    "nodeType": ntype,
                    "label": nlabel,
                    "status": "error",
                    "branch": if on_error == "branch" { "error" } else { "out" },
                    "attempts": attempts,
                    "durationMs": dur_ms,
                    "input": safe_in,
                    "output": if on_error == "stop" { Value::Null } else { err_payload.clone() },
                    "error": safe_err,
                }));
                let _ = events_tx.send(json!({
                    "type": "workflow_node_status",
                    "workflowId": wf_id,
                    "executionId": exec_id,
                    "nodeId": nid,
                    "status": "error",
                    "durationMs": dur_ms,
                    "error": safe_err,
                }));
                if on_error == "continue" {
                    steps_map.insert(nid.clone(), err_payload.clone());
                    for edge in &edges {
                        if edge.get("source").and_then(|v| v.as_str()) != Some(nid.as_str()) {
                            continue;
                        }
                        let eport = edge
                            .get("sourcePort")
                            .and_then(|v| v.as_str())
                            .unwrap_or("out");
                        if eport == "error" {
                            continue;
                        }
                        if let Some(target) = edge.get("target").and_then(|v| v.as_str()) {
                            queue.push_back((target.to_string(), err_payload.clone()));
                        }
                    }
                } else if on_error == "branch" {
                    steps_map.insert(nid.clone(), err_payload.clone());
                    let mut routed = 0usize;
                    for edge in &edges {
                        if edge.get("source").and_then(|v| v.as_str()) != Some(nid.as_str()) {
                            continue;
                        }
                        let eport = edge
                            .get("sourcePort")
                            .and_then(|v| v.as_str())
                            .unwrap_or("out");
                        if eport == "error" {
                            if let Some(target) = edge.get("target").and_then(|v| v.as_str()) {
                                queue.push_back((target.to_string(), err_payload.clone()));
                                routed += 1;
                            }
                        }
                    }
                    if routed == 0 {
                        final_status = "error";
                    }
                } else {
                    final_status = "error";
                    break;
                }
            }
        }
    }

    let status_str = final_status;
    let exec = json!({
        "id": exec_id,
        "workflowId": wf_id,
        "workflowName": wf_name,
        "trigger": trigger_kind,
        "triggerDepth": trigger_depth,
        "status": status_str,
        "startedAt": started_at,
        "finishedAt": Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "durationMs": started.elapsed().as_millis() as u64,
        "nodeRuns": node_runs,
    });
    push_execution(&db, &exec);
    mark_workflow_run_meta(&db, wf_id, status_str, fired_minute.as_deref());
    if status_str == "error" {
        let detail = node_runs.iter().rev().find(|n| n.get("status").and_then(|v| v.as_str()) == Some("error"))
            .map(|n| format!(" — {}: {}", n.get("label").and_then(|v| v.as_str()).unwrap_or("node"), n.get("error").and_then(|v| v.as_str()).unwrap_or("error")))
            .unwrap_or_default();
        let _ = crate::cron_resilience::record_cron_incident(&db, wf_id, "error", &format!("Workflow '{wf_name}' failed ({trigger_kind}){detail}"));
    }
    let _ = events_tx.send(json!({
        "type": "workflow_execution_updated",
        "workflowId": wf_id,
        "execution": exec,
    }));
    Ok(exec)
}

// ── Webhook Auth & Activation Gate ───────────────────────────────────────────

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn hmac_sha256_hex(key: &[u8], msg: &[u8]) -> String {
    const BLOCK_SIZE: usize = 64;
    let mut k = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let digest = Sha256::digest(key);
        k[..digest.len()].copy_from_slice(&digest);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; BLOCK_SIZE];
    let mut opad = [0x5cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let digest = outer.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

fn verify_webhook_secret_header(
    auth_mode: &str,
    configured_header: &str,
    secret: &str,
    headers: &HashMap<String, String>,
    raw_body: &[u8],
) -> Result<(), (u16, &'static str, String)> {
    let secret_trim = secret.trim();
    if secret_trim.is_empty() {
        return Err((
            401,
            "WEBHOOK_SECRET_MISSING",
            "Webhook authentication is enabled, but the linked credential is empty.".to_string(),
        ));
    }
    match auth_mode {
        "bearer" => {
            let auth = headers
                .get("authorization")
                .map(String::as_str)
                .unwrap_or("");
            let token = auth
                .strip_prefix("Bearer ")
                .or_else(|| auth.strip_prefix("bearer "))
                .map(str::trim)
                .unwrap_or("");
            if !constant_time_eq(token.as_bytes(), secret_trim.as_bytes()) {
                return Err((401, "UNAUTHORIZED", "Invalid or missing Bearer token.".to_string()));
            }
            Ok(())
        }
        "header" => {
            let hname = if configured_header.trim().is_empty() {
                "x-webhook-token".to_string()
            } else {
                configured_header.trim().to_ascii_lowercase()
            };
            let provided = headers.get(&hname).map(|s| s.trim()).unwrap_or("");
            if !constant_time_eq(provided.as_bytes(), secret_trim.as_bytes()) {
                return Err((
                    401,
                    "UNAUTHORIZED",
                    format!("Invalid or missing webhook header '{hname}'."),
                ));
            }
            Ok(())
        }
        "hmac_sha256" => {
            let primary = if configured_header.trim().is_empty() {
                "x-zeto-signature-256".to_string()
            } else {
                configured_header.trim().to_ascii_lowercase()
            };
            let provided_raw = headers
                .get(&primary)
                .or_else(|| {
                    if configured_header.trim().is_empty() {
                        headers.get("x-hub-signature-256")
                    } else {
                        None
                    }
                })
                .map(|s| s.trim())
                .unwrap_or("");
            let provided_hex = provided_raw
                .strip_prefix("sha256=")
                .or_else(|| provided_raw.strip_prefix("SHA256="))
                .unwrap_or(provided_raw)
                .to_ascii_lowercase();
            let expected_hex = hmac_sha256_hex(secret_trim.as_bytes(), raw_body);
            if provided_hex.is_empty()
                || !constant_time_eq(provided_hex.as_bytes(), expected_hex.as_bytes())
            {
                return Err((
                    401,
                    "INVALID_SIGNATURE",
                    format!("Invalid or missing HMAC-SHA256 signature in '{primary}'."),
                ));
            }
            Ok(())
        }
        other => Err((
            400,
            "INVALID_AUTH_MODE",
            format!("Unsupported webhook auth mode '{other}'."),
        )),
    }
}

pub fn verify_webhook_request(
    db: &ZetoDb,
    wf: &Value,
    headers_lower: &HashMap<String, String>,
    raw_body: &[u8],
) -> Result<(), (u16, &'static str, String)> {
    let active = wf.get("active").and_then(|v| v.as_bool()).unwrap_or(false);
    if !active {
        return Err((
            409,
            "WORKFLOW_INACTIVE",
            "Workflow is inactive. Activate it in Automation Studio before calling its webhook."
                .to_string(),
        ));
    }
    let Some(trigger_node) = wf
        .get("nodes")
        .and_then(|v| v.as_array())
        .and_then(|nodes| {
            nodes
                .iter()
                .find(|n| n.get("type").and_then(|v| v.as_str()) == Some("trigger_webhook"))
        })
    else {
        return Err((
            404,
            "NO_WEBHOOK_TRIGGER",
            "Workflow does not contain a Webhook Trigger node.".to_string(),
        ));
    };
    let cfg = trigger_node.get("config");
    let auth_mode = cfg
        .and_then(|c| c.get("authMode"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if auth_mode.is_empty() {
        return Err((
            401,
            "WEBHOOK_AUTH_REQUIRED",
            "Webhook authMode must be explicitly configured (or set to 'none' to opt out).".to_string(),
        ));
    }
    if auth_mode == "none" {
        return Ok(());
    }
    let cred_id = cfg
        .and_then(|c| c.get("credentialId"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if cred_id.is_empty() {
        return Err((
            401,
            "WEBHOOK_CREDENTIAL_REQUIRED",
            "Webhook authentication is enabled, but no encrypted credential is selected."
                .to_string(),
        ));
    }
    let (kind, data) = credentials::resolve_decrypted_credential(db, cred_id).map_err(|e| {
        (
            401,
            "WEBHOOK_CREDENTIAL_ERROR",
            format!("Failed to load webhook credential: {e}"),
        )
    })?;
    let secret = credentials::secret_string_from_credential(&kind, &data);
    let configured_header = cfg
        .and_then(|c| c.get("headerName"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    verify_webhook_secret_header(&auth_mode, configured_header, &secret, headers_lower, raw_body)
}

// ── Schedule Matching, Preview & Catch-up (Gap #7) ───────────────────────────

pub fn cron_field_matches(field: &str, value: u32, allow_seven_as_zero: bool) -> bool {
    for part in field.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let (range_part, step) = if let Some((lhs, rhs)) = p.split_once('/') {
            let s = rhs.trim().parse::<u32>().unwrap_or(0);
            if s == 0 {
                continue;
            }
            (lhs.trim(), s)
        } else {
            (p, 1)
        };
        if range_part == "*" {
            if value % step == 0 {
                return true;
            }
            continue;
        }
        let norm = |n: u32| if allow_seven_as_zero && n == 7 { 0 } else { n };
        if let Some((a, b)) = range_part.split_once('-') {
            if let (Ok(start), Ok(end)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>()) {
                let s = norm(start);
                let e = norm(end);
                let matched = if s <= e {
                    value >= s && value <= e && (value - s) % step == 0
                } else if allow_seven_as_zero && end == 7 && start <= 7 {
                    // Preserve literal 5-7 (Fri-Sun) before wrapping 7 -> 0.
                    let in_span = value == 0 || (value >= start && value <= 6);
                    let dist = if value == 0 { 7 - start } else { value - start };
                    in_span && dist % step == 0
                } else {
                    false
                };
                if matched {
                    return true;
                }
            }
        } else if let Ok(exact) = range_part.parse::<u32>() {
            let start = norm(exact);
            if step > 1 {
                if value >= start && (value - start) % step == 0 {
                    return true;
                }
            } else if value == start {
                return true;
            }
        }
    }
    false
}

pub fn schedule_matches_now(expr: &str, now: &chrono::DateTime<chrono::Local>) -> bool {
    use chrono::{Datelike, Timelike};
    let s = expr.trim().to_ascii_lowercase();
    if s.is_empty() {
        return false;
    }
    if s == "hourly" || s == "every hour" {
        return now.minute() == 0;
    }
    if s == "daily" || s == "every day" {
        return now.hour() == 9 && now.minute() == 0;
    }
    if let Some(rest) = s.strip_prefix("every ") {
        let parts: Vec<&str> = rest.split_whitespace().collect();
        if parts.len() >= 2 {
            if let Ok(n) = parts[0].parse::<u32>() {
                if n > 0 {
                    if parts[1].starts_with("min") {
                        return (now.hour() * 60 + now.minute()) % n == 0;
                    }
                    if parts[1].starts_with("hour") || parts[1].starts_with("hr") {
                        return now.minute() == 0 && now.hour() % n == 0;
                    }
                }
            }
        }
    }
    if let Some(time_str) = s.strip_prefix("daily at ").or_else(|| s.strip_prefix("every day at ")) {
        if let Some((hh, mm)) = time_str.trim().split_once(':') {
            let mm_digits: String = mm.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let (Ok(mut h), Ok(m)) = (hh.trim().parse::<u32>(), mm_digits.parse::<u32>()) {
                if time_str.contains("pm") && h < 12 {
                    h += 12;
                } else if time_str.contains("am") && h == 12 {
                    h = 0;
                }
                return now.hour() == h && now.minute() == m;
            }
        }
    }
    let fields: Vec<&str> = s.split_whitespace().collect();
    if fields.len() == 5 {
        return cron_field_matches(fields[0], now.minute(), false)
            && cron_field_matches(fields[1], now.hour(), false)
            && cron_field_matches(fields[2], now.day(), false)
            && cron_field_matches(fields[3], now.month(), false)
            && cron_field_matches(fields[4], now.weekday().num_days_from_sunday(), true);
    }
    false
}

/// Compute up to `count` upcoming schedule run times (within 32 days) in local time.
pub fn next_schedule_runs(
    expr: &str,
    from: &chrono::DateTime<chrono::Local>,
    count: usize,
) -> Vec<String> {
    let mut out = Vec::new();
    if expr.trim().is_empty() || count == 0 {
        return out;
    }
    let mut cursor = *from + chrono::Duration::minutes(1);
    let max_mins = 60 * 24 * 32;
    for _ in 0..max_mins {
        if schedule_matches_now(expr, &cursor) {
            out.push(cursor.format("%Y-%m-%d %H:%M").to_string());
            if out.len() >= count {
                break;
            }
        }
        cursor = cursor + chrono::Duration::minutes(1);
    }
    out
}

/// Returns true if a workflow with `catchUp: true` missed a run in the last 24h after `last_fired_minute`.
pub fn should_catch_up_schedule(
    expr: &str,
    last_fired_minute: Option<&str>,
    now: &chrono::DateTime<chrono::Local>,
) -> bool {
    let Some(last_str) = last_fired_minute.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let Ok(last_naive) = chrono::NaiveDateTime::parse_from_str(last_str, "%Y-%m-%d %H:%M") else {
        return false;
    };
    let cur_str = now.format("%Y-%m-%d %H:%M").to_string();
    if last_str == cur_str {
        return false;
    }
    // Check up to the last 24 hours (1440 minutes) excluding the current minute.
    for mins_ago in 1..=1440i64 {
        let candidate = *now - chrono::Duration::minutes(mins_ago);
        if candidate.naive_local() <= last_naive {
            break;
        }
        if schedule_matches_now(expr, &candidate) {
            return true;
        }
    }
    false
}

// ── App-Event Trigger Dispatch (Gap #8) ──────────────────────────────────────

pub fn dispatch_app_event(
    db: ZetoDb,
    llm: LlmService,
    events_tx: tokio::sync::broadcast::Sender<Value>,
    event_name: &str,
    payload: Value,
) {
    let ev_lower = event_name.trim().to_ascii_lowercase();
    if ev_lower.is_empty() || crate::tool_cache::is_emergency_paused() {
        return;
    }
    let all = list_workflows(&db);
    for wf in all {
        if !wf.get("active").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        let wid = wf.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if wid.is_empty() {
            continue;
        }
        // Prevent self-retrigger recursion on workflow_finished.
        if ev_lower == "workflow_finished"
            && payload.get("workflowId").and_then(|v| v.as_str()) == Some(wid.as_str())
        {
            continue;
        }
        let matches = wf
            .get("nodes")
            .and_then(|v| v.as_array())
            .map(|nodes| {
                nodes.iter().any(|n| {
                    n.get("type").and_then(|t| t.as_str()) == Some("trigger_app_event")
                        && n.pointer("/config/event")
                            .and_then(|e| e.as_str())
                            .map(|s| s.trim().eq_ignore_ascii_case(&ev_lower))
                            .unwrap_or(false)
                })
            })
            .unwrap_or(false);
        if !matches {
            continue;
        }
        let db_c = db.clone();
        let llm_c = llm.clone();
        let tx_c = events_tx.clone();
        let mut p = payload.clone();
        if let Some(m) = p.as_object_mut() {
            m.entry("event").or_insert_with(|| json!(ev_lower));
        }
        tokio::spawn(async move {
            let _ = execute_workflow(db_c, llm_c, tx_c, &wid, "app_event", p, None).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_renders_fields_json_and_step_refs() {
        let input = json!({ "name": "Zeto", "meta": { "count": 3 } });
        let mut steps = Map::new();
        steps.insert("n1".to_string(), json!({ "output": "ok-123" }));
        assert_eq!(
            render_template("Hi {{name}} ({{meta.count}}) -> {{steps.n1.output}}", &input, &steps),
            "Hi Zeto (3) -> ok-123"
        );
    }

    #[test]
    fn if_condition_evaluates_operators() {
        let input = json!({ "status": 200, "output": "Deploy succeeded" });
        let steps = Map::new();
        assert!(eval_condition(&input, &steps, &json!({ "field": "output", "operator": "contains", "value": "succeeded" })));
        assert!(!eval_condition(&input, &steps, &json!({ "field": "output", "operator": "contains", "value": "failed" })));
        assert!(eval_condition(&input, &steps, &json!({ "field": "status", "operator": "gt", "value": "199" })));
        assert!(eval_condition(&input, &steps, &json!({ "field": "missing", "operator": "is_empty", "value": "" })));
    }

    #[test]
    fn hmac_sha256_matches_rfc4231_vector_and_verifies_auth_modes() {
        // RFC 4231 Test Case 2
        let sig = hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            sig,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        let mut h = HashMap::new();
        h.insert("authorization".to_string(), "Bearer top-secret-123".to_string());
        assert!(verify_webhook_secret_header("bearer", "", "top-secret-123", &h, b"{}").is_ok());
        assert!(verify_webhook_secret_header("bearer", "", "wrong", &h, b"{}").is_err());

        h.insert("x-webhook-token".to_string(), "tok-xyz".to_string());
        assert!(verify_webhook_secret_header("header", "", "tok-xyz", &h, b"{}").is_ok());

        let body = br#"{"event":"deploy"}"#;
        let body_sig = hmac_sha256_hex(b"hmac-key", body);
        h.insert("x-zeto-signature-256".to_string(), format!("sha256={body_sig}"));
        assert!(verify_webhook_secret_header("hmac_sha256", "", "hmac-key", &h, body).is_ok());
        assert!(verify_webhook_secret_header("hmac_sha256", "", "hmac-key", &h, b"tampered").is_err());
    }

    #[test]
    fn error_policy_and_backoff_clamp_cleanly() {
        let (r, d, m) = parse_error_policy(Some(&json!({ "retries": 99, "retryDelayMs": 500, "onError": "branch" })));
        assert_eq!((r, d, m.as_str()), (5, 500, "branch"));
        assert_eq!((retry_backoff_ms(500, 1), retry_backoff_ms(500, 2), retry_backoff_ms(500, 3), retry_backoff_ms(10_000, 4)), (500, 1000, 2000, 30_000));
    }

    #[test]
    fn switch_and_for_each_route_and_split_cleanly() {
        let steps = Map::new();
        let cfg = json!({ "field": "kind", "case1Op": "equals", "case1Value": "urgent", "case2Op": "contains", "case2Value": "warn", "case3Op": "starts_with", "case3Value": "info" });
        assert_eq!(eval_switch_port(&json!({ "kind": "urgent" }), &steps, &cfg), "case1");
        assert_eq!(eval_switch_port(&json!({ "kind": "sys-warning" }), &steps, &cfg), "case2");
        assert_eq!(eval_switch_port(&json!({ "kind": "info:ok" }), &steps, &cfg), "case3");
        assert_eq!(eval_switch_port(&json!({ "kind": "other" }), &steps, &cfg), "default");
        let items = extract_for_each_items(&json!({ "lines": "alpha\nbeta\n\ngamma" }), &steps, &json!({ "arrayField": "lines", "maxItems": 2 }));
        assert_eq!(items, vec![json!("alpha"), json!("beta")]);
    }

    #[test]
    fn schedule_preview_and_catchup_work() {
        use chrono::TimeZone;
        let base = Local.with_ymd_and_hms(2026, 12, 22, 8, 55, 0).unwrap();
        let next = next_schedule_runs("Daily at 09:00", &base, 2);
        assert_eq!(next, vec!["2026-12-22 09:00", "2026-12-23 09:00"]);
        let later = Local.with_ymd_and_hms(2026, 12, 22, 9, 12, 0).unwrap();
        assert!(should_catch_up_schedule("Daily at 09:00", Some("2026-12-21 09:00"), &later));
        assert!(!should_catch_up_schedule("Daily at 09:00", Some("2026-12-22 09:00"), &later));
    }
}
