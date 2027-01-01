use super::{dispatch_incoming_message, push_log, split_chunks};
use crate::db::ZetoDb;
use crate::llm::LlmService;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

pub const DEFAULT_SIGNAL_API_BASE: &str = "http://127.0.0.1:8080";

fn normalize_base(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        DEFAULT_SIGNAL_API_BASE.to_string()
    } else {
        trimmed.to_string()
    }
}

pub async fn send_signal_reply(
    http: &Client,
    api_base_url: &str,
    phone_number: &str,
    recipient: &str,
    text: &str,
) -> Result<(), String> {
    let url = format!("{}/v2/send", normalize_base(api_base_url));
    for chunk in split_chunks(text, 4000) {
        let resp = http
            .post(&url)
            .timeout(Duration::from_secs(15))
            .json(&json!({
                "message": chunk,
                "number": phone_number,
                "recipients": [recipient]
            }))
            .send()
            .await
            .map_err(|e| format!("Signal send failed: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let detail = resp.text().await.unwrap_or_default();
            return Err(format!(
                "Signal API HTTP {status}: {}",
                detail.chars().take(180).collect::<String>()
            ));
        }
    }
    Ok(())
}

pub(super) async fn test_signal(http: &Client, cfg: &Value) -> Result<Value, String> {
    let base = normalize_base(
        cfg.get("apiBaseUrl")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let phone = cfg
        .get("phoneNumber")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if phone.is_empty() {
        return Err("Signal Phone Number is required.".to_string());
    }
    let resp = http
        .get(format!("{base}/v1/about"))
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|e| format!("signal-cli REST API unreachable at {base}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("signal-cli REST API returned HTTP {}", resp.status()));
    }
    Ok(json!({
        "ok": true,
        "detail": format!("Connected to signal-cli REST API at {base} ({phone})")
    }))
}

pub(super) async fn run_poller(
    db: ZetoDb,
    llm: LlmService,
    events_tx: tokio::sync::broadcast::Sender<Value>,
    connector_id: String,
    api_base_url: String,
    phone_number: String,
) {
    let base = normalize_base(&api_base_url);
    let http = Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap_or_else(|_| Client::new());
    let encoded_phone = urlencoding::encode(&phone_number);
    let receive_url = format!("{base}/v1/receive/{encoded_phone}");
    let sender_locks: Arc<tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        Arc::new(tokio::sync::Mutex::new(HashMap::new()));

    loop {
        match http
            .get(&receive_url)
            .timeout(Duration::from_secs(15))
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(Value::Array(items)) = resp.json::<Value>().await {
                    for item in items {
                        let Some(env) = item.get("envelope") else {
                            continue;
                        };
                        let text = env
                            .pointer("/dataMessage/message")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        if text.is_empty() {
                            continue;
                        }
                        let sender = env
                            .get("sourceNumber")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .or_else(|| {
                                env.get("source")
                                    .and_then(|v| v.as_str())
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                            })
                            .unwrap_or("")
                            .to_string();
                        if sender.is_empty() || sender == phone_number.trim() {
                            continue;
                        }
                        let source_name = env
                            .get("sourceName")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(ToString::to_string);

                        let lock_arc = {
                            let mut map = sender_locks.lock().await;
                            map.entry(sender.clone())
                                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                                .clone()
                        };
                        let db_h = db.clone();
                        let llm_h = llm.clone();
                        let tx_h = events_tx.clone();
                        let cid_h = connector_id.clone();
                        let http_h = http.clone();
                        let base_h = base.clone();
                        let phone_h = phone_number.clone();
                        tokio::spawn(async move {
                            let _guard = lock_arc.lock().await;
                            match dispatch_incoming_message(
                                &db_h,
                                &llm_h,
                                &tx_h,
                                &cid_h,
                                "Signal",
                                &sender,
                                source_name.as_deref(),
                                &text,
                                None,
                            )
                            .await
                            {
                                Ok(reply) => {
                                    if let Err(e) = send_signal_reply(
                                        &http_h, &base_h, &phone_h, &sender, &reply,
                                    )
                                    .await
                                    {
                                        push_log(
                                            &cid_h,
                                            "error",
                                            "Signal",
                                            &e,
                                            false,
                                            Some(&tx_h),
                                        );
                                    }
                                }
                                Err(err) if err.contains("Unauthorized sender") => {
                                    let _ = send_signal_reply(
                                        &http_h,
                                        &base_h,
                                        &phone_h,
                                        &sender,
                                        &format!("Access denied. Add `{sender}` to Zeto → Messenger → Allowed Senders."),
                                    )
                                    .await;
                                }
                                Err(err) => {
                                    let _ = send_signal_reply(
                                        &http_h,
                                        &base_h,
                                        &phone_h,
                                        &sender,
                                        &format!("Zeto error: {err}"),
                                    )
                                    .await;
                                }
                            }
                        });
                    }
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Ok(resp) => {
                let code = resp.status().as_u16();
                let detail = resp.text().await.unwrap_or_default();
                push_log(
                    &connector_id,
                    "error",
                    "Signal",
                    &format!(
                        "Receive HTTP {code}: {}",
                        detail.chars().take(120).collect::<String>()
                    ),
                    false,
                    Some(&events_tx),
                );
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
            Err(err) => {
                push_log(
                    &connector_id,
                    "error",
                    "Signal",
                    &format!("Receive network error: {err}"),
                    false,
                    Some(&events_tx),
                );
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    }
}
