use super::{dispatch_incoming_message, push_log, split_chunks};
use crate::db::ZetoDb;
use crate::llm::LlmService;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

fn normalize_site_url(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_string()
}

fn encode_form(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

async fn get_me(
    http: &Client,
    site_url: &str,
    bot_email: &str,
    api_key: &str,
) -> Result<(Option<i64>, String), String> {
    let url = format!("{site_url}/api/v1/users/me");
    let resp = http
        .get(&url)
        .basic_auth(bot_email, Some(api_key))
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|e| format!("Zulip unreachable: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Zulip auth returned HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Zulip invalid JSON: {e}"))?;
    if body.get("result").and_then(|v| v.as_str()) != Some("success") {
        let msg = body
            .get("msg")
            .and_then(|v| v.as_str())
            .unwrap_or("Zulip authentication failed.");
        return Err(msg.to_string());
    }
    let uid = body.get("user_id").and_then(|v| v.as_i64());
    let email = body
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or(bot_email)
        .to_string();
    Ok((uid, email))
}

async fn register_queue(
    http: &Client,
    site_url: &str,
    bot_email: &str,
    api_key: &str,
) -> Result<(String, i64), String> {
    let url = format!("{site_url}/api/v1/register");
    let body_str = encode_form(&[("event_types", r#"["message"]"#)]);
    let resp = http
        .post(&url)
        .basic_auth(bot_email, Some(api_key))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .timeout(Duration::from_secs(15))
        .body(body_str)
        .send()
        .await
        .map_err(|e| format!("Zulip register failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Zulip register HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Zulip register invalid JSON: {e}"))?;
    if body.get("result").and_then(|v| v.as_str()) != Some("success") {
        let msg = body
            .get("msg")
            .and_then(|v| v.as_str())
            .unwrap_or("Failed to register Zulip event queue.");
        return Err(msg.to_string());
    }
    let queue_id = body
        .get("queue_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Zulip register missing queue_id.".to_string())?
        .to_string();
    let last_event_id = body
        .get("last_event_id")
        .and_then(|v| v.as_i64())
        .unwrap_or(-1);
    Ok((queue_id, last_event_id))
}

pub async fn send_zulip_reply(
    http: &Client,
    site_url: &str,
    bot_email: &str,
    api_key: &str,
    msg_type: &str,
    to: &str,
    topic: Option<&str>,
    text: &str,
) -> Result<(), String> {
    let url = format!("{}/api/v1/messages", normalize_site_url(site_url));
    for chunk in split_chunks(text, 9500) {
        let form = if msg_type == "stream" {
            encode_form(&[
                ("type", "stream"),
                ("to", to),
                ("topic", topic.unwrap_or("general")),
                ("content", &chunk),
            ])
        } else {
            let recipients = serde_json::to_string(&[to]).unwrap_or_else(|_| format!("[\"{to}\"]"));
            encode_form(&[
                ("type", "private"),
                ("to", &recipients),
                ("content", &chunk),
            ])
        };
        let resp = http
            .post(&url)
            .basic_auth(bot_email, Some(api_key))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .timeout(Duration::from_secs(15))
            .body(form)
            .send()
            .await
            .map_err(|e| format!("Zulip send failed: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let detail = resp.text().await.unwrap_or_default();
            return Err(format!(
                "Zulip API HTTP {status}: {}",
                detail.chars().take(180).collect::<String>()
            ));
        }
    }
    Ok(())
}

pub(super) async fn test_zulip(http: &Client, cfg: &Value) -> Result<Value, String> {
    let site = normalize_site_url(cfg.get("siteUrl").and_then(|v| v.as_str()).unwrap_or(""));
    let email = cfg
        .get("botEmail")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let api_key = cfg
        .get("apiKey")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if site.is_empty() {
        return Err("Zulip Site URL is required.".to_string());
    }
    if email.is_empty() {
        return Err("Zulip Bot Email is required.".to_string());
    }
    if api_key.is_empty() {
        return Err("Zulip API Key is required.".to_string());
    }
    let (_uid, resolved_email) = get_me(http, &site, email, api_key).await?;
    Ok(json!({
        "ok": true,
        "detail": format!("Connected to Zulip as {resolved_email}")
    }))
}

pub(super) async fn run_poller(
    db: ZetoDb,
    llm: LlmService,
    events_tx: tokio::sync::broadcast::Sender<Value>,
    connector_id: String,
    site_url: String,
    bot_email: String,
    api_key: String,
) {
    let site = normalize_site_url(&site_url);
    let http = Client::builder()
        .timeout(Duration::from_secs(40))
        .build()
        .unwrap_or_else(|_| Client::new());

    let (self_user_id, self_email) = match get_me(&http, &site, &bot_email, &api_key).await {
        Ok(res) => res,
        Err(err) => {
            push_log(
                &connector_id,
                "error",
                "Zulip",
                &format!("users/me lookup failed (falling back to botEmail): {err}"),
                false,
                Some(&events_tx),
            );
            (None, bot_email.clone())
        }
    };
    let self_email_lc = self_email.trim().to_ascii_lowercase();

    let cursor_kv_key = format!("zulip_cursor:{connector_id}");
    let saved_cursor = db.get_kv(&cursor_kv_key).ok().flatten();
    let mut queue_id: Option<String> = saved_cursor
        .as_ref()
        .and_then(|v| v.get("queue_id"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let mut last_event_id: i64 = saved_cursor
        .as_ref()
        .and_then(|v| v.get("last_event_id"))
        .and_then(|v| v.as_i64())
        .unwrap_or(-1);

    let sender_locks: Arc<tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        Arc::new(tokio::sync::Mutex::new(HashMap::new()));
    let events_url = format!("{site}/api/v1/events");

    loop {
        let active_queue = match queue_id.clone() {
            Some(qid) => qid,
            None => match register_queue(&http, &site, &bot_email, &api_key).await {
                Ok((qid, lid)) => {
                    queue_id = Some(qid.clone());
                    last_event_id = lid;
                    let _ = db.set_kv(
                        &cursor_kv_key,
                        &json!({ "queue_id": qid, "last_event_id": lid }),
                    );
                    qid
                }
                Err(err) => {
                    push_log(
                        &connector_id,
                        "error",
                        "Zulip",
                        &err,
                        false,
                        Some(&events_tx),
                    );
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    continue;
                }
            },
        };

        let resp = http
            .get(&events_url)
            .basic_auth(&bot_email, Some(&api_key))
            .timeout(Duration::from_secs(40))
            .query(&[
                ("queue_id", active_queue.clone()),
                ("last_event_id", last_event_id.to_string()),
            ])
            .send()
            .await;

        match resp {
            Ok(r) => {
                let status = r.status();
                let Ok(body) = r.json::<Value>().await else {
                    if !status.is_success() {
                        push_log(
                            &connector_id,
                            "error",
                            "Zulip",
                            &format!("Events HTTP {status}"),
                            false,
                            Some(&events_tx),
                        );
                    }
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    continue;
                };
                if body.get("code").and_then(|v| v.as_str()) == Some("BAD_EVENT_QUEUE_ID") {
                    queue_id = None;
                    continue;
                }
                if body.get("result").and_then(|v| v.as_str()) != Some("success") {
                    let msg = body
                        .get("msg")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Zulip events error");
                    push_log(
                        &connector_id,
                        "error",
                        "Zulip",
                        &format!("HTTP {status}: {msg}"),
                        false,
                        Some(&events_tx),
                    );
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    continue;
                }

                let prev_id = last_event_id;
                if let Some(events) = body.get("events").and_then(|v| v.as_array()) {
                    for ev in events {
                        if let Some(eid) = ev.get("id").and_then(|v| v.as_i64()) {
                            last_event_id = last_event_id.max(eid);
                        }
                        if ev.get("type").and_then(|v| v.as_str()) != Some("message") {
                            continue;
                        }
                        let Some(msg) = ev.get("message") else {
                            continue;
                        };
                        let sender_email = msg
                            .get("sender_email")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let sender_id = msg.get("sender_id").and_then(|v| v.as_i64());
                        if sender_email.eq_ignore_ascii_case(&self_email_lc)
                            || sender_email.eq_ignore_ascii_case(bot_email.trim())
                        {
                            continue;
                        }
                        if self_user_id.is_some() && sender_id == self_user_id {
                            continue;
                        }
                        let text = msg
                            .get("content")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        if sender_email.is_empty() || text.is_empty() {
                            continue;
                        }

                        let msg_type = msg
                            .get("type")
                            .and_then(|v| v.as_str())
                            .unwrap_or("private")
                            .to_string();
                        let (reply_to, reply_topic) = if msg_type == "stream" {
                            let stream = msg
                                .get("display_recipient")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let topic = msg
                                .get("subject")
                                .and_then(|v| v.as_str())
                                .unwrap_or("general")
                                .to_string();
                            (stream, Some(topic))
                        } else {
                            (sender_email.clone(), None)
                        };
                        if reply_to.is_empty() {
                            continue;
                        }

                        let lock_key = format!("{msg_type}:{reply_to}:{sender_email}");
                        let lock_arc = {
                            let mut map = sender_locks.lock().await;
                            map.entry(lock_key)
                                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                                .clone()
                        };
                        let db_h = db.clone();
                        let llm_h = llm.clone();
                        let tx_h = events_tx.clone();
                        let cid_h = connector_id.clone();
                        let http_h = http.clone();
                        let site_h = site.clone();
                        let email_h = bot_email.clone();
                        let key_h = api_key.clone();
                        let handle = msg
                            .get("sender_full_name")
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string)
                            .or_else(|| Some(sender_email.clone()));
                        tokio::spawn(async move {
                            let _guard = lock_arc.lock().await;
                            match dispatch_incoming_message(
                                &db_h,
                                &llm_h,
                                &tx_h,
                                &cid_h,
                                "Zulip",
                                &sender_email,
                                handle.as_deref(),
                                &text,
                                None,
                            )
                            .await
                            {
                                Ok(reply) => {
                                    if let Err(e) = send_zulip_reply(
                                        &http_h,
                                        &site_h,
                                        &email_h,
                                        &key_h,
                                        &msg_type,
                                        &reply_to,
                                        reply_topic.as_deref(),
                                        &reply,
                                    )
                                    .await
                                    {
                                        push_log(
                                            &cid_h,
                                            "error",
                                            "Zulip",
                                            &e,
                                            false,
                                            Some(&tx_h),
                                        );
                                    }
                                }
                                Err(err) if err.contains("Unauthorized sender") => {
                                    let _ = send_zulip_reply(
                                        &http_h,
                                        &site_h,
                                        &email_h,
                                        &key_h,
                                        &msg_type,
                                        &reply_to,
                                        reply_topic.as_deref(),
                                        &format!("Access denied. Add `{sender_email}` to Zeto → Messenger → Allowed Senders."),
                                    )
                                    .await;
                                }
                                Err(err) => {
                                    let _ = send_zulip_reply(
                                        &http_h,
                                        &site_h,
                                        &email_h,
                                        &key_h,
                                        &msg_type,
                                        &reply_to,
                                        reply_topic.as_deref(),
                                        &format!("Zeto error: {err}"),
                                    )
                                    .await;
                                }
                            }
                        });
                    }
                }
                if last_event_id != prev_id {
                    let _ = db.set_kv(
                        &cursor_kv_key,
                        &json!({ "queue_id": active_queue, "last_event_id": last_event_id }),
                    );
                }
            }
            Err(err) => {
                if !err.is_timeout() {
                    push_log(
                        &connector_id,
                        "error",
                        "Zulip",
                        &format!("Events network error: {err}"),
                        false,
                        Some(&events_tx),
                    );
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
        }
    }
}
