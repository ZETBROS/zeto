use super::{constant_time_eq, split_chunks};
use reqwest::Client;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

fn normalize_server_url(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_string()
}

fn cache_key(server_url: &str, bot_token: &str) -> String {
    let digest = Sha256::digest(bot_token.trim().as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("{server_url}:{hex}")
}

fn bot_username_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Fail-closed constant-time verification for Mattermost outgoing webhook tokens.
pub fn verify_mattermost_token(expected_token: &str, supplied_token: &str) -> bool {
    let expected = expected_token.trim();
    let supplied = supplied_token.trim();
    if expected.is_empty() || supplied.is_empty() {
        return false;
    }
    constant_time_eq(expected.as_bytes(), supplied.as_bytes())
}

/// Fetch and cache the bot's Mattermost username so outgoing webhook events from itself are ignored.
pub async fn resolve_mattermost_bot_username(
    http: &Client,
    server_url: &str,
    bot_token: &str,
) -> Option<String> {
    let base = normalize_server_url(server_url);
    if base.is_empty() || bot_token.trim().is_empty() {
        return None;
    }
    let key = cache_key(&base, bot_token);
    if let Some(cached) = bot_username_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .cloned()
    {
        return Some(cached);
    }
    let resp = http
        .get(format!("{base}/api/v4/users/me"))
        .bearer_auth(bot_token)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: Value = resp.json().await.ok()?;
    let uname = body
        .get("username")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())?;
    bot_username_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, uname.clone());
    Some(uname)
}

pub async fn send_mattermost_reply(
    http: &Client,
    server_url: &str,
    bot_token: &str,
    channel_id: &str,
    root_id: Option<&str>,
    text: &str,
) -> Result<(), String> {
    let url = format!("{}/api/v4/posts", normalize_server_url(server_url));
    let root = root_id.map(str::trim).filter(|s| !s.is_empty());
    for chunk in split_chunks(text, 3900) {
        let mut payload = json!({
            "channel_id": channel_id,
            "message": chunk
        });
        if let Some(rid) = root {
            payload["root_id"] = json!(rid);
        }
        let resp = http
            .post(&url)
            .bearer_auth(bot_token)
            .timeout(Duration::from_secs(15))
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("Mattermost post failed: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let detail = resp.text().await.unwrap_or_default();
            return Err(format!(
                "Mattermost API HTTP {status}: {}",
                detail.chars().take(180).collect::<String>()
            ));
        }
    }
    Ok(())
}

pub(super) async fn test_mattermost(http: &Client, cfg: &Value) -> Result<Value, String> {
    let server_url = normalize_server_url(
        cfg.get("serverUrl")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let bot_token = cfg
        .get("botToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let webhook_token = cfg
        .get("webhookToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if server_url.is_empty() {
        return Err("Mattermost Server URL is required.".to_string());
    }
    if bot_token.is_empty() {
        return Err("Mattermost Bot Token is required.".to_string());
    }
    if webhook_token.is_empty() {
        return Err("Mattermost Outgoing Webhook Token is required.".to_string());
    }
    let resp = http
        .get(format!("{server_url}/api/v4/users/me"))
        .bearer_auth(bot_token)
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|e| format!("Mattermost unreachable: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Mattermost API returned HTTP {}", resp.status()));
    }
    let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    let uname = body
        .get("username")
        .and_then(|v| v.as_str())
        .unwrap_or("bot");
    if !uname.is_empty() {
        bot_username_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(cache_key(&server_url, bot_token), uname.to_ascii_lowercase());
    }
    Ok(json!({
        "ok": true,
        "detail": format!("Connected to Mattermost as @{uname}")
    }))
}
