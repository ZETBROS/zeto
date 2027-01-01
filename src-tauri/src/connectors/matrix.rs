use super::{dispatch_incoming_message, push_log, split_chunks};
use crate::db::ZetoDb;
use crate::llm::LlmService;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

fn normalize_homeserver(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_string()
}

async fn whoami(http: &Client, homeserver: &str, access_token: &str) -> Result<String, String> {
    let url = format!("{homeserver}/_matrix/client/v3/account/whoami");
    let resp = http
        .get(&url)
        .bearer_auth(access_token)
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|e| format!("Matrix homeserver unreachable: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Matrix whoami returned HTTP {}", resp.status()));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Matrix whoami invalid JSON: {e}"))?;
    body.get("user_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .ok_or_else(|| "Matrix whoami response missing user_id.".to_string())
}

pub async fn send_matrix_reply(
    http: &Client,
    homeserver: &str,
    access_token: &str,
    room_id: &str,
    text: &str,
) -> Result<(), String> {
    let hs = normalize_homeserver(homeserver);
    let encoded_room = urlencoding::encode(room_id);
    for chunk in split_chunks(text, 4000) {
        let txn_id = uuid::Uuid::new_v4().simple().to_string();
        let url = format!(
            "{hs}/_matrix/client/v3/rooms/{encoded_room}/send/m.room.message/{txn_id}"
        );
        let resp = http
            .put(&url)
            .bearer_auth(access_token)
            .timeout(Duration::from_secs(15))
            .json(&json!({
                "msgtype": "m.text",
                "body": chunk
            }))
            .send()
            .await
            .map_err(|e| format!("Matrix send failed: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let detail = resp.text().await.unwrap_or_default();
            return Err(format!(
                "Matrix API HTTP {status}: {}",
                detail.chars().take(180).collect::<String>()
            ));
        }
    }
    Ok(())
}

pub(super) async fn test_matrix(http: &Client, cfg: &Value) -> Result<Value, String> {
    let hs = normalize_homeserver(
        cfg.get("homeserverUrl")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let token = cfg
        .get("accessToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if hs.is_empty() {
        return Err("Matrix Homeserver URL is required.".to_string());
    }
    if token.is_empty() {
        return Err("Matrix Access Token is required.".to_string());
    }
    let user_id = whoami(http, &hs, token).await?;
    Ok(json!({
        "ok": true,
        "detail": format!("Connected to Matrix as {user_id}")
    }))
}

pub(super) async fn run_poller(
    db: ZetoDb,
    llm: LlmService,
    events_tx: tokio::sync::broadcast::Sender<Value>,
    connector_id: String,
    homeserver_url: String,
    access_token: String,
) {
    let hs = normalize_homeserver(&homeserver_url);
    let http = Client::builder()
        .timeout(Duration::from_secs(40))
        .build()
        .unwrap_or_else(|_| Client::new());

    let self_user_id = loop {
        match whoami(&http, &hs, &access_token).await {
            Ok(uid) => break uid,
            Err(err) => {
                push_log(
                    &connector_id,
                    "error",
                    "Matrix",
                    &format!("whoami failed: {err}"),
                    false,
                    Some(&events_tx),
                );
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        }
    };

    let since_kv_key = format!("matrix_since:{connector_id}");
    let mut since: Option<String> = db
        .get_kv(&since_kv_key)
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToString::to_string))
        .filter(|s| !s.is_empty());

    let room_locks: Arc<tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        Arc::new(tokio::sync::Mutex::new(HashMap::new()));
    let sync_url = format!("{hs}/_matrix/client/v3/sync");

    loop {
        let mut req = http
            .get(&sync_url)
            .bearer_auth(&access_token)
            .timeout(Duration::from_secs(40))
            .query(&[("timeout", "30000")]);
        if let Some(ref s) = since {
            req = req.query(&[("since", s.as_str())]);
        }

        match req.send().await {
            Ok(resp) if resp.status().is_success() => {
                let Ok(body) = resp.json::<Value>().await else {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                };
                let was_initial = since.is_none();
                let next_batch = body
                    .get("next_batch")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);

                if !was_initial {
                    if let Some(rooms) = body.pointer("/rooms/join").and_then(|v| v.as_object()) {
                        for (room_id, room_obj) in rooms {
                            let Some(events) = room_obj
                                .pointer("/timeline/events")
                                .and_then(|v| v.as_array())
                            else {
                                continue;
                            };
                            for ev in events {
                                if ev.get("type").and_then(|v| v.as_str()) != Some("m.room.message")
                                {
                                    continue;
                                }
                                if ev.pointer("/content/msgtype").and_then(|v| v.as_str())
                                    != Some("m.text")
                                {
                                    continue;
                                }
                                let sender = ev
                                    .get("sender")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim()
                                    .to_string();
                                if sender.is_empty() || sender == self_user_id {
                                    continue;
                                }
                                let text = ev
                                    .pointer("/content/body")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim()
                                    .to_string();
                                if text.is_empty() {
                                    continue;
                                }

                                let lock_arc = {
                                    let mut map = room_locks.lock().await;
                                    map.entry(room_id.clone())
                                        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                                        .clone()
                                };
                                let db_h = db.clone();
                                let llm_h = llm.clone();
                                let tx_h = events_tx.clone();
                                let cid_h = connector_id.clone();
                                let http_h = http.clone();
                                let hs_h = hs.clone();
                                let tok_h = access_token.clone();
                                let room_h = room_id.clone();
                                tokio::spawn(async move {
                                    let _guard = lock_arc.lock().await;
                                    match dispatch_incoming_message(
                                        &db_h,
                                        &llm_h,
                                        &tx_h,
                                        &cid_h,
                                        "Matrix",
                                        &sender,
                                        Some(&sender),
                                        &text,
                                        None,
                                    )
                                    .await
                                    {
                                        Ok(reply) => {
                                            if let Err(e) = send_matrix_reply(
                                                &http_h, &hs_h, &tok_h, &room_h, &reply,
                                            )
                                            .await
                                            {
                                                push_log(
                                                    &cid_h,
                                                    "error",
                                                    "Matrix",
                                                    &e,
                                                    false,
                                                    Some(&tx_h),
                                                );
                                            }
                                        }
                                        Err(err) if err.contains("Unauthorized sender") => {
                                            let _ = send_matrix_reply(
                                                &http_h,
                                                &hs_h,
                                                &tok_h,
                                                &room_h,
                                                &format!("Access denied. Add your Matrix ID `{sender}` to Zeto → Messenger → Allowed Senders."),
                                            )
                                            .await;
                                        }
                                        Err(err) => {
                                            let _ = send_matrix_reply(
                                                &http_h,
                                                &hs_h,
                                                &tok_h,
                                                &room_h,
                                                &format!("Zeto error: {err}"),
                                            )
                                            .await;
                                        }
                                    }
                                });
                            }
                        }
                    }
                }

                if let Some(nb) = next_batch {
                    if since.as_deref() != Some(nb.as_str()) {
                        let _ = db.set_kv(&since_kv_key, &json!(nb));
                        since = Some(nb);
                    }
                }
            }
            Ok(resp) => {
                let code = resp.status().as_u16();
                let detail = resp.text().await.unwrap_or_default();
                push_log(
                    &connector_id,
                    "error",
                    "Matrix",
                    &format!(
                        "Sync HTTP {code}: {}",
                        detail.chars().take(120).collect::<String>()
                    ),
                    false,
                    Some(&events_tx),
                );
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
            Err(err) => {
                if !err.is_timeout() {
                    push_log(
                        &connector_id,
                        "error",
                        "Matrix",
                        &format!("Sync network error: {err}"),
                        false,
                        Some(&events_tx),
                    );
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
        }
    }
}
