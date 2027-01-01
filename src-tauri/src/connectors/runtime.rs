use super::*;
use crate::db::{default_home_dir, now_time_label};
use crate::llm::LlmService;
use reqwest::Client;
use std::time::Duration;
/// Dispatch an incoming external message (Telegram, Discord, Slack, LINE, Matrix, Zulip, Mattermost, Signal, or Mobile Companion)
/// into Zeto's Main Assistant (`head-assistant`) or targeted chat/agent and return the assistant reply.
pub async fn dispatch_incoming_message(
    db: &ZetoDb,
    llm: &LlmService,
    events_tx: &tokio::sync::broadcast::Sender<Value>,
    connector_id: &str,
    platform_label: &str,
    sender_id: &str,
    sender_handle: Option<&str>,
    text: &str,
    target_override: Option<&str>,
) -> Result<String, String> {
    let Some(conn) = get_connector_decrypted(db, connector_id) else {
        return Err("Connector not found.".to_string());
    };
    let enabled = conn.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
    if !enabled {
        return Err("Connector is paused.".to_string());
    }
    let allowed: Vec<String> = conn
        .get("allowedUsers")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(ToString::to_string)).collect())
        .unwrap_or_default();
    if !is_sender_allowed(&allowed, sender_id, sender_handle) {
        let who = sender_handle.unwrap_or(sender_id);
        push_log(
            connector_id,
            "blocked",
            who,
            &format!("Sender '{sender_id}' is not in allowedUsers"),
            false,
            Some(events_tx),
        );
        return Err("Unauthorized sender (not in connector allowlist).".to_string());
    }

    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("Empty message.".to_string());
    }
    let who = sender_handle.unwrap_or(sender_id);
    push_log(connector_id, "in", who, trimmed, true, Some(events_tx));

    // Built-in quick slash commands
    if trimmed.eq_ignore_ascii_case("/ping") {
        let reply = "Pong from Zeto!".to_string();
        push_log(connector_id, "out", who, &reply, true, Some(events_tx));
        return Ok(reply);
    }
    if trimmed.eq_ignore_ascii_case("/status") {
        let asst = db.get_assistant().unwrap_or_else(|_| json!({}));
        let name = asst.get("name").and_then(|v| v.as_str()).unwrap_or("Zeto");
        let model = asst.get("modelId").and_then(|v| v.as_str()).unwrap_or("not configured");
        let runs = llm.list_background_runs().len();
        let wfs = crate::workflows::list_workflows(db).len();
        let reply = format!(
            "Zeto is online.\nAssistant: {name}\nModel: {model}\nWorkflows: {wfs}\nBackground runs: {runs}"
        );
        push_log(connector_id, "out", who, &reply, true, Some(events_tx));
        return Ok(reply);
    }

    let target_chat_id = target_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| conn.get("targetChatId").and_then(|v| v.as_str()))
        .unwrap_or("head-assistant");

    let is_assistant = target_chat_id == "head-assistant";
    let (model_id, reasoning, sys_prompt, history, ws_path, perm, mode) = if is_assistant {
        let asst = db.get_assistant().unwrap_or_else(|_| json!({}));
        let m = asst
            .get("modelId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let r = asst
            .get("reasoningEffort")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let instr = asst
            .get("instructions")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let hist = asst
            .get("messages")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let ws = db
            .list_groupies()
            .ok()
            .and_then(|gs| gs.into_iter().next())
            .and_then(|g| g.get("workspacePath").and_then(|v| v.as_str()).map(ToString::to_string))
            .unwrap_or_else(default_home_dir);
        (m, r, instr, hist, ws, "standard".to_string(), "goal".to_string())
    } else if let Some(chat) = db.get_chat(target_chat_id).ok().flatten() {
        let m = chat
            .get("modelId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let r = chat
            .get("reasoningEffort")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let instr = chat
            .get("systemPrompt")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let hist = chat
            .get("messages")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let ws = chat
            .get("workspacePath")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(default_home_dir);
        let perm = chat
            .get("permissionLevel")
            .and_then(|v| v.as_str())
            .unwrap_or("standard")
            .to_string();
        let mode = chat
            .get("mode")
            .and_then(|v| v.as_str())
            .unwrap_or("task")
            .to_string();
        (m, r, instr, hist, ws, perm, mode)
    } else {
        return Err(format!("Target chat '{target_chat_id}' not found."));
    };

    let prefixed_user = format!("[via {platform_label} · {who}] {trimmed}");
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<(String, Value)>();
    let result = llm
        .run_turn_stream(
            target_chat_id,
            None,
            &model_id,
            reasoning.as_deref(),
            &sys_prompt,
            &history,
            &prefixed_user,
            &[],
            Some(&ws_path),
            &perm,
            &mode,
            false,
            tx,
        )
        .await;

    match result {
        Ok((reply_text, _thinking, used_model, tool_events, _title, metrics)) => {
            let stamp = now_time_label();
            let user_msg = json!({
                "id": format!("u-conn-{}", uuid::Uuid::new_v4().simple()),
                "role": "user",
                "author": format!("{who} ({platform_label})"),
                "timestamp": stamp,
                "text": prefixed_user
            });
            let reply_msg = json!({
                "id": format!("a-conn-{}", uuid::Uuid::new_v4().simple()),
                "role": if is_assistant { "assistant" } else { "head-agent" },
                "author": if is_assistant { "Zeto" } else { "Agent" },
                "timestamp": now_time_label(),
                "text": reply_text,
                "modelId": used_model,
                "durationSec": ((metrics.thinking_duration_ms + metrics.answer_duration_ms) as f64) / 1000.0,
                "tokens": metrics.answer_tokens,
                "toolEvents": tool_events,
            });

            {
                static APPEND_LOCK: OnceLock<std::sync::Mutex<()>> = OnceLock::new();
                let _guard = APPEND_LOCK
                    .get_or_init(|| std::sync::Mutex::new(()))
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if is_assistant {
                    if let Ok(mut asst) = db.get_assistant() {
                        if let Some(arr) = asst.get_mut("messages").and_then(|v| v.as_array_mut()) {
                            arr.push(user_msg);
                            arr.push(reply_msg);
                        }
                        let _ = db.save_assistant(&asst);
                    }
                } else if let Ok(Some(mut chat)) = db.get_chat(target_chat_id) {
                    if let Some(arr) = chat.get_mut("messages").and_then(|v| v.as_array_mut()) {
                        arr.push(user_msg);
                        arr.push(reply_msg);
                    }
                    let _ = db.upsert_chat(&chat);
                }
            }

            push_log(connector_id, "out", who, &reply_text, !metrics.interrupted, Some(events_tx));
            Ok(reply_text)
        }
        Err(err) => {
            push_log(connector_id, "error", who, &err, false, Some(events_tx));
            Err(err)
        }
    }
}

/// Start a connector runtime (for Telegram, launches long-polling loop; for webhook/mobile, marks active).
pub fn start_connector(
    db: ZetoDb,
    llm: LlmService,
    events_tx: tokio::sync::broadcast::Sender<Value>,
    connector_id: &str,
) -> Result<Value, String> {
    let Some(conn) = get_connector_decrypted(&db, connector_id) else {
        return Err("Connector not found.".to_string());
    };
    let kind = conn.get("kind").and_then(|v| v.as_str()).unwrap_or("telegram");
    stop_connector_task(connector_id);

    match kind {
        "telegram" => {
            let token = conn
                .pointer("/config/botToken")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if token.is_empty() {
                return Err("Telegram Bot Token is required before starting.".to_string());
            }
            let cid = connector_id.to_string();
            let db_bg = db.clone();
            let llm_bg = llm.clone();
            let tx_bg = events_tx.clone();
            let handle = tokio::spawn(async move {
                run_telegram_poller(db_bg, llm_bg, tx_bg, cid, token).await;
            });
            if let Ok(mut rt) = runtime().lock() {
                rt.tasks.insert(connector_id.to_string(), handle);
                let st = rt.stats.entry(connector_id.to_string()).or_default();
                st.running = true;
                st.last_error = None;
            }
        }
        "matrix" => {
            let hs = conn
                .pointer("/config/homeserverUrl")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let tok = conn
                .pointer("/config/accessToken")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if hs.is_empty() || tok.is_empty() {
                return Err("Matrix Homeserver URL and Access Token are required before starting.".to_string());
            }
            let cid = connector_id.to_string();
            let db_bg = db.clone();
            let llm_bg = llm.clone();
            let tx_bg = events_tx.clone();
            let handle = tokio::spawn(async move {
                matrix::run_poller(db_bg, llm_bg, tx_bg, cid, hs, tok).await;
            });
            if let Ok(mut rt) = runtime().lock() {
                rt.tasks.insert(connector_id.to_string(), handle);
                let st = rt.stats.entry(connector_id.to_string()).or_default();
                st.running = true;
                st.last_error = None;
            }
        }
        "zulip" => {
            let site = conn
                .pointer("/config/siteUrl")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let email = conn
                .pointer("/config/botEmail")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let key = conn
                .pointer("/config/apiKey")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if site.is_empty() || email.is_empty() || key.is_empty() {
                return Err("Zulip Site URL, Bot Email, and API Key are required before starting.".to_string());
            }
            let cid = connector_id.to_string();
            let db_bg = db.clone();
            let llm_bg = llm.clone();
            let tx_bg = events_tx.clone();
            let handle = tokio::spawn(async move {
                zulip::run_poller(db_bg, llm_bg, tx_bg, cid, site, email, key).await;
            });
            if let Ok(mut rt) = runtime().lock() {
                rt.tasks.insert(connector_id.to_string(), handle);
                let st = rt.stats.entry(connector_id.to_string()).or_default();
                st.running = true;
                st.last_error = None;
            }
        }
        "signal" => {
            let base = conn
                .pointer("/config/apiBaseUrl")
                .and_then(|v| v.as_str())
                .unwrap_or(signal::DEFAULT_SIGNAL_API_BASE)
                .trim()
                .to_string();
            let phone = conn
                .pointer("/config/phoneNumber")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if phone.is_empty() {
                return Err("Signal Phone Number is required before starting.".to_string());
            }
            let cid = connector_id.to_string();
            let db_bg = db.clone();
            let llm_bg = llm.clone();
            let tx_bg = events_tx.clone();
            let handle = tokio::spawn(async move {
                signal::run_poller(db_bg, llm_bg, tx_bg, cid, base, phone).await;
            });
            if let Ok(mut rt) = runtime().lock() {
                rt.tasks.insert(connector_id.to_string(), handle);
                let st = rt.stats.entry(connector_id.to_string()).or_default();
                st.running = true;
                st.last_error = None;
            }
        }
        "ntfy" | "irc" | "email_imap" | "a2a" => {
            return Err(format!(
                "Live listener is not yet enabled for '{kind}'; use Test Connection to validate config."
            ));
        }
        _ => {
            if let Ok(mut rt) = runtime().lock() {
                let st = rt.stats.entry(connector_id.to_string()).or_default();
                st.running = true;
                st.last_error = None;
            }
        }
    }

    let _ = events_tx.send(json!({
        "type": "connector_updated",
        "connectorId": connector_id
    }));
    Ok(list_connectors_public(&db)
        .into_iter()
        .find(|c| c.get("id").and_then(|v| v.as_str()) == Some(connector_id))
        .unwrap_or_else(|| json!({ "id": connector_id, "running": true })))
}

pub fn auto_start_enabled_connectors(
    db: ZetoDb,
    llm: LlmService,
    events_tx: tokio::sync::broadcast::Sender<Value>,
) {
    for c in load_raw(&db) {
        let enabled = c.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
        let id = c.get("id").and_then(|v| v.as_str()).unwrap_or("");
        if enabled && !id.is_empty() {
            let _ = start_connector(db.clone(), llm.clone(), events_tx.clone(), id);
        }
    }
}

async fn send_telegram_reply(http: &Client, token: &str, chat_id: i64, text: &str) {
    let url = format!("https://api.telegram.org/bot{token}/sendMessage");
    for chunk in split_chunks(text, 4000) {
        let _ = http
            .post(&url)
            .timeout(Duration::from_secs(15))
            .json(&json!({
                "chat_id": chat_id,
                "text": chunk
            }))
            .send()
            .await;
    }
}

async fn run_telegram_poller(
    db: ZetoDb,
    llm: LlmService,
    events_tx: tokio::sync::broadcast::Sender<Value>,
    connector_id: String,
    token: String,
) {
    let http = Client::builder()
        .timeout(Duration::from_secs(35))
        .build()
        .unwrap_or_else(|_| Client::new());
    let offset_kv_key = format!("telegram_offset:{connector_id}");
    let mut offset: i64 = db
        .get_kv(&offset_kv_key)
        .ok()
        .flatten()
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let url = format!("https://api.telegram.org/bot{token}/getUpdates");
    let chat_locks: Arc<tokio::sync::Mutex<HashMap<i64, Arc<tokio::sync::Mutex<()>>>>> =
        Arc::new(tokio::sync::Mutex::new(HashMap::new()));

    loop {
        let resp = http
            .get(&url)
            .query(&[
                ("timeout", "25".to_string()),
                ("offset", offset.to_string()),
                ("allowed_updates", r#"["message"]"#.to_string()),
            ])
            .send()
            .await;

        match resp {
            Ok(r) if r.status().is_success() => {
                if let Ok(body) = r.json::<Value>().await {
                    if let Some(updates) = body.get("result").and_then(|v| v.as_array()) {
                        let prev_offset = offset;
                        for upd in updates {
                            if let Some(uid) = upd.get("update_id").and_then(|v| v.as_i64()) {
                                offset = offset.max(uid + 1);
                            }
                            let Some(msg) = upd.get("message") else { continue };
                            let Some(tg_chat_id) = msg.pointer("/chat/id").and_then(|v| v.as_i64()) else {
                                continue;
                            };
                            let text = msg
                                .get("text")
                                .or_else(|| msg.get("caption"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .trim()
                                .to_string();
                            if text.is_empty() {
                                continue;
                            }
                            let from_id = msg
                                .pointer("/from/id")
                                .and_then(|v| v.as_i64())
                                .map(|n| n.to_string())
                                .unwrap_or_else(|| tg_chat_id.to_string());
                            let username = msg
                                .pointer("/from/username")
                                .and_then(|v| v.as_str())
                                .map(|s| format!("@{s}"));

                            let lock_arc = {
                                let mut map = chat_locks.lock().await;
                                map.entry(tg_chat_id)
                                    .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                                    .clone()
                            };
                            let db_h = db.clone();
                            let llm_h = llm.clone();
                            let tx_h = events_tx.clone();
                            let cid_h = connector_id.clone();
                            let http_h = http.clone();
                            let tok_h = token.clone();
                            tokio::spawn(async move {
                                let _chat_guard = lock_arc.lock().await;
                                match dispatch_incoming_message(
                                    &db_h,
                                    &llm_h,
                                    &tx_h,
                                    &cid_h,
                                    "Telegram",
                                    &from_id,
                                    username.as_deref(),
                                    &text,
                                    None,
                                )
                                .await
                                {
                                    Ok(reply) => send_telegram_reply(&http_h, &tok_h, tg_chat_id, &reply).await,
                                    Err(err) if err.contains("Unauthorized sender") => {
                                        send_telegram_reply(
                                            &http_h,
                                            &tok_h,
                                            tg_chat_id,
                                            &format!("Access denied. Add your Telegram ID `{from_id}` to Zeto → Settings → Connectors → Allowed Users."),
                                        )
                                        .await;
                                    }
                                    Err(err) => {
                                        send_telegram_reply(&http_h, &tok_h, tg_chat_id, &format!("Zeto error: {err}")).await;
                                    }
                                }
                            });
                        }
                        if offset != prev_offset {
                            let _ = db.set_kv(&offset_kv_key, &json!(offset));
                        }
                    }
                }
            }
            Ok(r) => {
                let code = r.status().as_u16();
                let detail = r.text().await.unwrap_or_default();
                push_log(
                    &connector_id,
                    "error",
                    "Telegram",
                    &format!("Polling HTTP {code}: {}", detail.chars().take(120).collect::<String>()),
                    false,
                    Some(&events_tx),
                );
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
            Err(err) => {
                push_log(
                    &connector_id,
                    "error",
                    "Telegram",
                    &format!("Polling network error: {err}"),
                    false,
                    Some(&events_tx),
                );
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    }
}

pub async fn send_slack_reply(
    http: &Client,
    bot_token: &str,
    channel: &str,
    text: &str,
) -> Result<(), String> {
    for chunk in split_chunks(text, 3800) {
        let resp = http
            .post("https://slack.com/api/chat.postMessage")
            .bearer_auth(bot_token)
            .timeout(Duration::from_secs(15))
            .json(&json!({ "channel": channel, "text": chunk }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Slack HTTP {}", resp.status()));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Slack invalid JSON response: {e}"))?;
        if body.get("ok").and_then(|v| v.as_bool()) == Some(false) {
            let err_msg = body.get("error").and_then(|v| v.as_str()).unwrap_or("unknown_error");
            return Err(format!("Slack API error: {err_msg}"));
        }
    }
    Ok(())
}

pub async fn send_discord_reply(
    http: &Client,
    bot_token: &str,
    channel_id: &str,
    text: &str,
) -> Result<(), String> {
    let url = format!("https://discord.com/api/v10/channels/{channel_id}/messages");
    for chunk in split_chunks(text, 1950) {
        let resp = http
            .post(&url)
            .header("Authorization", format!("Bot {bot_token}"))
            .timeout(Duration::from_secs(15))
            .json(&json!({ "content": chunk }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Discord HTTP {}", resp.status()));
        }
    }
    Ok(())
}

pub async fn test_connector(db: &ZetoDb, id: &str) -> Result<Value, String> {
    let Some(conn) = get_connector_decrypted(db, id) else {
        return Err("Connector not found.".to_string());
    };
    let kind = conn.get("kind").and_then(|v| v.as_str()).unwrap_or("telegram");
    let cfg = conn.get("config").unwrap_or(&Value::Null);
    let http = Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .unwrap_or_else(|_| Client::new());

    match kind {
        "telegram" => {
            let tok = cfg.get("botToken").and_then(|v| v.as_str()).unwrap_or("").trim();
            if tok.is_empty() {
                return Err("Bot token is empty.".to_string());
            }
            let r = http
                .get(format!("https://api.telegram.org/bot{tok}/getMe"))
                .send()
                .await
                .map_err(|e| format!("Telegram unreachable: {e}"))?;
            let body: Value = r.json().await.map_err(|e| e.to_string())?;
            if body.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                let uname = body.pointer("/result/username").and_then(|v| v.as_str()).unwrap_or("bot");
                Ok(json!({ "ok": true, "detail": format!("Connected to Telegram bot @{uname}") }))
            } else {
                Err(body
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Invalid Telegram bot token.")
                    .to_string())
            }
        }
        "discord" => {
            let tok = cfg.get("botToken").and_then(|v| v.as_str()).unwrap_or("").trim();
            if tok.is_empty() {
                return Err("Discord Bot Token is empty.".to_string());
            }
            let r = http
                .get("https://discord.com/api/v10/users/@me")
                .header("Authorization", format!("Bot {tok}"))
                .send()
                .await
                .map_err(|e| format!("Discord API unreachable: {e}"))?;
            if r.status().is_success() {
                let body: Value = r.json().await.unwrap_or_else(|_| json!({}));
                let uname = body.get("username").and_then(|v| v.as_str()).unwrap_or("Discord Bot");
                Ok(json!({ "ok": true, "detail": format!("Connected to Discord bot {uname}") }))
            } else {
                Err(format!("Discord API returned HTTP {}", r.status()))
            }
        }
        "slack" => {
            let tok = cfg.get("botToken").and_then(|v| v.as_str()).unwrap_or("").trim();
            if tok.is_empty() {
                return Err("Slack Bot Token is empty.".to_string());
            }
            let r = http
                .post("https://slack.com/api/auth.test")
                .bearer_auth(tok)
                .send()
                .await
                .map_err(|e| format!("Slack API unreachable: {e}"))?;
            let body: Value = r.json().await.map_err(|e| e.to_string())?;
            if body.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                let team = body.get("team").and_then(|v| v.as_str()).unwrap_or("workspace");
                Ok(json!({ "ok": true, "detail": format!("Connected to Slack workspace {team}") }))
            } else {
                Err(body.get("error").and_then(|v| v.as_str()).unwrap_or("Slack auth failed.").to_string())
            }
        }
        "line" => line::test_line(&http, cfg).await,
        "matrix" => matrix::test_matrix(&http, cfg).await,
        "zulip" => zulip::test_zulip(&http, cfg).await,
        "mattermost" => mattermost::test_mattermost(&http, cfg).await,
        "signal" => signal::test_signal(&http, cfg).await,
        "ntfy" => ntfy::test_ntfy(&http, cfg).await,
        "irc" => {
            let parsed: irc::IrcConfig = serde_json::from_value(cfg.clone())
                .map_err(|e| format!("Invalid IRC configuration: {e}"))?;
            let valid = irc::validate_irc_config(&parsed)?;
            Ok(json!({ "ok": true, "detail": format!("IRC config validated for {}:{} ({})", valid.server, valid.port, valid.nick) }))
        }
        "email_imap" => {
            let parsed: email_imap::EmailConnectorConfig = serde_json::from_value(cfg.clone())
                .map_err(|e| format!("Invalid Email configuration: {e}"))?;
            let valid = email_imap::validate_email_config(&parsed)?;
            Ok(json!({ "ok": true, "detail": format!("Email IMAP/SMTP config validated for {} ({})", valid.from_address, valid.imap_host) }))
        }
        "a2a" => {
            let name = cfg.get("name").and_then(|v| v.as_str()).unwrap_or("Zeto A2A");
            let desc = cfg.get("description").and_then(|v| v.as_str()).unwrap_or("A2A connector");
            let endpoint = cfg.get("endpointUrl").or_else(|| cfg.get("url")).and_then(|v| v.as_str()).unwrap_or("");
            let tok = cfg.get("bearerToken").and_then(|v| v.as_str()).unwrap_or("").trim();
            if tok.is_empty() {
                return Err("A2A bearerToken is required.".to_string());
            }
            let _card = a2a::build_agent_card(
                name,
                desc,
                endpoint,
                a2a::A2A_PROTOCOL_VERSION,
                Vec::new(),
                true,
            )?;
            Ok(json!({ "ok": true, "detail": format!("A2A endpoint validated for {endpoint}") }))
        }
        "mobile_companion" => {
            let tok = cfg.get("pairToken").and_then(|v| v.as_str()).unwrap_or("").trim();
            if tok.is_empty() {
                return Err("No mobile pairing token configured.".to_string());
            }
            Ok(json!({ "ok": true, "detail": "Mobile Companion pairing token is active and encrypted at rest." }))
        }
        other => Err(format!("Unsupported connector kind '{other}'.")),
    }
}

/// Authenticate a paired Android/iOS Mobile Companion Bearer token in constant time.
pub fn authenticate_mobile_token(db: &ZetoDb, bearer_token: &str) -> Option<Value> {
    let provided = bearer_token.trim();
    if provided.is_empty() {
        return None;
    }
    for raw in load_raw(db) {
        if raw.get("kind").and_then(|v| v.as_str()) != Some("mobile_companion") {
            continue;
        }
        if !raw.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        let cfg = decrypt_secret_map(raw.get("config").unwrap_or(&json!({})));
        let expected = cfg.get("pairToken").and_then(|v| v.as_str()).unwrap_or("").trim();
        if !expected.is_empty() && constant_time_eq(expected.as_bytes(), provided.as_bytes()) {
            return Some(raw);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_enforces_paired_senders() {
        let empty: Vec<String> = vec![];
        assert!(is_sender_allowed(&empty, "12345", None));

        let paired = vec!["12345".to_string(), "@alice".to_string()];
        assert!(is_sender_allowed(&paired, "12345", None));
        assert!(is_sender_allowed(&paired, "99999", Some("@Alice")));
        assert!(!is_sender_allowed(&paired, "99999", Some("@mallory")));
    }

    #[test]
    fn chunks_long_replies_within_platform_limits() {
        let long = format!("{}\n{}", "a".repeat(2500), "b".repeat(2500));
        let chunks = split_chunks(&long, 4000);
        assert_eq!(chunks.len(), 2);
        assert!(chunks.iter().all(|c| c.chars().count() <= 4000));
    }

    #[test]
    fn verifies_slack_hmac_signature() {
        let body = br#"{"entry":[]}"#;
        let secret = "slack-signing-secret";
        let slack_ts = "1730000000";
        let mut base = format!("v0:{slack_ts}:").into_bytes();
        base.extend_from_slice(body);
        let slack_sig = format!("v0={}", hmac_sha256_hex(secret.as_bytes(), &base));
        assert!(verify_slack_signature(secret, slack_ts, body, &slack_sig));
        assert!(!verify_slack_signature("wrong", slack_ts, body, &slack_sig));
    }

    #[test]
    fn connector_secrets_encrypted_at_rest_and_mobile_token_authenticates() {
        let dir = std::env::temp_dir().join(format!("zeto-conn-test-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");

        let (pub_conn, pairing) = upsert_connector(
            &db,
            &json!({
                "kind": "mobile_companion",
                "name": "My Pixel Phone",
                "enabled": true,
                "targetChatId": "head-assistant",
                "config": { "platform": "android" }
            }),
            None,
            4201,
        )
        .expect("create mobile connector");

        let pair_obj = pairing.expect("one-time pairing payload");
        let raw_token = pair_obj["pairToken"].as_str().unwrap();
        assert!(raw_token.starts_with("zeto_mob_"));
        assert!(pub_conn.pointer("/config/pairToken").is_none());
        assert_eq!(pub_conn.pointer("/secrets/pairToken/configured"), Some(&json!(true)));

        // Raw redb record must store encrypted envelope, never plaintext pairToken
        let raw_list = load_raw(&db);
        let stored_ct = raw_list[0].pointer("/config/pairToken").and_then(|v| v.as_str()).unwrap();
        assert!(credentials::is_encrypted_envelope(stored_ct));
        assert!(!stored_ct.contains(raw_token));

        assert!(authenticate_mobile_token(&db, raw_token).is_some());
        assert!(authenticate_mobile_token(&db, "zeto_mob_wrong").is_none());

        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn normalizes_all_new_connector_kinds() {
        assert_eq!(normalize_kind("line"), "line");
        assert_eq!(normalize_kind("LINE"), "line");
        assert_eq!(normalize_kind("matrix"), "matrix");
        assert_eq!(normalize_kind("zulip"), "zulip");
        assert_eq!(normalize_kind("mattermost"), "mattermost");
        assert_eq!(normalize_kind("mm"), "mattermost");
        assert_eq!(normalize_kind("signal"), "signal");
        assert_eq!(normalize_kind("ntfy"), "ntfy");
        assert_eq!(normalize_kind("irc"), "irc");
        assert_eq!(normalize_kind("email_imap"), "email_imap");
        assert_eq!(normalize_kind("a2a"), "a2a");
        assert!(parse_kind("unknown_kind_xyz").is_err());
    }

    #[test]
    fn verifies_line_hmac_base64_signature() {
        let body = br#"{"events":[]}"#;
        let secret = "line-channel-secret";
        let mac = hmac_sha256_bytes(secret.as_bytes(), body);
        let valid_sig = base64::engine::general_purpose::STANDARD.encode(mac);
        assert!(verify_line_signature(secret, body, &valid_sig));
        assert!(!verify_line_signature("", body, &valid_sig));
        assert!(!verify_line_signature("   ", body, &valid_sig));
        assert!(!verify_line_signature(secret, body, ""));
        assert!(!verify_line_signature(secret, body, "invalid=="));
        assert!(!verify_line_signature("wrong-secret", body, &valid_sig));
        // RFC 4231 test case 2 ("Jefe" / "what do ya want for nothing?")
        let rfc_hex = hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            rfc_hex,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        let rfc_mac = hmac_sha256_bytes(b"Jefe", b"what do ya want for nothing?");
        let rfc_b64 = base64::engine::general_purpose::STANDARD.encode(rfc_mac);
        assert_eq!(rfc_b64, "W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEM=");
        assert!(verify_line_signature("Jefe", b"what do ya want for nothing?", &rfc_b64));
    }

    #[test]
    fn verifies_mattermost_webhook_token_fail_closed() {
        assert!(verify_mattermost_token("mm-secret-123", "mm-secret-123"));
        assert!(verify_mattermost_token(" mm-secret-123 ", "mm-secret-123"));
        assert!(!verify_mattermost_token("mm-secret-123", "mm-wrong"));
        assert!(!verify_mattermost_token("", ""));
        assert!(!verify_mattermost_token("", "anything"));
        assert!(!verify_mattermost_token("mm-secret-123", ""));
    }

    #[test]
    fn new_connector_secret_fields_encrypted_and_masked() {
        let dir = std::env::temp_dir().join(format!("zeto-conn-secrets-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");

        let cases = [
            ("line", json!({ "channelSecret": "sec-line-1", "channelAccessToken": "tok-line-1" }), vec!["channelSecret", "channelAccessToken"]),
            ("matrix", json!({ "homeserverUrl": "https://matrix.example.org", "accessToken": "tok-mx-1" }), vec!["accessToken"]),
            ("zulip", json!({ "siteUrl": "https://zulip.example.org", "botEmail": "bot@example.org", "apiKey": "key-zu-1" }), vec!["apiKey"]),
            ("mattermost", json!({ "serverUrl": "https://mm.example.org", "botToken": "tok-mm-1", "webhookToken": "wh-mm-1" }), vec!["botToken", "webhookToken"]),
        ];
        for (kind, cfg, secret_keys) in cases {
            let (pub_conn, _) = upsert_connector(
                &db,
                &json!({ "kind": kind, "name": kind, "enabled": false, "config": cfg }),
                None,
                4201,
            )
            .expect("create connector");
            let id = pub_conn["id"].as_str().unwrap().to_string();
            let raw_rec = load_raw(&db)
                .into_iter()
                .find(|c| c.get("id").and_then(|v| v.as_str()) == Some(&id))
                .expect("raw record stored");
            for key in secret_keys {
                assert!(pub_conn.pointer(&format!("/config/{key}")).is_none(), "{kind}.{key} leaked in config");
                assert_eq!(pub_conn.pointer(&format!("/secrets/{key}/configured")), Some(&json!(true)));
                let stored = raw_rec.pointer(&format!("/config/{key}")).and_then(|v| v.as_str()).unwrap();
                assert!(credentials::is_encrypted_envelope(stored), "{kind}.{key} not encrypted");
                let plain = cfg.get(key).and_then(|v| v.as_str()).unwrap();
                assert!(!stored.contains(plain), "{kind}.{key} stored plaintext");
            }
        }

        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
