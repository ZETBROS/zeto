use super::{constant_time_eq, hmac_sha256_bytes, split_chunks};
use base64::Engine;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Duration;

const LINE_API_BASE: &str = "https://api.line.me/v2/bot";

/// Verify `X-Line-Signature` against raw webhook body using HMAC-SHA256 + standard Base64.
/// Fail-closed: empty secret or empty/mismatched header always returns `false`.
pub fn verify_line_signature(channel_secret: &str, raw_body: &[u8], header_val: &str) -> bool {
    let secret = channel_secret.trim();
    let provided = header_val.trim();
    if secret.is_empty() || provided.is_empty() {
        return false;
    }
    let mac = hmac_sha256_bytes(secret.as_bytes(), raw_body);
    let expected = base64::engine::general_purpose::STANDARD.encode(mac);
    constant_time_eq(expected.as_bytes(), provided.as_bytes())
}

/// Send a free reply to a LINE webhook event using the single-use `replyToken`
/// (`POST /v2/bot/message/reply`). Reply messages do NOT consume LINE's paid/monthly
/// Push API quota on the free Communication Plan. Up to 5 text bubbles (5000 chars each)
/// are sent in one call.
pub async fn send_line_reply(
    http: &Client,
    channel_access_token: &str,
    reply_token: &str,
    text: &str,
) -> Result<(), String> {
    let tok = reply_token.trim();
    if tok.is_empty() {
        return Err("Missing LINE replyToken (only webhook replies are sent so zero paid Push quota is used).".to_string());
    }
    let messages: Vec<Value> = split_chunks(text, 5000)
        .into_iter()
        .take(5)
        .map(|chunk| json!({ "type": "text", "text": chunk }))
        .collect();
    if messages.is_empty() {
        return Ok(());
    }
    let url = format!("{LINE_API_BASE}/message/reply");
    let resp = http
        .post(&url)
        .bearer_auth(channel_access_token)
        .timeout(Duration::from_secs(15))
        .json(&json!({
            "replyToken": tok,
            "messages": messages,
        }))
        .send()
        .await
        .map_err(|e| format!("LINE reply failed: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let detail = resp.text().await.unwrap_or_default();
        return Err(format!(
            "LINE API HTTP {status}: {}",
            detail.chars().take(180).collect::<String>()
        ));
    }
    Ok(())
}

/// Verify LINE credentials via `GET /v2/bot/info` and confirm `channelSecret` is configured.
pub(super) async fn test_line(http: &Client, cfg: &Value) -> Result<Value, String> {
    let secret = cfg
        .get("channelSecret")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let token = cfg
        .get("channelAccessToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if secret.is_empty() {
        return Err("LINE Channel Secret is required.".to_string());
    }
    if token.is_empty() {
        return Err("LINE Channel Access Token is required.".to_string());
    }
    let resp = http
        .get(format!("{LINE_API_BASE}/info"))
        .bearer_auth(token)
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|e| format!("LINE API unreachable: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("LINE API returned HTTP {}", resp.status()));
    }
    let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    let display_name = body
        .get("displayName")
        .and_then(|v| v.as_str())
        .unwrap_or("LINE Bot");
    Ok(json!({
        "ok": true,
        "detail": format!("Connected to LINE Official Account '{display_name}' (free replyToken mode)")
    }))
}
