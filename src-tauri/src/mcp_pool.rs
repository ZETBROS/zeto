use chrono::Utc;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

const PROTOCOL_VERSION: &str = "2024-11-05";

struct HttpSession {
    endpoint: String,
    session_id: Option<String>,
    initialized: bool,
    next_id: u64,
    call_count: u64,
    last_used_ms: i64,
}

struct StdioSession {
    command: String,
    args: Vec<String>,
    env: Vec<(String, String)>,
    cwd: Option<String>,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    stderr_tail: Arc<Mutex<String>>,
    next_id: u64,
    call_count: u64,
    last_used_ms: i64,
}

fn extract_kv_pairs(server: &Value, field: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    match server.get(field) {
        Some(Value::Object(map)) => {
            for (k, v) in map {
                let key = k.trim();
                if key.is_empty() {
                    continue;
                }
                let val = match v {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                pairs.push((key.to_string(), val));
            }
        }
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(trimmed) {
                for (k, v) in map {
                    let key = k.trim();
                    if key.is_empty() {
                        continue;
                    }
                    let val = match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    pairs.push((key.to_string(), val));
                }
            } else {
                for line in trimmed.lines() {
                    let l = line.trim();
                    if l.is_empty() || l.starts_with('#') {
                        continue;
                    }
                    if let Some((k, v)) = l.split_once('=').or_else(|| l.split_once(':')) {
                        let key = k.trim();
                        if !key.is_empty() {
                            pairs.push((key.to_string(), v.trim().to_string()));
                        }
                    }
                }
            }
        }
        _ => {}
    }
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    pairs
}

fn extract_cwd(server: &Value) -> Option<String> {
    server
        .get("cwd")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn http_pool() -> &'static Mutex<HashMap<String, HttpSession>> {
    static MAP: OnceLock<Mutex<HashMap<String, HttpSession>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn stdio_pool() -> &'static Mutex<HashMap<String, Arc<Mutex<StdioSession>>>> {
    static MAP: OnceLock<Mutex<HashMap<String, Arc<Mutex<StdioSession>>>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn server_key(server: &Value) -> String {
    server
        .get("id")
        .or_else(|| server.get("name"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "default".to_string())
}

fn parse_mcp_sse_or_json(body: &str, expected_id: Option<u64>) -> Result<Value, String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Ok(Value::Null);
    }
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Ok(v);
    }
    // Parse SSE-framed JSON-RPC responses (`data: {...}`).
    let mut last_json: Option<Value> = None;
    for line in trimmed.lines() {
        let l = line.trim();
        let Some(data) = l.strip_prefix("data:") else {
            continue;
        };
        let payload = data.trim();
        if payload.is_empty() || payload == "[DONE]" {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(payload) {
            if let Some(id) = expected_id {
                if v.get("id").and_then(|i| i.as_u64()) == Some(id) {
                    return Ok(v);
                }
            }
            last_json = Some(v);
        }
    }
    last_json.ok_or_else(|| format!("Unparseable MCP response: {}", trimmed.chars().take(240).collect::<String>()))
}

fn extract_result_text(result: &Value) -> String {
    result
        .get("content")
        .and_then(|c| c.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.get("text").and_then(|t| t.as_str()))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| serde_json::to_string(result).unwrap_or_default())
}

async fn http_send_rpc(
    http: &Client,
    endpoint: &str,
    session_id: Option<&str>,
    extra_headers: &[(String, String)],
    body: &Value,
    timeout_secs: u64,
    expected_id: Option<u64>,
) -> Result<(u16, Option<String>, Value), String> {
    let mut req = http
        .post(endpoint)
        .timeout(Duration::from_secs(timeout_secs))
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json");
    for (hk, hv) in extra_headers {
        let lower = hk.to_ascii_lowercase();
        if lower != "content-type" && lower != "accept" && lower != "mcp-session-id" {
            req = req.header(hk.as_str(), hv.as_str());
        }
    }
    if let Some(sid) = session_id {
        if !sid.is_empty() {
            req = req.header("Mcp-Session-Id", sid);
        }
    }
    let resp = req
        .json(body)
        .send()
        .await
        .map_err(|e| format!("MCP HTTP call failed: {e}"))?;
    let status = resp.status().as_u16();
    let new_sid = resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let text = resp.text().await.unwrap_or_default();
    if status >= 400 {
        return Ok((
            status,
            new_sid,
            json!({ "error": { "code": status, "message": text.chars().take(400).collect::<String>() } }),
        ));
    }
    let parsed = parse_mcp_sse_or_json(&text, expected_id)?;
    Ok((status, new_sid, parsed))
}

async fn send_http_method_pooled(
    http: &Client,
    key: &str,
    endpoint: &str,
    extra_headers: &[(String, String)],
    method: &str,
    params: Value,
    timeout_secs: u64,
) -> Result<(bool, Option<String>, u64, Value), String> {
    let mut retried = false;
    loop {
        let (mut sid, init_needed, req_id) = {
            let mut pool = http_pool().lock().await;
            let entry = pool.entry(key.to_string()).or_insert_with(|| HttpSession {
                endpoint: endpoint.to_string(),
                session_id: None,
                initialized: false,
                next_id: 1,
                call_count: 0,
                last_used_ms: Utc::now().timestamp_millis(),
            });
            if entry.endpoint != endpoint {
                entry.endpoint = endpoint.to_string();
                entry.session_id = None;
                entry.initialized = false;
            }
            let id = entry.next_id;
            entry.next_id += 1;
            (entry.session_id.clone(), !entry.initialized, id)
        };

        let reused_session = !init_needed;
        if init_needed {
            let init_req = json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "method": "initialize",
                "params": {
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {},
                    "clientInfo": { "name": "zeto", "version": env!("CARGO_PKG_VERSION") }
                }
            });
            let (status, new_sid, parsed) =
                http_send_rpc(http, endpoint, None, extra_headers, &init_req, timeout_secs, Some(req_id)).await?;
            if status < 400 && parsed.get("error").is_none() {
                sid = new_sid.clone();
                let notif = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
                let _ = http_send_rpc(http, endpoint, sid.as_deref(), extra_headers, &notif, 8, None).await;
                let mut pool = http_pool().lock().await;
                if let Some(entry) = pool.get_mut(key) {
                    entry.session_id = sid.clone();
                    entry.initialized = true;
                    entry.last_used_ms = Utc::now().timestamp_millis();
                }
            }
        }

        let call_id = {
            let mut pool = http_pool().lock().await;
            let entry = pool.entry(key.to_string()).or_insert_with(|| HttpSession {
                endpoint: endpoint.to_string(),
                session_id: sid.clone(),
                initialized: false,
                next_id: 1,
                call_count: 0,
                last_used_ms: Utc::now().timestamp_millis(),
            });
            let id = entry.next_id;
            entry.next_id += 1;
            id
        };
        let rpc_req = json!({
            "jsonrpc": "2.0",
            "id": call_id,
            "method": method,
            "params": params,
        });
        let (status, maybe_sid, parsed) =
            http_send_rpc(http, endpoint, sid.as_deref(), extra_headers, &rpc_req, timeout_secs, Some(call_id))
                .await?;

        if (status == 404 || status == 400) && reused_session && !retried {
            retried = true;
            let mut pool = http_pool().lock().await;
            if let Some(entry) = pool.get_mut(key) {
                entry.session_id = None;
                entry.initialized = false;
            }
            continue;
        }
        if let Some(err) = parsed.get("error") {
            return Err(format!("MCP error: {err}"));
        }
        let result = parsed.get("result").cloned().unwrap_or(parsed);
        let (final_sid, call_count) = {
            let mut pool = http_pool().lock().await;
            if let Some(entry) = pool.get_mut(key) {
                if let Some(ns) = maybe_sid {
                    entry.session_id = Some(ns);
                }
                entry.call_count += 1;
                entry.last_used_ms = Utc::now().timestamp_millis();
                (entry.session_id.clone(), entry.call_count)
            } else {
                (maybe_sid, 1)
            }
        };
        return Ok((reused_session, final_sid, call_count, result));
    }
}

async fn call_http_pooled(
    http: &Client,
    key: &str,
    endpoint: &str,
    extra_headers: &[(String, String)],
    tool_name: &str,
    args_val: &Value,
    timeout_secs: u64,
) -> Result<Value, String> {
    let (reused_session, final_sid, call_count, result) = send_http_method_pooled(
        http,
        key,
        endpoint,
        extra_headers,
        "tools/call",
        json!({ "name": tool_name, "arguments": args_val }),
        timeout_secs,
    )
    .await?;
    Ok(json!({
        "ok": true,
        "transport": "http",
        "pooled": reused_session,
        "sessionId": final_sid,
        "callCount": call_count,
        "result": result,
        "output": extract_result_text(&result),
    }))
}

async fn spawn_stdio_session(
    command: &str,
    args: &[String],
    env: &[(String, String)],
    cwd: Option<&str>,
    timeout_secs: u64,
) -> Result<StdioSession, String> {
    let mut cmd = Command::new(command);
    for a in args {
        cmd.arg(a);
    }
    for (ek, ev) in env {
        cmd.env(ek, ev);
    }
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    cmd.stdin(std::process::Stdio::piped());
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    cmd.kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start MCP server '{command}': {e}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "MCP stdio stdin unavailable.".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "MCP stdio stdout unavailable.".to_string())?;
    let stderr_tail = Arc::new(Mutex::new(String::new()));
    if let Some(stderr) = child.stderr.take() {
        let sink = stderr_tail.clone();
        tokio::spawn(async move {
            let mut er = BufReader::new(stderr);
            let mut line = String::new();
            while let Ok(n) = er.read_line(&mut line).await {
                if n == 0 {
                    break;
                }
                let mut g = sink.lock().await;
                g.push_str(&line);
                if g.len() > 2048 {
                    let drop_bytes = g.len() - 2048;
                    let mut cut = drop_bytes;
                    while cut < g.len() && !g.is_char_boundary(cut) {
                        cut += 1;
                    }
                    g.drain(..cut);
                }
                line.clear();
            }
        });
    }
    let mut reader = BufReader::new(stdout);

    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "zeto", "version": env!("CARGO_PKG_VERSION") }
        }
    });
    let init_line = format!("{init_req}\n");
    stdin
        .write_all(init_line.as_bytes())
        .await
        .map_err(|e| format!("Failed to write MCP initialize: {e}"))?;
    stdin
        .flush()
        .await
        .map_err(|e| format!("Failed to flush MCP initialize: {e}"))?;

    if let Err(e) = read_jsonrpc_response(&mut reader, 1, timeout_secs.min(15), Some(&stderr_tail)).await {
        let _ = child.kill().await;
        return Err(e);
    }

    let notif = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let _ = stdin.write_all(format!("{notif}\n").as_bytes()).await;
    let _ = stdin.flush().await;

    Ok(StdioSession {
        command: command.to_string(),
        args: args.to_vec(),
        env: env.to_vec(),
        cwd: cwd.map(ToString::to_string),
        child,
        stdin,
        stdout: reader,
        stderr_tail,
        next_id: 2,
        call_count: 0,
        last_used_ms: Utc::now().timestamp_millis(),
    })
}

async fn read_jsonrpc_response(
    reader: &mut BufReader<ChildStdout>,
    expected_id: u64,
    timeout_secs: u64,
    stderr_tail: Option<&Arc<Mutex<String>>>,
) -> Result<Value, String> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs);
    let mut line = String::new();
    loop {
        line.clear();
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(format!("MCP stdio call timed out after {timeout_secs}s."));
        }
        let n = tokio::time::timeout(remaining, reader.read_line(&mut line))
            .await
            .map_err(|_| format!("MCP stdio call timed out after {timeout_secs}s."))?
            .map_err(|e| format!("MCP stdio read failed: {e}"))?;
        if n == 0 {
            if let Some(tail_arc) = stderr_tail {
                // Brief yield so the stderr reader task flushes the final line.
                tokio::time::sleep(Duration::from_millis(40)).await;
                let tail = tail_arc.lock().await.trim().to_string();
                if !tail.is_empty() {
                    return Err(format!("MCP stdio process closed stdout unexpectedly. stderr: {tail}"));
                }
            }
            return Err("MCP stdio process closed stdout unexpectedly.".to_string());
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
            if parsed.get("id").and_then(|v| v.as_u64()) == Some(expected_id) {
                return Ok(parsed);
            }
        }
    }
}

async fn send_stdio_method_pooled(
    key: &str,
    command: &str,
    args: &[String],
    env: &[(String, String)],
    cwd: Option<&str>,
    method: &str,
    params: Value,
    timeout_secs: u64,
) -> Result<(bool, u64, Value), String> {
    let session_arc = {
        let mut pool = stdio_pool().lock().await;
        if let Some(existing) = pool.get(key) {
            existing.clone()
        } else {
            let fresh = spawn_stdio_session(command, args, env, cwd, timeout_secs).await?;
            let arc = Arc::new(Mutex::new(fresh));
            pool.insert(key.to_string(), arc.clone());
            arc
        }
    };

    let mut guard = session_arc.lock().await;
    let alive = guard.child.try_wait().ok().flatten().is_none();
    let config_changed = guard.command != command
        || guard.args != args
        || guard.env != env
        || guard.cwd.as_deref() != cwd;
    let mut pooled = alive && !config_changed;
    if !pooled {
        let _ = guard.child.kill().await;
        *guard = spawn_stdio_session(command, args, env, cwd, timeout_secs).await?;
    }

    for attempt in 0..2 {
        let req_id = guard.next_id;
        guard.next_id += 1;
        let rpc_req = json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "method": method,
            "params": params,
        });
        let write_ok = guard
            .stdin
            .write_all(format!("{rpc_req}\n").as_bytes())
            .await
            .is_ok()
            && guard.stdin.flush().await.is_ok();
        let stderr_ref = guard.stderr_tail.clone();
        let resp_res = if write_ok {
            read_jsonrpc_response(&mut guard.stdout, req_id, timeout_secs, Some(&stderr_ref)).await
        } else {
            Err("MCP stdio write failed.".into())
        };
        match resp_res {
            Ok(parsed) => {
                if let Some(err) = parsed.get("error") {
                    return Err(format!("MCP error: {err}"));
                }
                guard.call_count += 1;
                guard.last_used_ms = Utc::now().timestamp_millis();
                let result = parsed.get("result").cloned().unwrap_or(parsed);
                return Ok((pooled, guard.call_count, result));
            }
            Err(e) if attempt == 0 => {
                pooled = false;
                let _ = guard.child.kill().await;
                match spawn_stdio_session(command, args, env, cwd, timeout_secs).await {
                    Ok(fresh) => *guard = fresh,
                    Err(_) => return Err(e),
                }
            }
            Err(e) => return Err(e),
        }
    }
    Err("MCP stdio call failed.".into())
}

async fn call_stdio_pooled(
    key: &str,
    command: &str,
    args: &[String],
    env: &[(String, String)],
    cwd: Option<&str>,
    tool_name: &str,
    args_val: &Value,
    timeout_secs: u64,
) -> Result<Value, String> {
    let (pooled, call_count, result) = send_stdio_method_pooled(
        key,
        command,
        args,
        env,
        cwd,
        "tools/call",
        json!({ "name": tool_name, "arguments": args_val }),
        timeout_secs,
    )
    .await?;
    Ok(json!({
        "ok": true,
        "transport": "stdio",
        "pooled": pooled,
        "callCount": call_count,
        "result": result,
        "output": extract_result_text(&result),
    }))
}

pub async fn list_tools(
    http: &Client,
    server: &Value,
    timeout_secs: u64,
) -> Result<Value, String> {
    let key = server_key(server);
    let endpoint = server
        .get("endpoint")
        .or_else(|| server.get("url"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    let (transport, pooled, result) = if endpoint.starts_with("http://") || endpoint.starts_with("https://") {
        let extra_headers = extract_kv_pairs(server, "headers");
        let (p, _, _, res) =
            send_http_method_pooled(http, &key, endpoint, &extra_headers, "tools/list", json!({}), timeout_secs).await?;
        ("http", p, res)
    } else {
        let command = server
            .get("command")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if command.is_empty() {
            return Err(format!(
                "MCP server '{key}' has neither an HTTP endpoint nor a command."
            ));
        }
        let args: Vec<String> = server
            .get("args")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let env = extract_kv_pairs(server, "env");
        let cwd = extract_cwd(server);
        let (p, _, res) =
            send_stdio_method_pooled(&key, command, &args, &env, cwd.as_deref(), "tools/list", json!({}), timeout_secs).await?;
        ("stdio", p, res)
    };
    let tools: Vec<Value> = result
        .get("tools")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|t| {
                    json!({
                        "name": t.get("name").cloned().unwrap_or(Value::Null),
                        "description": t.get("description").and_then(|v| v.as_str()).unwrap_or(""),
                        "inputSchema": t.get("inputSchema").cloned().unwrap_or_else(|| json!({ "type": "object", "properties": {} })),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(json!({
        "ok": true,
        "server": key,
        "transport": transport,
        "pooled": pooled,
        "count": tools.len(),
        "tools": tools,
    }))
}

pub async fn call_tool(
    http: &Client,
    server: &Value,
    tool_name: &str,
    args_val: &Value,
    timeout_secs: u64,
) -> Result<Value, String> {
    let key = server_key(server);
    let endpoint = server
        .get("endpoint")
        .or_else(|| server.get("url"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if endpoint.starts_with("http://") || endpoint.starts_with("https://") {
        let extra_headers = extract_kv_pairs(server, "headers");
        return call_http_pooled(http, &key, endpoint, &extra_headers, tool_name, args_val, timeout_secs).await;
    }
    let command = server
        .get("command")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if command.is_empty() {
        return Err(format!(
            "MCP server '{key}' has neither an HTTP endpoint nor a command."
        ));
    }
    let args: Vec<String> = server
        .get("args")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default();
    let env = extract_kv_pairs(server, "env");
    let cwd = extract_cwd(server);
    call_stdio_pooled(&key, command, &args, &env, cwd.as_deref(), tool_name, args_val, timeout_secs).await
}

pub async fn active_keys() -> std::collections::BTreeSet<String> {
    let mut keys = std::collections::BTreeSet::new();
    {
        let pool = http_pool().lock().await;
        for (k, s) in pool.iter() {
            if s.initialized {
                keys.insert(k.to_ascii_lowercase());
            }
        }
    }
    let stdio_entries: Vec<(String, Arc<Mutex<StdioSession>>)> = {
        let pool = stdio_pool().lock().await;
        pool.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    };
    for (k, arc) in stdio_entries {
        if let Ok(mut s) = arc.try_lock() {
            if s.child.try_wait().ok().flatten().is_none() {
                keys.insert(k.to_ascii_lowercase());
            }
        } else {
            // Busy means actively handling a call right now.
            keys.insert(k.to_ascii_lowercase());
        }
    }
    keys
}

pub fn try_active_keys() -> std::collections::BTreeSet<String> {
    let mut keys = std::collections::BTreeSet::new();
    if let Ok(pool) = http_pool().try_lock() {
        for (k, s) in pool.iter() {
            if s.initialized {
                keys.insert(k.to_ascii_lowercase());
            }
        }
    }
    if let Ok(pool) = stdio_pool().try_lock() {
        for (k, arc) in pool.iter() {
            if let Ok(mut s) = arc.try_lock() {
                if s.child.try_wait().ok().flatten().is_none() {
                    keys.insert(k.to_ascii_lowercase());
                }
            } else {
                keys.insert(k.to_ascii_lowercase());
            }
        }
    }
    keys
}

pub async fn pool_status() -> Value {
    let mut sessions = Vec::new();
    {
        let pool = http_pool().lock().await;
        for (k, s) in pool.iter() {
            sessions.push(json!({
                "key": k,
                "transport": "http",
                "endpoint": s.endpoint,
                "initialized": s.initialized,
                "sessionId": s.session_id,
                "callCount": s.call_count,
                "lastUsedMs": s.last_used_ms,
            }));
        }
    }
    let stdio_entries: Vec<(String, Arc<Mutex<StdioSession>>)> = {
        let pool = stdio_pool().lock().await;
        pool.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    };
    for (k, arc) in stdio_entries {
        if let Ok(mut s) = arc.try_lock() {
            let alive = s.child.try_wait().ok().flatten().is_none();
            sessions.push(json!({
                "key": k,
                "transport": "stdio",
                "command": s.command,
                "alive": alive,
                "callCount": s.call_count,
                "lastUsedMs": s.last_used_ms,
            }));
        } else {
            sessions.push(json!({
                "key": k,
                "transport": "stdio",
                "busy": true,
            }));
        }
    }
    json!({
        "ok": true,
        "count": sessions.len(),
        "sessions": sessions,
    })
}

pub async fn reset_pool(target_key: Option<&str>) -> usize {
    let needle = target_key.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());
    let mut removed = 0usize;
    {
        let mut pool = http_pool().lock().await;
        match needle.as_deref() {
            Some(k) => {
                if pool.remove(k).is_some() {
                    removed += 1;
                }
            }
            None => {
                removed += pool.len();
                pool.clear();
            }
        }
    }
    let to_kill: Vec<Arc<Mutex<StdioSession>>> = {
        let mut pool = stdio_pool().lock().await;
        match needle.as_deref() {
            Some(k) => pool.remove(k).into_iter().collect(),
            None => pool.drain().map(|(_, v)| v).collect(),
        }
    };
    removed += to_kill.len();
    for arc in to_kill {
        let mut s = arc.lock().await;
        let _ = s.child.kill().await;
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_json_and_sse_framed_mcp_responses() {
        let plain = r#"{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"hi"}]}}"#;
        let p = parse_mcp_sse_or_json(plain, Some(2)).unwrap();
        assert_eq!(extract_result_text(&p["result"]), "hi");

        let sse = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"ok\":false}}\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"pooled\"}]}}\n";
        let s = parse_mcp_sse_or_json(sse, Some(3)).unwrap();
        assert_eq!(s["id"], 3);
        assert_eq!(extract_result_text(&s["result"]), "pooled");
    }

    #[test]
    fn server_key_normalizes_id_or_name() {
        assert_eq!(server_key(&json!({ "id": "GitHub-MCP" })), "github-mcp");
        assert_eq!(server_key(&json!({ "name": " Notion " })), "notion");
    }
}
