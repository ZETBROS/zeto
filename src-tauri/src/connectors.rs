use crate::credentials;
use crate::db::{mask_secret, ZetoDb};
use base64::Engine;
use chrono::Local;
use rand::RngCore;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::task::JoinHandle;

pub mod a2a;
pub mod email_imap;
pub mod irc;
mod line;
mod matrix;
mod mattermost;
pub mod ntfy;
mod runtime;
mod signal;
pub mod zulip;

pub use self::line::{send_line_reply, verify_line_signature};
pub use self::mattermost::{
    resolve_mattermost_bot_username, send_mattermost_reply, verify_mattermost_token,
};
pub use self::runtime::{
    authenticate_mobile_token, auto_start_enabled_connectors, dispatch_incoming_message,
    send_discord_reply, send_slack_reply, start_connector, test_connector,
};
const CONNECTORS_KV: &str = "messaging_connectors";
const SECRET_FIELDS: [&str; 12] = [
    "botToken",
    "accessToken",
    "signingSecret",
    "verifyToken",
    "pairToken",
    "channelSecret",
    "channelAccessToken",
    "apiKey",
    "webhookToken",
    "bearerToken",
    "serverPassword",
    "password",
];

#[derive(Clone, Default)]
pub struct ConnectorStats {
    pub running: bool,
    pub last_error: Option<String>,
    pub last_message_at: Option<String>,
    pub messages_in: u64,
    pub messages_out: u64,
    pub recent_log: Vec<Value>,
}

struct RuntimeState {
    tasks: HashMap<String, JoinHandle<()>>,
    stats: HashMap<String, ConnectorStats>,
}

fn runtime() -> &'static Arc<Mutex<RuntimeState>> {
    static RT: OnceLock<Arc<Mutex<RuntimeState>>> = OnceLock::new();
    RT.get_or_init(|| {
        Arc::new(Mutex::new(RuntimeState {
            tasks: HashMap::new(),
            stats: HashMap::new(),
        }))
    })
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn hmac_sha256_bytes(secret: &[u8], data: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut key_block = [0u8; BLOCK];
    if secret.len() > BLOCK {
        let digest = Sha256::digest(secret);
        key_block[..digest.len()].copy_from_slice(&digest);
    } else {
        key_block[..secret.len()].copy_from_slice(secret);
    }
    let mut o_pad = [0x5cu8; BLOCK];
    let mut i_pad = [0x36u8; BLOCK];
    for i in 0..BLOCK {
        o_pad[i] ^= key_block[i];
        i_pad[i] ^= key_block[i];
    }
    let mut inner = Sha256::new();
    inner.update(i_pad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(o_pad);
    outer.update(inner_hash);
    let final_hash = outer.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&final_hash);
    out
}

pub fn hmac_sha256_hex(secret: &[u8], data: &[u8]) -> String {
    hmac_sha256_bytes(secret, data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn verify_slack_signature(
    signing_secret: &str,
    timestamp: &str,
    body: &[u8],
    signature_header: &str,
) -> bool {
    let clean_secret = signing_secret.trim();
    let ts = timestamp.trim();
    if clean_secret.is_empty() || ts.is_empty() {
        return false;
    }
    let provided = signature_header
        .trim()
        .strip_prefix("v0=")
        .unwrap_or("")
        .to_ascii_lowercase();
    if provided.len() != 64 {
        return false;
    }
    let mut base = format!("v0:{ts}:").into_bytes();
    base.extend_from_slice(body);
    let expected = hmac_sha256_hex(clean_secret.as_bytes(), &base);
    constant_time_eq(expected.as_bytes(), provided.as_bytes())
}

pub fn generate_pair_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    format!(
        "zeto_mob_{}",
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
    )
}

pub fn parse_kind(raw: &str) -> Result<&'static str, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "telegram" | "tg" => Ok("telegram"),
        "discord" => Ok("discord"),
        "slack" => Ok("slack"),
        "line" => Ok("line"),
        "matrix" => Ok("matrix"),
        "zulip" => Ok("zulip"),
        "mattermost" | "mm" => Ok("mattermost"),
        "signal" => Ok("signal"),
        "ntfy" => Ok("ntfy"),
        "irc" => Ok("irc"),
        "email_imap" | "email" | "imap" => Ok("email_imap"),
        "a2a" => Ok("a2a"),
        "mobile_companion" | "mobile" | "android" | "ios" => Ok("mobile_companion"),
        other => Err(format!("Unsupported connector kind '{other}'.")),
    }
}

pub fn normalize_kind(raw: &str) -> &'static str {
    parse_kind(raw).unwrap_or("telegram")
}

pub fn split_chunks(text: &str, max_chars: usize) -> Vec<String> {
    let clean = text.trim();
    if clean.is_empty() {
        return vec!["(empty reply)".to_string()];
    }
    let limit = max_chars.max(200);
    let mut out = Vec::new();
    let mut current = String::new();
    let mut cur_len = 0usize;

    for para in clean.split('\n') {
        let p_len = para.chars().count();
        if cur_len > 0 && cur_len + 1 + p_len > limit {
            out.push(std::mem::take(&mut current));
            cur_len = 0;
        }
        if p_len > limit {
            let mut slice = String::new();
            let mut slen = 0usize;
            for ch in para.chars() {
                slice.push(ch);
                slen += 1;
                if slen >= limit {
                    out.push(std::mem::take(&mut slice));
                    slen = 0;
                }
            }
            if !slice.is_empty() {
                current = slice;
                cur_len = slen;
            }
        } else {
            if !current.is_empty() {
                current.push('\n');
                cur_len += 1;
            }
            current.push_str(para);
            cur_len += p_len;
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// DM allowlist check:
/// - Empty allowlist means open (only recommended during initial testing; UI encourages pairing).
/// - Non-empty allowlist requires exact case-insensitive match on sender ID, phone number, or @username.
pub fn is_sender_allowed(allowed_users: &[String], sender_id: &str, sender_handle: Option<&str>) -> bool {
    let normalized_list: Vec<String> = allowed_users
        .iter()
        .map(|s| s.trim().trim_start_matches('@').to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if normalized_list.is_empty() {
        return true;
    }
    let sid = sender_id.trim().trim_start_matches('@').to_ascii_lowercase();
    if !sid.is_empty() && normalized_list.iter().any(|a| a == &sid || a == "*") {
        return true;
    }
    if let Some(h) = sender_handle {
        let sh = h.trim().trim_start_matches('@').to_ascii_lowercase();
        if !sh.is_empty() && normalized_list.iter().any(|a| a == &sh) {
            return true;
        }
    }
    false
}

fn load_raw(db: &ZetoDb) -> Vec<Value> {
    db.get_kv(CONNECTORS_KV)
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

fn save_raw(db: &ZetoDb, list: &[Value]) -> Result<(), String> {
    db.set_kv(CONNECTORS_KV, &json!(list))
}

fn decrypt_secret_map(cfg: &Value) -> Map<String, Value> {
    let mut out = cfg.as_object().cloned().unwrap_or_default();
    for field in SECRET_FIELDS {
        if let Some(raw) = out.get(field).and_then(|v| v.as_str()).map(ToString::to_string) {
            let plain = credentials::decrypt_secret_str(&raw).unwrap_or(raw);
            out.insert(field.into(), json!(plain));
        }
    }
    out
}

fn public_view(raw: &Value) -> Value {
    let id = raw.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let cfg = decrypt_secret_map(raw.get("config").unwrap_or(&json!({})));
    let mut safe_cfg = Map::new();
    let mut secret_hints = Map::new();
    for (k, v) in &cfg {
        if SECRET_FIELDS.contains(&k.as_str()) {
            let s = v.as_str().unwrap_or("");
            secret_hints.insert(
                k.clone(),
                json!({
                    "configured": !s.trim().is_empty(),
                    "masked": mask_secret(s),
                }),
            );
        } else {
            safe_cfg.insert(k.clone(), v.clone());
        }
    }

    let st = runtime()
        .lock()
        .ok()
        .and_then(|g| g.stats.get(&id).cloned())
        .unwrap_or_default();

    json!({
        "id": id,
        "kind": raw.get("kind").cloned().unwrap_or_else(|| json!("telegram")),
        "name": raw.get("name").cloned().unwrap_or_else(|| json!("Connector")),
        "enabled": raw.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false),
        "targetChatId": raw.get("targetChatId").cloned().unwrap_or_else(|| json!("head-assistant")),
        "allowedUsers": raw.get("allowedUsers").cloned().unwrap_or_else(|| json!([])),
        "config": Value::Object(safe_cfg),
        "secrets": Value::Object(secret_hints),
        "running": st.running,
        "lastError": st.last_error,
        "lastMessageAt": st.last_message_at,
        "messagesIn": st.messages_in,
        "messagesOut": st.messages_out,
        "recentLog": st.recent_log,
        "createdAt": raw.get("createdAt").cloned().unwrap_or(Value::Null),
        "updatedAt": raw.get("updatedAt").cloned().unwrap_or(Value::Null),
    })
}

pub fn list_connectors_public(db: &ZetoDb) -> Vec<Value> {
    load_raw(db).iter().map(public_view).collect()
}

pub fn get_connector_decrypted(db: &ZetoDb, id: &str) -> Option<Value> {
    let mut found = load_raw(db)
        .into_iter()
        .find(|c| c.get("id").and_then(|v| v.as_str()) == Some(id))?;
    let dec_cfg = decrypt_secret_map(found.get("config").unwrap_or(&json!({})));
    if let Some(m) = found.as_object_mut() {
        m.insert("config".into(), Value::Object(dec_cfg));
    }
    Some(found)
}

pub fn upsert_connector(
    db: &ZetoDb,
    raw: &Value,
    existing_id: Option<&str>,
    api_port: u16,
) -> Result<(Value, Option<Value>), String> {
    let kind = parse_kind(raw.get("kind").and_then(|v| v.as_str()).unwrap_or("telegram"))?;
    let name = raw
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(80).collect::<String>())
        .unwrap_or_else(|| match kind {
            "telegram" => "Telegram Bot".to_string(),
            "discord" => "Discord Bot".to_string(),
            "slack" => "Slack App".to_string(),
            "line" => "LINE Bot".to_string(),
            "matrix" => "Matrix Bot".to_string(),
            "zulip" => "Zulip Bot".to_string(),
            "mattermost" => "Mattermost Bot".to_string(),
            "signal" => "Signal".to_string(),
            "ntfy" => "ntfy Notifications".to_string(),
            "irc" => "IRC Client".to_string(),
            "email_imap" => "Email (IMAP/SMTP)".to_string(),
            "a2a" => "A2A Peer".to_string(),
            _ => "Mobile Companion".to_string(),
        });
    let enabled = raw.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
    let target_chat_id = raw
        .get("targetChatId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("head-assistant")
        .to_string();

    let allowed_users: Vec<String> = match raw.get("allowedUsers") {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(s)) => s
            .split([',', '\n'])
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect(),
        _ => Vec::new(),
    };

    let mut all = load_raw(db);
    let target_id = existing_id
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
        .unwrap_or_else(|| format!("conn-{}", uuid::Uuid::new_v4().simple()));

    let prev = all
        .iter()
        .find(|c| c.get("id").and_then(|v| v.as_str()) == Some(target_id.as_str()))
        .cloned();
    let prev_cfg = prev
        .as_ref()
        .and_then(|p| p.get("config"))
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    let incoming_cfg = raw
        .get("config")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();

    let mut next_cfg = prev_cfg.clone();
    for (k, v) in incoming_cfg {
        if SECRET_FIELDS.contains(&k.as_str()) {
            let s = v.as_str().unwrap_or("").trim();
            if !s.is_empty() {
                let enc = credentials::encrypt_secret_str(db, s)?;
                next_cfg.insert(k, json!(enc));
            }
        } else {
            next_cfg.insert(k, v);
        }
    }

    // Auto-generate encrypted pairToken for Mobile Companion connectors if missing or rotate requested.
    let mut one_time_pairing: Option<Value> = None;
    let rotate_token = raw.get("rotateToken").and_then(|v| v.as_bool()).unwrap_or(false);
    if kind == "mobile_companion"
        && (rotate_token
            || next_cfg
                .get("pairToken")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().is_empty())
                .unwrap_or(true))
    {
        let fresh_token = generate_pair_token();
        let enc = credentials::encrypt_secret_str(db, &fresh_token)?;
        next_cfg.insert("pairToken".into(), json!(enc));
        let relay = next_cfg
            .get("relayUrl")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("http://127.0.0.1:{api_port}"));
        one_time_pairing = Some(json!({
            "version": 1,
            "connectorId": target_id,
            "deviceName": name,
            "endpoint": relay,
            "pairToken": fresh_token,
            "commands": {
                "status": "/api/mobile/status",
                "command": "/api/mobile/command"
            }
        }));
    }

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let created_at = prev
        .as_ref()
        .and_then(|p| p.get("createdAt").cloned())
        .unwrap_or_else(|| json!(now));

    let record = json!({
        "id": target_id,
        "kind": kind,
        "name": name,
        "enabled": enabled,
        "targetChatId": target_chat_id,
        "allowedUsers": allowed_users,
        "config": Value::Object(next_cfg),
        "createdAt": created_at,
        "updatedAt": now,
    });

    if let Some(pos) = all
        .iter()
        .position(|c| c.get("id").and_then(|v| v.as_str()) == Some(target_id.as_str()))
    {
        all[pos] = record.clone();
    } else {
        all.insert(0, record.clone());
    }
    save_raw(db, &all)?;
    Ok((public_view(&record), one_time_pairing))
}

pub fn delete_connector(db: &ZetoDb, id: &str) -> Result<bool, String> {
    stop_connector_task(id);
    let mut all = load_raw(db);
    let before = all.len();
    all.retain(|c| c.get("id").and_then(|v| v.as_str()) != Some(id));
    if all.len() == before {
        return Ok(false);
    }
    save_raw(db, &all)?;
    if let Ok(mut rt) = runtime().lock() {
        rt.stats.remove(id);
    }
    Ok(true)
}

fn push_log(
    connector_id: &str,
    direction: &str,
    sender: &str,
    preview: &str,
    ok: bool,
    events_tx: Option<&tokio::sync::broadcast::Sender<Value>>,
) {
    let stamp = Local::now().format("%H:%M:%S").to_string();
    if let Ok(mut rt) = runtime().lock() {
        let st = rt.stats.entry(connector_id.to_string()).or_default();
        if direction == "in" {
            st.messages_in += 1;
            st.last_message_at = Some(stamp.clone());
        } else if direction == "out" {
            st.messages_out += 1;
        }
        if !ok {
            st.last_error = Some(preview.chars().take(180).collect());
        }
        st.recent_log.insert(
            0,
            json!({
                "time": stamp,
                "direction": direction,
                "sender": sender,
                "preview": preview.chars().take(180).collect::<String>(),
                "ok": ok,
            }),
        );
        st.recent_log.truncate(30);
    }
    if let Some(tx) = events_tx {
        let _ = tx.send(json!({
            "type": "connector_updated",
            "connectorId": connector_id
        }));
    }
}

pub fn stop_connector_task(id: &str) {
    if let Ok(mut rt) = runtime().lock() {
        if let Some(handle) = rt.tasks.remove(id) {
            handle.abort();
        }
        let st = rt.stats.entry(id.to_string()).or_default();
        st.running = false;
    }
}
