use super::*;
use super::execution::{eval_switch_port, extract_for_each_items};
use crate::llm::LlmService;
use crate::powershell;
use std::time::Duration;

#[allow(clippy::too_many_arguments)]
pub(super) async fn run_single_node(
    db: &ZetoDb,
    llm: &LlmService,
    events_tx: &tokio::sync::broadcast::Sender<Value>,
    wf_id: &str,
    wf_name: &str,
    node: &Value,
    input: &Value,
    steps: &Map<String, Value>,
    trigger_kind: &str,
    caller_ceiling: Option<(crate::permissions::PermissionLevel, Option<&str>)>,
) -> (Result<Value, String>, &'static str) {
    let resolve_perm_ws = |cfg: &Value| -> (crate::permissions::PermissionLevel, Option<String>) {
        let node_perm = crate::permissions::PermissionLevel::parse(
            cfg.get("permissionLevel").and_then(|v| v.as_str()).unwrap_or("standard"),
        );
        let node_ws = cfg
            .get("workspacePath")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .or_else(|| {
                db.list_groupies()
                    .ok()
                    .and_then(|gs| gs.into_iter().next())
                    .and_then(|g| g.get("workspacePath").and_then(|v| v.as_str()).map(ToString::to_string))
            });
        match caller_ceiling {
            Some((ceil_perm, ceil_ws)) => {
                let eff_perm = node_perm.clamp_to(ceil_perm);
                let eff_ws = if eff_perm != crate::permissions::PermissionLevel::Full {
                    ceil_ws.map(ToString::to_string).or(node_ws)
                } else {
                    node_ws.or_else(|| ceil_ws.map(ToString::to_string))
                };
                (eff_perm, eff_ws)
            }
            None => (node_perm, node_ws),
        }
    };
    let ntype = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let cfg = node.get("config").unwrap_or(&Value::Null);

    match ntype {
        "trigger_manual" | "trigger_schedule" | "trigger_webhook" | "trigger_app_event" => {
            let mut obj = Map::new();
            obj.insert("trigger".into(), json!(trigger_kind));
            obj.insert("workflowId".into(), json!(wf_id));
            obj.insert("workflowName".into(), json!(wf_name));
            obj.insert("timestamp".into(), json!(Local::now().to_rfc3339()));
            obj.insert("payload".into(), input.clone());
            if let Some(in_obj) = input.as_object() {
                for (k, v) in in_obj {
                    obj.entry(k.clone()).or_insert_with(|| v.clone());
                }
            }
            (Ok(Value::Object(obj)), "out")
        }
        "http_request" => {
            let method = cfg
                .get("method")
                .and_then(|v| v.as_str())
                .unwrap_or("GET")
                .trim()
                .to_ascii_uppercase();
            let url = render_template_with_creds(
                cfg.get("url").and_then(|v| v.as_str()).unwrap_or("").trim(),
                input,
                steps,
                Some(db),
            );
            if url.is_empty() {
                return (Err("HTTP Request URL is empty.".into()), "out");
            }
            let timeout_ms = cfg
                .get("timeoutMs")
                .and_then(|v| v.as_u64())
                .unwrap_or(20_000)
                .clamp(1_000, 120_000);
            let client = match reqwest::Client::builder()
                .timeout(Duration::from_millis(timeout_ms))
                .build()
            {
                Ok(c) => c,
                Err(e) => return (Err(format!("HTTP client error: {e}")), "out"),
            };
            let req_method = reqwest::Method::from_bytes(method.as_bytes())
                .unwrap_or(reqwest::Method::GET);
            let mut req = client.request(req_method, &url);
            if let Some(cred_id) = cfg
                .get("credentialId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let (ckind, cdata) = match credentials::resolve_decrypted_credential(db, cred_id) {
                    Ok(pair) => pair,
                    Err(e) => return (Err(format!("Credential error: {e}")), "out"),
                };
                for (k, v) in credentials::headers_for_credential(&ckind, &cdata) {
                    req = req.header(k, v);
                }
            }
            if let Some(hdr_raw) = cfg.get("headersJson").and_then(|v| v.as_str()) {
                let hdr_str = render_template_with_creds(hdr_raw.trim(), input, steps, Some(db));
                if !hdr_str.is_empty() {
                    if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&hdr_str) {
                        for (k, v) in map {
                            if let Some(val_s) = v.as_str() {
                                req = req.header(k, val_s);
                            }
                        }
                    }
                }
            }
            if method != "GET" && method != "HEAD" {
                let body_raw = render_template_with_creds(
                    cfg.get("body").and_then(|v| v.as_str()).unwrap_or(""),
                    input,
                    steps,
                    Some(db),
                );
                if !body_raw.trim().is_empty() {
                    if let Ok(parsed) = serde_json::from_str::<Value>(&body_raw) {
                        req = req.json(&parsed);
                    } else {
                        req = req.body(body_raw);
                    }
                }
            }
            match req.send().await {
                Ok(resp) => {
                    let status = resp.status().as_u16();
                    let ok = resp.status().is_success();
                    let text = resp.text().await.unwrap_or_default();
                    let parsed_body = serde_json::from_str::<Value>(&text)
                        .unwrap_or_else(|_| json!(clip_str(&text, MAX_TEXT_FIELD)));
                    let out = json!({
                        "ok": ok,
                        "status": status,
                        "url": url,
                        "body": parsed_body,
                        "output": clip_str(&text, MAX_TEXT_FIELD),
                    });
                    if ok {
                        (Ok(out), "out")
                    } else {
                        (Err(format!("HTTP {status}: {}", clip_str(&text, 400))), "out")
                    }
                }
                Err(e) => (Err(format!("HTTP request failed: {e}")), "out"),
            }
        }
        "ai_agent" => {
            let model_id = cfg
                .get("modelId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let sys = render_template(
                cfg.get("systemPrompt").and_then(|v| v.as_str()).unwrap_or("You are a concise automation assistant."),
                input,
                steps,
            );
            let prompt = render_template(
                cfg.get("prompt").and_then(|v| v.as_str()).unwrap_or(""),
                input,
                steps,
            );
            if prompt.trim().is_empty() {
                return (Err("AI node prompt is empty.".into()), "out");
            }
            match llm
                .run_turn(&model_id, &sys, &[], &prompt, None, "sandbox")
                .await
            {
                Ok(turn) => {
                    let reply = turn
                        .get("reply")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let used = turn
                        .get("modelUsed")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&model_id)
                        .to_string();
                    (
                        Ok(json!({
                            "output": reply,
                            "text": reply,
                            "modelUsed": used,
                        })),
                        "out",
                    )
                }
                Err(e) => (Err(e), "out"),
            }
        }
        "powershell" => {
            let cmd = render_template_with_creds(
                cfg.get("command").and_then(|v| v.as_str()).unwrap_or("").trim(),
                input,
                steps,
                Some(db),
            );
            if cmd.is_empty() {
                return (Err("PowerShell command is empty.".into()), "out");
            }
            let cwd = cfg
                .get("cwd")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| render_template(s, input, steps));
            let (eff_perm, ws_owned) = resolve_perm_ws(cfg);
            let perm = eff_perm.as_str();
            match powershell::run_command(db, None, &cmd, cwd.as_deref(), perm, ws_owned.as_deref(), 45_000).await {
                Ok(res) => {
                    let stdout = res.get("stdout").and_then(|v| v.as_str()).unwrap_or("");
                    let stderr = res.get("stderr").and_then(|v| v.as_str()).unwrap_or("");
                    let code = res.get("exitCode").and_then(|v| v.as_i64()).unwrap_or(0);
                    let combined = if stderr.is_empty() {
                        stdout.to_string()
                    } else if stdout.is_empty() {
                        stderr.to_string()
                    } else {
                        format!("{stdout}\n{stderr}")
                    };
                    (
                        Ok(json!({
                            "exitCode": code,
                            "stdout": clip_str(stdout, MAX_TEXT_FIELD),
                            "stderr": clip_str(stderr, MAX_TEXT_FIELD),
                            "output": clip_str(combined.trim(), MAX_TEXT_FIELD),
                        })),
                        "out",
                    )
                }
                Err(e) => (Err(e), "out"),
            }
        }
        "if_condition" => {
            let passed = eval_condition(input, steps, cfg);
            let branch = if passed { "true" } else { "false" };
            let mut out = input.clone();
            if let Some(m) = out.as_object_mut() {
                m.insert("_condition".into(), json!(passed));
            }
            (Ok(out), branch)
        }
        "set_transform" => {
            let mut out = input.as_object().cloned().unwrap_or_default();
            let output_key = cfg
                .get("outputKey")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("output");
            let tmpl = cfg.get("template").and_then(|v| v.as_str()).unwrap_or("");
            if !tmpl.is_empty() {
                let rendered = render_template(tmpl, input, steps);
                out.insert(output_key.to_string(), json!(rendered));
            }
            if let Some(fields_raw) = cfg.get("fieldsJson").and_then(|v| v.as_str()) {
                let rendered_json = render_template(fields_raw.trim(), input, steps);
                if !rendered_json.is_empty() {
                    match serde_json::from_str::<Value>(&rendered_json) {
                        Ok(Value::Object(extra)) => {
                            for (k, v) in extra {
                                out.insert(k, v);
                            }
                        }
                        Ok(_) => {
                            return (Err("fieldsJson must be a JSON object.".into()), "out");
                        }
                        Err(e) => {
                            return (Err(format!("Invalid fieldsJson: {e}")), "out");
                        }
                    }
                }
            }
            (Ok(Value::Object(out)), "out")
        }
        "create_task" => {
            let title = render_template(
                cfg.get("title").and_then(|v| v.as_str()).unwrap_or("").trim(),
                input,
                steps,
            );
            if title.is_empty() {
                return (Err("Task title is empty.".into()), "out");
            }
            let desc = render_template(
                cfg.get("description").and_then(|v| v.as_str()).unwrap_or(""),
                input,
                steps,
            );
            let priority = cfg
                .get("priority")
                .and_then(|v| v.as_str())
                .unwrap_or("medium");
            let due_date = render_template(
                cfg.get("dueDate").and_then(|v| v.as_str()).unwrap_or(""),
                input,
                steps,
            );
            let task = json!({
                "id": format!("task-{}", uuid::Uuid::new_v4().simple()),
                "title": title,
                "description": desc,
                "priority": priority,
                "status": "todo",
                "dueDate": due_date,
                "source": format!("workflow:{wf_name}"),
                "createdAt": Local::now().format("%Y-%m-%d %H:%M").to_string(),
            });
            match db.upsert_task(&task) {
                Ok(saved) => {
                    let _ = events_tx.send(json!({ "type": "work_sync", "sync": "tasks" }));
                    (
                        Ok(json!({
                            "ok": true,
                            "task": saved,
                            "output": format!("Created task: {title}"),
                        })),
                        "out",
                    )
                }
                Err(e) => (Err(e), "out"),
            }
        }
        "notify" => {
            let title = render_template(
                cfg.get("title").and_then(|v| v.as_str()).unwrap_or(wf_name),
                input,
                steps,
            );
            let msg = render_template(
                cfg.get("message").and_then(|v| v.as_str()).unwrap_or("{{output}}"),
                input,
                steps,
            );
            let wake_ma = cfg
                .get("wakeAssistant")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let _ = events_tx.send(json!({
                "type": "workflow_notify",
                "workflowId": wf_id,
                "title": title,
                "message": msg,
            }));
            if wake_ma && !msg.trim().is_empty() {
                let _ = events_tx.send(json!({
                    "type": "schedule_wake",
                    "wake": {
                        "id": format!("wf-wake-{}", uuid::Uuid::new_v4().simple()),
                        "name": title,
                        "message": msg,
                        "schedule": "Workflow",
                        "firedAt": Local::now().format("%Y-%m-%d %H:%M").to_string(),
                        "chatId": "head-assistant",
                    },
                    "automations": db.list_automations().unwrap_or_default(),
                }));
            }
            (
                Ok(json!({
                    "ok": true,
                    "title": title,
                    "message": msg,
                    "output": msg,
                    "wokeAssistant": wake_ma,
                })),
                "out",
            )
        }
        "delay" => {
            let secs = cfg.get("seconds").and_then(|v| v.as_u64()).unwrap_or(2).clamp(1, 300);
            tokio::time::sleep(Duration::from_secs(secs)).await;
            let mut out = input.clone();
            if let Some(m) = out.as_object_mut() {
                m.insert("_delayedSeconds".into(), json!(secs));
            }
            (Ok(out), "out")
        }
        "file_read" => {
            let path = render_template(
                cfg.get("path").and_then(|v| v.as_str()).unwrap_or("").trim(),
                input,
                steps,
            );
            if path.is_empty() {
                return (Err("File path is empty.".into()), "out");
            }
            let (perm, ws) = resolve_perm_ws(cfg);
            if let Err(reason) = crate::permissions::check_read_path(std::path::Path::new(&path), ws.as_deref(), perm) {
                return (Err(reason), "out");
            }
            match tokio::fs::read_to_string(&path).await {
                Ok(text) => (
                    Ok(json!({
                        "path": path,
                        "output": clip_str(&text, MAX_TEXT_FIELD),
                        "bytes": text.len(),
                    })),
                    "out",
                ),
                Err(e) => (Err(format!("Failed to read '{path}': {e}")), "out"),
            }
        }
        "file_write" => {
            let path = render_template(
                cfg.get("path").and_then(|v| v.as_str()).unwrap_or("").trim(),
                input,
                steps,
            );
            if path.is_empty() {
                return (Err("File path is empty.".into()), "out");
            }
            let (perm, ws) = resolve_perm_ws(cfg);
            if let Err(reason) = crate::permissions::check_write_path(std::path::Path::new(&path), ws.as_deref(), perm) {
                return (Err(reason), "out");
            }
            let content = render_template(
                cfg.get("content").and_then(|v| v.as_str()).unwrap_or("{{output}}"),
                input,
                steps,
            );
            if let Some(parent) = std::path::Path::new(&path).parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = tokio::fs::create_dir_all(parent).await;
                }
            }
            let append = cfg.get("append").and_then(|v| v.as_bool()).unwrap_or(false);
            let res = if append {
                use tokio::io::AsyncWriteExt;
                match tokio::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&path)
                    .await
                {
                    Ok(mut f) => f.write_all(content.as_bytes()).await,
                    Err(e) => Err(e),
                }
            } else {
                tokio::fs::write(&path, content.as_bytes()).await
            };
            match res {
                Ok(()) => (
                    Ok(json!({
                        "ok": true,
                        "path": path,
                        "bytes": content.len(),
                        "output": format!("Wrote {} bytes to {path}", content.len()),
                    })),
                    "out",
                ),
                Err(e) => (Err(format!("Failed to write '{path}': {e}")), "out"),
            }
        }
        "switch" => {
            let port = eval_switch_port(input, steps, cfg);
            let mut out = input.clone();
            if let Some(m) = out.as_object_mut() {
                m.insert("_matchedBranch".into(), json!(port));
            }
            (Ok(out), port)
        }
        "for_each" => {
            let items = extract_for_each_items(input, steps, cfg);
            let count = items.len();
            (
                Ok(json!({
                    "items": items,
                    "count": count,
                    "output": format!("Split into {count} item(s)."),
                })),
                "out",
            )
        }
        "merge" => {
            let mut merged = Map::new();
            let mut items = Vec::new();
            for (k, v) in steps {
                merged.insert(k.clone(), v.clone());
                items.push(v.clone());
            }
            let count = merged.len();
            (
                Ok(json!({
                    "merged": merged,
                    "items": items,
                    "count": count,
                    "output": format!("Merged {count} upstream step(s)."),
                })),
                "out",
            )
        }
        "code" => {
            let runtime = cfg
                .get("runtime")
                .and_then(|v| v.as_str())
                .unwrap_or("powershell")
                .trim()
                .to_ascii_lowercase();
            let script = cfg
                .get("script")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if script.trim().is_empty() {
                return (Err("Code script is empty.".into()), "out");
            }
            let input_json = serde_json::to_string(input).unwrap_or_else(|_| "{}".into());
            let timeout_secs = cfg
                .get("timeoutSeconds")
                .and_then(|v| v.as_u64())
                .unwrap_or(20)
                .clamp(1, 60);
            let mut cmd = match runtime.as_str() {
                "node" => {
                    let mut c = tokio::process::Command::new("node");
                    c.arg("-e").arg(&script);
                    c
                }
                "python" | "py" => {
                    let py = if cfg!(windows) { "python" } else { "python3" };
                    let mut c = tokio::process::Command::new(py);
                    c.arg("-c").arg(&script);
                    c
                }
                "sh" | "bash" => {
                    let sh = if runtime == "bash" { "bash" } else { "sh" };
                    let mut c = tokio::process::Command::new(sh);
                    c.arg("-c").arg(&script);
                    c
                }
                _ => {
                    #[cfg(windows)]
                    {
                        let mut c = tokio::process::Command::new("powershell");
                        c.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
                        c
                    }
                    #[cfg(not(windows))]
                    {
                        let mut c = tokio::process::Command::new("sh");
                        c.args(["-c", &script]);
                        c
                    }
                }
            };
            cmd.env("ZETO_INPUT_JSON", &input_json);
            cmd.stdin(std::process::Stdio::piped());
            cmd.stdout(std::process::Stdio::piped());
            cmd.stderr(std::process::Stdio::piped());
            #[cfg(windows)]
            {
                cmd.creation_flags(0x0800_0000);
            }
            let mut child = match cmd.spawn() {
                Ok(ch) => ch,
                Err(e) => return (Err(format!("Failed to start {runtime}: {e}")), "out"),
            };
            if let Some(mut stdin) = child.stdin.take() {
                use tokio::io::AsyncWriteExt;
                let _ = stdin.write_all(input_json.as_bytes()).await;
            }
            let output_res = tokio::time::timeout(
                Duration::from_secs(timeout_secs),
                child.wait_with_output(),
            )
            .await;
            match output_res {
                Err(_) => (Err(format!("Code node timed out after {timeout_secs}s.")), "out"),
                Ok(Err(e)) => (Err(format!("Code node error: {e}")), "out"),
                Ok(Ok(out)) => {
                    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    if !out.status.success() {
                        return (
                            Err(format!(
                                "{runtime} exited with {}: {}",
                                out.status,
                                if stderr.is_empty() { &stdout } else { &stderr }
                            )),
                            "out",
                        );
                    }
                    if let Ok(parsed) = serde_json::from_str::<Value>(&stdout) {
                        if let Some(obj) = parsed.as_object() {
                            let mut val = parsed.clone();
                            if !obj.contains_key("output") {
                                if let Some(m) = val.as_object_mut() {
                                    m.insert("output".into(), json!(clip_str(&stdout, MAX_TEXT_FIELD)));
                                }
                            }
                            return (Ok(val), "out");
                        }
                        return (
                            Ok(json!({
                                "value": parsed,
                                "output": clip_str(&stdout, MAX_TEXT_FIELD),
                            })),
                            "out",
                        );
                    }
                    (
                        Ok(json!({
                            "stdout": clip_str(&stdout, MAX_TEXT_FIELD),
                            "stderr": clip_str(&stderr, 4_000),
                            "output": clip_str(&stdout, MAX_TEXT_FIELD),
                        })),
                        "out",
                    )
                }
            }
        }
        "browser_action" => {
            let action = cfg
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("read_dom")
                .trim()
                .to_ascii_lowercase();
            let url = render_template(
                cfg.get("url").and_then(|v| v.as_str()).unwrap_or("").trim(),
                input,
                steps,
            );
            let selector = render_template(
                cfg.get("selector").and_then(|v| v.as_str()).unwrap_or("").trim(),
                input,
                steps,
            );
            let text = render_template(
                cfg.get("text").and_then(|v| v.as_str()).unwrap_or(""),
                input,
                steps,
            );
            let tab_id = cfg
                .get("tabId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            match action.as_str() {
                "navigate" => {
                    if url.is_empty() {
                        return (Err("Browser URL is empty.".into()), "out");
                    }
                    match llm.browser.navigate_internal(&url, None).await {
                        Ok(v) => {
                            let summary = v
                                .get("title")
                                .and_then(|t| t.as_str())
                                .unwrap_or(&url)
                                .to_string();
                            (Ok(json!({ "ok": true, "url": url, "result": v, "output": summary })), "out")
                        }
                        Err(e) => (Err(format!("Browser navigate failed: {e}")), "out"),
                    }
                }
                "snapshot" => match llm.browser.snapshot_ax_tree(tab_id, 120).await {
                    Ok(v) => {
                        let txt = v
                            .get("snapshot")
                            .or_else(|| v.get("text"))
                            .and_then(|t| t.as_str())
                            .map(ToString::to_string)
                            .unwrap_or_else(|| serde_json::to_string(&v).unwrap_or_default());
                        (Ok(json!({ "ok": true, "snapshot": v, "output": clip_str(&txt, MAX_TEXT_FIELD) })), "out")
                    }
                    Err(e) => (Err(format!("Browser snapshot failed: {e}")), "out"),
                },
                "read_dom" => match llm.browser.read_internal_dom(100).await {
                    Ok(v) => {
                        let txt = v
                            .get("text")
                            .and_then(|t| t.as_str())
                            .map(ToString::to_string)
                            .unwrap_or_else(|| serde_json::to_string(&v).unwrap_or_default());
                        (Ok(json!({ "ok": true, "dom": v, "output": clip_str(&txt, MAX_TEXT_FIELD) })), "out")
                    }
                    Err(e) => (Err(format!("Browser read_dom failed: {e}")), "out"),
                },
                "click" => {
                    let body = json!({
                        "action": "click",
                        "selector": selector,
                        "ref": selector,
                        "tabId": tab_id,
                    });
                    match llm.browser.action_internal(&body).await {
                        Ok(v) => (Ok(json!({ "ok": true, "result": v, "output": format!("Clicked '{selector}'") })), "out"),
                        Err(e) => (Err(format!("Browser click failed: {e}")), "out"),
                    }
                }
                "type" => {
                    let body = json!({
                        "action": "type",
                        "selector": selector,
                        "ref": selector,
                        "text": text,
                        "tabId": tab_id,
                    });
                    match llm.browser.action_internal(&body).await {
                        Ok(v) => (Ok(json!({ "ok": true, "result": v, "output": format!("Typed into '{selector}'") })), "out"),
                        Err(e) => (Err(format!("Browser type failed: {e}")), "out"),
                    }
                }
                "close" => {
                    let v = llm.browser.close().await;
                    (Ok(json!({ "ok": true, "result": v, "output": "Closed internal browser." })), "out")
                }
                other => (Err(format!("Unknown browser_action: {other}")), "out"),
            }
        }
        "run_agent" => {
            let target_id = cfg
                .get("chatId")
                .and_then(|v| v.as_str())
                .unwrap_or("head-assistant")
                .trim()
                .to_string();
            let prompt = render_template(
                cfg.get("prompt").and_then(|v| v.as_str()).unwrap_or(""),
                input,
                steps,
            );
            if prompt.trim().is_empty() {
                return (Err("Agent prompt is empty.".into()), "out");
            }
            let override_perm = cfg
                .get("permissionLevel")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());

            let (agent_name, model_id, sys_prompt, perm_level, ws_path) = if target_id == "head-assistant" {
                let asst = db.get_assistant().unwrap_or_else(|_| json!({}));
                let name = asst.get("name").and_then(|v| v.as_str()).unwrap_or("Zeto").to_string();
                let mid = asst.get("modelId").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let sys = asst.get("systemPrompt").and_then(|v| v.as_str()).unwrap_or("You are Zeto, a concise personal assistant.").to_string();
                let perm = override_perm.unwrap_or("sandbox").to_string();
                (name, mid, sys, perm, None)
            } else {
                let Some(chat) = db.get_chat(&target_id).ok().flatten() else {
                    return (Err(format!("Target agent/chat '{target_id}' not found.")), "out");
                };
                let name = chat.get("title").and_then(|v| v.as_str()).unwrap_or(&target_id).to_string();
                let mid = chat.get("modelId").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let sys = chat.get("systemPrompt").and_then(|v| v.as_str()).unwrap_or("You are a helpful Zeto agent.").to_string();
                let perm = override_perm
                    .or_else(|| chat.get("permissionLevel").and_then(|v| v.as_str()))
                    .unwrap_or("sandbox")
                    .to_string();
                let ws = chat.get("workspacePath").and_then(|v| v.as_str()).map(ToString::to_string);
                (name, mid, sys, perm, ws)
            };

            match llm
                .run_turn(
                    &model_id,
                    &sys_prompt,
                    &[],
                    &prompt,
                    ws_path.as_deref(),
                    &perm_level,
                )
                .await
            {
                Ok(turn) => {
                    let reply = turn
                        .get("reply")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let used = turn
                        .get("modelUsed")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&model_id)
                        .to_string();
                    (
                        Ok(json!({
                            "ok": true,
                            "chatId": target_id,
                            "agentName": agent_name,
                            "modelUsed": used,
                            "output": reply,
                            "text": reply,
                        })),
                        "out",
                    )
                }
                Err(e) => (Err(format!("Agent '{agent_name}' failed: {e}")), "out"),
            }
        }
        "mcp_tool" => {
            let server_ref = cfg
                .get("serverId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let tool_name = render_template(
                cfg.get("toolName").and_then(|v| v.as_str()).unwrap_or("").trim(),
                input,
                steps,
            );
            if server_ref.is_empty() || tool_name.is_empty() {
                return (Err("MCP server and tool name are required.".into()), "out");
            }
            let args_raw = render_template(
                cfg.get("argsJson").and_then(|v| v.as_str()).unwrap_or("{}"),
                input,
                steps,
            );
            let args_val: Value = match serde_json::from_str::<Value>(&args_raw) {
                Ok(v) if v.is_object() => v,
                Ok(_) => return (Err("MCP arguments must be a JSON object.".into()), "out"),
                Err(e) => return (Err(format!("Invalid MCP arguments JSON: {e}")), "out"),
            };
            let needle = server_ref.to_ascii_lowercase();
            let found = db
                .list_plugins()
                .unwrap_or_default()
                .into_iter()
                .find(|p| {
                    p.get("kind").and_then(|v| v.as_str()) == Some("mcp")
                        && (p
                            .get("id")
                            .and_then(|v| v.as_str())
                            .map(|s| s.eq_ignore_ascii_case(&needle))
                            .unwrap_or(false)
                            || p.get("name")
                                .and_then(|v| v.as_str())
                                .map(|s| s.eq_ignore_ascii_case(&needle))
                                .unwrap_or(false))
                });
            let Some(server) = found else {
                return (Err(format!("MCP server '{server_ref}' not found.")), "out");
            };
            match crate::mcp_pool::call_tool(&llm.http, &server, &tool_name, &args_val, 25).await {
                Ok(mut res) => {
                    if let Some(m) = res.as_object_mut() {
                        m.insert("server".into(), json!(server_ref));
                        m.insert("tool".into(), json!(tool_name));
                    }
                    (Ok(res), "out")
                }
                Err(e) => (Err(e), "out"),
            }
        }
        other => (Err(format!("Unknown node type: {other}")), "out"),
    }
}
