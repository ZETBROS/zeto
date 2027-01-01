use crate::db::{mask_secret, ZetoDb};
use base64::Engine;
use chrono::Local;
use serde_json::{json, Map, Value};

const CREDS_KV: &str = "encrypted_credentials";
#[cfg(windows)]
const DPAPI_ENTROPY: &[u8] = b"zeto.credential.vault.v1";

#[path = "credentials_vault.rs"]
#[cfg_attr(windows, allow(dead_code))]
mod aesgcm_vault;

// ── Windows DPAPI Encryption (zero external crates, OS user-bound) ───────────
#[cfg(windows)]
mod dpapi {
    use std::ptr;

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x01;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut core::ffi::c_void,
            p_prompt_struct: *mut core::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut core::ffi::c_void,
            p_prompt_struct: *mut core::ffi::c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    }

    pub fn protect(plaintext: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String> {
        let in_blob = DataBlob {
            cb_data: u32::try_from(plaintext.len()).map_err(|_| "Secret too large.".to_string())?,
            pb_data: plaintext.as_ptr() as *mut u8,
        };
        let entropy_blob = DataBlob {
            cb_data: u32::try_from(entropy.len()).map_err(|_| "Entropy too large.".to_string())?,
            pb_data: entropy.as_ptr() as *mut u8,
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                ptr::null(),
                &entropy_blob,
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err("Windows DPAPI CryptProtectData failed.".to_string());
        }
        let result = unsafe {
            std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec()
        };
        unsafe {
            LocalFree(out_blob.pb_data as *mut core::ffi::c_void);
        }
        Ok(result)
    }

    pub fn unprotect(ciphertext: &[u8], entropy: &[u8]) -> Result<Vec<u8>, String> {
        let in_blob = DataBlob {
            cb_data: u32::try_from(ciphertext.len()).map_err(|_| "Ciphertext too large.".to_string())?,
            pb_data: ciphertext.as_ptr() as *mut u8,
        };
        let entropy_blob = DataBlob {
            cb_data: u32::try_from(entropy.len()).map_err(|_| "Entropy too large.".to_string())?,
            pb_data: entropy.as_ptr() as *mut u8,
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                &entropy_blob,
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err("Windows DPAPI CryptUnprotectData failed.".to_string());
        }
        let result = unsafe {
            std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize).to_vec()
        };
        unsafe {
            LocalFree(out_blob.pb_data as *mut core::ffi::c_void);
        }
        Ok(result)
    }
}

pub fn encrypt_json(db: &ZetoDb, val: &Value) -> Result<String, String> {
    let bytes = serde_json::to_vec(val).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        // DPAPI is bound to the OS user; there is no vault key that could be replaced.
        let _ = db;
        let protected = dpapi::protect(&bytes, DPAPI_ENTROPY)?;
        Ok(format!(
            "dpapi:v1:{}",
            base64::engine::general_purpose::STANDARD.encode(protected)
        ))
    }
    #[cfg(not(windows))]
    {
        encrypt_with_vault_key(db, &bytes, aesgcm_vault::os_master_key)
    }
}

/// AES-GCM encryption for storage. `resolve_key` is told whether stored records already
/// depend on a vault key, in which case it must fail rather than create a replacement.
#[cfg_attr(windows, allow(dead_code))]
fn encrypt_with_vault_key(
    db: &ZetoDb,
    bytes: &[u8],
    resolve_key: impl FnOnce(bool) -> Result<[u8; 32], String>,
) -> Result<String, String> {
    let key = resolve_key(db.has_vault_encrypted_records()?)?;
    aesgcm_vault::encrypt_with_key(&key, bytes)
}

pub fn decrypt_json(envelope: &str) -> Result<Value, String> {
    #[cfg(windows)]
    {
        let b64 = envelope
            .strip_prefix("dpapi:v1:")
            .ok_or_else(|| "Unsupported credential envelope format.".to_string())?;
        let raw = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|e| format!("Invalid credential encoding: {e}"))?;
        let plain = dpapi::unprotect(&raw, DPAPI_ENTROPY)?;
        serde_json::from_slice(&plain).map_err(|e| format!("Corrupt credential payload: {e}"))
    }
    #[cfg(not(windows))]
    {
        let key = aesgcm_vault::os_master_key(true)?;
        let plain = aesgcm_vault::decrypt_with_key(&key, envelope)?;
        serde_json::from_slice(&plain).map_err(|e| format!("Corrupt credential payload: {e}"))
    }
}

pub fn is_encrypted_envelope(raw: &str) -> bool {
    let t = raw.trim();
    t.starts_with("dpapi:v1:") || t.starts_with("aesgcm:v1:")
}

pub fn encrypt_secret_str(db: &ZetoDb, plain: &str) -> Result<String, String> {
    let trimmed = plain.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if is_encrypted_envelope(trimmed) {
        return Ok(trimmed.to_string());
    }
    encrypt_json(db, &json!({ "v": trimmed }))
}

pub fn decrypt_secret_str(stored: &str) -> Result<String, String> {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if !is_encrypted_envelope(trimmed) {
        // Transparent backward compatibility for pre-encryption plaintext records.
        return Ok(trimmed.to_string());
    }
    let val = decrypt_json(trimmed)?;
    Ok(val
        .get("v")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string())
}

// ── Vault CRUD ───────────────────────────────────────────────────────────────
fn load_raw(db: &ZetoDb) -> Vec<Value> {
    db.get_kv(CREDS_KV)
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

fn save_raw(db: &ZetoDb, list: &[Value]) -> Result<(), String> {
    db.set_kv(CREDS_KV, &json!(list))
}

fn public_view(raw: &Value) -> Value {
    json!({
        "id": raw.get("id").cloned().unwrap_or(Value::Null),
        "name": raw.get("name").cloned().unwrap_or(Value::Null),
        "kind": raw.get("kind").cloned().unwrap_or(Value::Null),
        "maskedHint": raw.get("maskedHint").cloned().unwrap_or_else(|| json!("Encrypted")),
        "headerName": raw.get("headerName").cloned().unwrap_or(Value::Null),
        "createdAt": raw.get("createdAt").cloned().unwrap_or(Value::Null),
        "updatedAt": raw.get("updatedAt").cloned().unwrap_or(Value::Null),
        "encrypted": true,
    })
}

fn compute_masked_hint(kind: &str, data: &Value) -> String {
    match kind {
        "bearer_token" => data
            .get("token")
            .and_then(|v| v.as_str())
            .map(mask_secret)
            .unwrap_or_else(|| "Encrypted".into()),
        "api_key_header" => {
            let h = data.get("headerName").and_then(|v| v.as_str()).unwrap_or("X-API-Key");
            let k = data.get("apiKey").and_then(|v| v.as_str()).map(mask_secret).unwrap_or_default();
            format!("{h}: {k}")
        }
        "basic_auth" => {
            let u = data.get("username").and_then(|v| v.as_str()).unwrap_or("user");
            format!("{u}:••••••••")
        }
        "custom_headers" => {
            let count = data
                .get("headersJson")
                .and_then(|v| v.as_str())
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .and_then(|v| v.as_object().map(|m| m.len()))
                .unwrap_or(0);
            format!("{count} encrypted header(s)")
        }
        _ => data
            .get("value")
            .and_then(|v| v.as_str())
            .map(mask_secret)
            .unwrap_or_else(|| "Encrypted".into()),
    }
}

pub fn normalize_kind(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "bearer_token" | "bearer" => "bearer_token",
        "api_key_header" | "api_key" | "apikey" | "header" => "api_key_header",
        "basic_auth" | "basic" => "basic_auth",
        "custom_headers" | "headers" => "custom_headers",
        _ => "secret_text",
    }
}

pub fn list_credentials_public(db: &ZetoDb) -> Vec<Value> {
    load_raw(db).iter().map(public_view).collect()
}

pub fn upsert_credential(db: &ZetoDb, raw: &Value, existing_id: Option<&str>) -> Result<Value, String> {
    upsert_credential_with(db, raw, existing_id, |data| encrypt_json(db, data))
}

fn upsert_credential_with(
    db: &ZetoDb,
    raw: &Value,
    existing_id: Option<&str>,
    encrypt: impl FnOnce(&Value) -> Result<String, String>,
) -> Result<Value, String> {
    let name = raw
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Credential name is required.".to_string())?
        .chars()
        .take(80)
        .collect::<String>();
    let kind = normalize_kind(raw.get("kind").and_then(|v| v.as_str()).unwrap_or("bearer_token"));
    let data = raw
        .get("data")
        .filter(|v| v.is_object())
        .ok_or_else(|| "Credential secret data object is required.".to_string())?;
    let ciphertext = encrypt(data)?;
    let hint = compute_masked_hint(kind, data);
    let header_name = if kind == "api_key_header" {
        json!(data
            .get("headerName")
            .and_then(|v| v.as_str())
            .unwrap_or("X-API-Key"))
    } else {
        Value::Null
    };
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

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
        .unwrap_or_else(|| format!("cred-{}", uuid::Uuid::new_v4().simple()));

    let mut record = json!({
        "id": target_id,
        "name": name,
        "kind": kind,
        "maskedHint": hint,
        "headerName": header_name,
        "ciphertext": ciphertext,
        "createdAt": now,
        "updatedAt": now,
    });

    if let Some(pos) = all
        .iter()
        .position(|c| c.get("id").and_then(|v| v.as_str()) == Some(target_id.as_str()))
    {
        if let Some(created) = all[pos].get("createdAt").cloned() {
            if let Some(m) = record.as_object_mut() {
                m.insert("createdAt".into(), created);
            }
        }
        all[pos] = record.clone();
    } else {
        all.insert(0, record.clone());
    }
    save_raw(db, &all)?;
    Ok(public_view(&record))
}

pub fn delete_credential(db: &ZetoDb, id: &str) -> Result<bool, String> {
    let mut all = load_raw(db);
    let before = all.len();
    all.retain(|c| c.get("id").and_then(|v| v.as_str()) != Some(id));
    if all.len() == before {
        return Ok(false);
    }
    save_raw(db, &all)?;
    Ok(true)
}

/// Decrypt a credential by ID or exact name (case-insensitive) for runtime use ONLY.
pub fn resolve_decrypted_credential(db: &ZetoDb, id_or_name: &str) -> Result<(String, Value), String> {
    let needle = id_or_name.trim();
    if needle.is_empty() {
        return Err("Empty credential reference.".into());
    }
    let all = load_raw(db);
    let found = all
        .iter()
        .find(|c| c.get("id").and_then(|v| v.as_str()) == Some(needle))
        .or_else(|| {
            let nl = needle.to_ascii_lowercase();
            all.iter().find(|c| {
                c.get("name")
                    .and_then(|v| v.as_str())
                    .map(|n| n.to_ascii_lowercase() == nl)
                    .unwrap_or(false)
            })
        })
        .ok_or_else(|| format!("Credential '{needle}' not found."))?;
    let kind = found
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("secret_text")
        .to_string();
    let ct = found
        .get("ciphertext")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Credential is missing encrypted ciphertext.".to_string())?;
    let data = decrypt_json(ct)?;
    Ok((kind, data))
}

/// Build HTTP headers from a decrypted credential.
pub fn headers_for_credential(kind: &str, data: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    match kind {
        "bearer_token" => {
            if let Some(tok) = data.get("token").and_then(|v| v.as_str()).map(str::trim) {
                if !tok.is_empty() {
                    out.push(("Authorization".into(), format!("Bearer {tok}")));
                }
            }
        }
        "api_key_header" => {
            let name = data
                .get("headerName")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("X-API-Key");
            if let Some(key) = data.get("apiKey").and_then(|v| v.as_str()).map(str::trim) {
                if !key.is_empty() {
                    out.push((name.to_string(), key.to_string()));
                }
            }
        }
        "basic_auth" => {
            let u = data.get("username").and_then(|v| v.as_str()).unwrap_or("");
            let p = data.get("password").and_then(|v| v.as_str()).unwrap_or("");
            let enc = base64::engine::general_purpose::STANDARD.encode(format!("{u}:{p}"));
            out.push(("Authorization".into(), format!("Basic {enc}")));
        }
        "custom_headers" => {
            if let Some(raw) = data.get("headersJson").and_then(|v| v.as_str()) {
                if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw) {
                    for (k, v) in map {
                        if let Some(vs) = v.as_str() {
                            out.push((k, vs.to_string()));
                        }
                    }
                }
            }
        }
        _ => {}
    }
    out
}

/// Extract a primary secret value for `{{cred:<id_or_name>}}` interpolation.
pub fn secret_string_from_credential(kind: &str, data: &Value) -> String {
    match kind {
        "bearer_token" => data.get("token").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        "api_key_header" => data.get("apiKey").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        "basic_auth" => data.get("password").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        "custom_headers" => data.get("headersJson").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        _ => data.get("value").and_then(|v| v.as_str()).unwrap_or("").to_string(),
    }
}

/// Collect all non-trivial decrypted secret values so logs/outputs never leak them.
pub fn collect_secret_values(db: &ZetoDb) -> Vec<String> {
    let mut secrets = Vec::new();
    for c in load_raw(db) {
        let Some(ct) = c.get("ciphertext").and_then(|v| v.as_str()) else { continue };
        let Ok(data) = decrypt_json(ct) else { continue };
        if let Some(map) = data.as_object() {
            for (k, v) in map {
                if k == "headerName" || k == "username" {
                    continue;
                }
                if k == "headersJson" {
                    if let Some(raw) = v.as_str() {
                        if let Ok(Value::Object(hdrs)) = serde_json::from_str::<Value>(raw) {
                            for hv in hdrs.values() {
                                if let Some(hs) = hv.as_str() {
                                    let t = hs.trim();
                                    if t.len() >= 6 {
                                        secrets.push(t.to_string());
                                    }
                                }
                            }
                        } else {
                            let t = raw.trim();
                            if t.len() >= 6 {
                                secrets.push(t.to_string());
                            }
                        }
                    }
                    continue;
                }
                if let Some(s) = v.as_str() {
                    let t = s.trim();
                    if t.len() >= 6 {
                        secrets.push(t.to_string());
                    }
                }
            }
        }
    }
    secrets.sort_by_key(|s| std::cmp::Reverse(s.len()));
    secrets.dedup();
    secrets
}

pub fn redact_string(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_string();
    for s in secrets {
        if !s.is_empty() && out.contains(s.as_str()) {
            out = out.replace(s.as_str(), "[REDACTED]");
        }
    }
    out
}

pub fn redact_value(val: &Value, secrets: &[String]) -> Value {
    if secrets.is_empty() {
        return val.clone();
    }
    match val {
        Value::String(s) => Value::String(redact_string(s, secrets)),
        Value::Array(arr) => Value::Array(arr.iter().map(|x| redact_value(x, secrets)).collect()),
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                out.insert(k.clone(), redact_value(v, secrets));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn is_sensitive_key(k: &str) -> bool {
    let kl = k.to_ascii_lowercase();
    kl == "authorization"
        || kl == "proxy-authorization"
        || kl.contains("api-key")
        || kl.contains("apikey")
        || kl.contains("api_key")
        || kl.contains("token")
        || kl.contains("secret")
        || kl.contains("password")
        || kl.contains("passwd")
        || kl == "cookie"
        || kl == "set-cookie"
        || kl == "sig"
        || kl == "signature"
        || kl == "auth"
        || kl == "key"
}

pub(crate) fn redact_url_query_secrets(url: &str) -> String {
    let Some((base, q)) = url.split_once('?') else {
        return url.to_string();
    };
    let (query, frag) = match q.split_once('#') {
        Some((qq, ff)) => (qq, Some(ff)),
        None => (q, None),
    };
    let mut changed = false;
    let out_q: Vec<String> = query
        .split('&')
        .map(|pair| {
            if let Some((k, v)) = pair.split_once('=') {
                if !v.is_empty() && !v.starts_with("{{") && is_sensitive_key(k) {
                    changed = true;
                    return format!("{k}=[REDACTED]");
                }
            }
            pair.to_string()
        })
        .collect();
    if !changed {
        return url.to_string();
    }
    match frag {
        Some(f) => format!("{base}?{}#{f}", out_q.join("&")),
        None => format!("{base}?{}", out_q.join("&")),
    }
}

pub(crate) fn redact_inline_secret_patterns(text: &str) -> String {
    use std::sync::OnceLock;
    static BEARER_RE: OnceLock<regex::Regex> = OnceLock::new();
    static BASIC_RE: OnceLock<regex::Regex> = OnceLock::new();
    static TOK_RE: OnceLock<regex::Regex> = OnceLock::new();
    static KV_RE: OnceLock<regex::Regex> = OnceLock::new();

    let bearer_re = BEARER_RE.get_or_init(|| regex::Regex::new(r#"(?i)(Bearer\s+)([^\s"';,\)]+)"#).unwrap());
    let basic_re = BASIC_RE.get_or_init(|| regex::Regex::new(r"(?i)(Basic\s+)([A-Za-z0-9+/=]{8,})").unwrap());
    let tok_re = TOK_RE.get_or_init(|| {
        regex::Regex::new(
            r"\b(sk-[A-Za-z0-9_\-]{12,}|ghp_[A-Za-z0-9]{16,}|gho_[A-Za-z0-9]{16,}|xox[baprs]-[A-Za-z0-9\-]{10,}|AIza[0-9A-Za-z\-_]{20,})",
        )
        .unwrap()
    });
    let kv_re = KV_RE.get_or_init(|| {
        regex::Regex::new(
            r#"(?i)(["']?(?:api[_-]?key|token|secret|password|authorization)["']?\s*[:=]\s*["']?)([^\s"',;\}]{6,})"#,
        )
        .unwrap()
    });

    let out = bearer_re.replace_all(text, |caps: &regex::Captures| {
        let val = &caps[2];
        if val.starts_with("{{") || val == "[REDACTED]" {
            caps[0].to_string()
        } else {
            format!("{}[REDACTED]", &caps[1])
        }
    });
    let out = basic_re.replace_all(&out, |caps: &regex::Captures| {
        format!("{}[REDACTED]", &caps[1])
    });
    let out = tok_re.replace_all(&out, "[REDACTED]");
    let out = kv_re.replace_all(&out, |caps: &regex::Captures| {
        let val = &caps[2];
        if val.starts_with("{{") || val == "[REDACTED]" {
            caps[0].to_string()
        } else {
            format!("{}[REDACTED]", &caps[1])
        }
    });
    out.into_owned()
}

fn redact_json_sensitive_keys(v: &mut Value) -> bool {
    let mut changed = false;
    match v {
        Value::Object(map) => {
            for (k, val) in map.iter_mut() {
                if is_sensitive_key(k) {
                    if let Value::String(s) = val {
                        if !s.is_empty() && !s.starts_with("{{") && s != "[REDACTED]" {
                            *val = json!("[REDACTED]");
                            changed = true;
                        }
                    }
                } else if redact_json_sensitive_keys(val) {
                    changed = true;
                }
            }
        }
        Value::Array(arr) => {
            for item in arr.iter_mut() {
                if redact_json_sensitive_keys(item) {
                    changed = true;
                }
            }
        }
        _ => {}
    }
    changed
}

/// Redact sensitive HTTP header, URL, body, and command values from workflow JSON returned to LLMs (`get_workflow`).
pub fn redact_workflow_for_llm(wf: &Value) -> Value {
    let mut out = wf.clone();
    if let Some(nodes) = out.get_mut("nodes").and_then(|v| v.as_array_mut()) {
        for n in nodes {
            let ntype = n.get("type").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if let Some(cfg) = n.get_mut("config").and_then(|v| v.as_object_mut()) {
                if let Some(hdr_raw) = cfg.get("headersJson").and_then(|v| v.as_str()).map(ToString::to_string) {
                    if let Ok(Value::Object(mut hdrs)) = serde_json::from_str::<Value>(&hdr_raw) {
                        let mut changed = false;
                        for (k, v) in hdrs.iter_mut() {
                            let is_tmpl = v.as_str().map(|s| s.starts_with("{{")).unwrap_or(false);
                            if !is_tmpl && is_sensitive_key(k) {
                                *v = json!("[REDACTED]");
                                changed = true;
                            }
                        }
                        if changed {
                            cfg.insert(
                                "headersJson".into(),
                                json!(serde_json::to_string(&Value::Object(hdrs)).unwrap_or_default()),
                            );
                        }
                    }
                }
                if let Some(hdr_obj) = cfg.get_mut("headers") {
                    redact_json_sensitive_keys(hdr_obj);
                }
                if let Some(url) = cfg.get("url").and_then(|v| v.as_str()).map(ToString::to_string) {
                    let red = redact_url_query_secrets(&url);
                    if red != url {
                        cfg.insert("url".into(), json!(red));
                    }
                }
                if let Some(body) = cfg.get("body").cloned() {
                    match body {
                        Value::String(bs) => {
                            let new_body = if let Ok(mut parsed) = serde_json::from_str::<Value>(&bs) {
                                if redact_json_sensitive_keys(&mut parsed) {
                                    serde_json::to_string(&parsed).unwrap_or_else(|_| redact_inline_secret_patterns(&bs))
                                } else {
                                    redact_inline_secret_patterns(&bs)
                                }
                            } else {
                                redact_inline_secret_patterns(&bs)
                            };
                            if new_body != bs {
                                cfg.insert("body".into(), json!(new_body));
                            }
                        }
                        mut other => {
                            if redact_json_sensitive_keys(&mut other) {
                                cfg.insert("body".into(), other);
                            }
                        }
                    }
                }
                if ntype == "powershell" {
                    if let Some(cmd) = cfg.get("command").and_then(|v| v.as_str()).map(ToString::to_string) {
                        let red = redact_inline_secret_patterns(&cmd);
                        if red != cmd {
                            cfg.insert("command".into(), json!(red));
                        }
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn temp_db() -> (ZetoDb, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("zeto-cred-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");
        (db, dir)
    }

    /// Saves a credential through the vault path with a mocked keyring, never the real one.
    fn save_with_keyring(
        db: &ZetoDb,
        dir: &std::path::Path,
        lookup: aesgcm_vault::KeychainLookup,
        keys_created: &Cell<u32>,
    ) -> Result<Value, String> {
        let raw = json!({ "name": "API", "kind": "bearer_token", "data": { "token": "sk-new-token" } });
        upsert_credential_with(db, &raw, None, |data| {
            let bytes = serde_json::to_vec(data).map_err(|e| e.to_string())?;
            encrypt_with_vault_key(db, &bytes, |require_existing| {
                aesgcm_vault::resolve_master_key_with_backend(
                    &dir.join(".vault.key"),
                    require_existing,
                    || lookup,
                    |_| {
                        keys_created.set(keys_created.get() + 1);
                        true
                    },
                )
            })
        })
    }

    #[test]
    fn first_run_creates_a_key_and_saves_the_credential() {
        let (db, dir) = temp_db();
        let created = Cell::new(0);
        save_with_keyring(&db, &dir, aesgcm_vault::KeychainLookup::NotFound, &created)
            .expect("first save");
        assert_eq!(created.get(), 1);
        assert_eq!(list_credentials_public(&db).len(), 1);
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn saving_first_after_key_loss_fails_and_creates_no_replacement_key() {
        use aesgcm_vault::KeychainLookup;
        let (db, dir) = temp_db();
        let old = aesgcm_vault::encrypt_with_key(&[7u8; 32], br#"{"token":"sk-old"}"#).unwrap();
        let stored = vec![json!({ "id": "cred-old", "name": "Old", "ciphertext": old })];
        save_raw(&db, &stored).unwrap();
        let created = Cell::new(0);

        for (lookup, message) in [
            (KeychainLookup::NotFound, "missing while encrypted credentials exist"),
            (KeychainLookup::Unavailable("locked".into()), "locked or unavailable"),
        ] {
            let error = save_with_keyring(&db, &dir, lookup, &created).unwrap_err();
            assert!(error.contains(message), "{error}");
        }
        assert_eq!(created.get(), 0);
        assert!(!dir.join(".vault.key").exists());
        assert_eq!(load_raw(&db), stored);
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_roundtrip_encrypts_and_decrypts_json() {
        let (db, dir) = temp_db();
        let secret = json!({ "token": "sk-test-super-secret-value-987654" });
        let env = encrypt_json(&db, &secret).expect("encrypt failed");
        assert!(env.starts_with("dpapi:v1:"));
        assert!(!env.contains("super-secret"));
        let decoded = decrypt_json(&env).expect("decrypt failed");
        assert_eq!(decoded, secret);

        let wrapped = encrypt_secret_str(&db, "sk-live-secret-key-42").expect("str encrypt failed");
        assert!(is_encrypted_envelope(&wrapped));
        assert!(!wrapped.contains("sk-live-secret-key-42"));
        assert_eq!(encrypt_secret_str(&db, &wrapped).unwrap(), wrapped);
        assert_eq!(decrypt_secret_str(&wrapped).unwrap(), "sk-live-secret-key-42");
        assert_eq!(decrypt_secret_str("legacy-plain-key").unwrap(), "legacy-plain-key");
        assert_eq!(encrypt_secret_str(&db, "").unwrap(), "");
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn aesgcm_roundtrip_encrypts_and_decrypts_cross_platform() {
        let key = [0x42u8; 32];
        let payload = br#"{"token":"sk-cross-platform-secret-777"}"#;
        let env = aesgcm_vault::encrypt_with_key(&key, payload).expect("aesgcm encrypt");
        assert!(is_encrypted_envelope(&env));
        assert!(env.starts_with("aesgcm:v1:"));
        assert!(!env.contains("cross-platform-secret"));
        let dec = aesgcm_vault::decrypt_with_key(&key, &env).expect("aesgcm decrypt");
        assert_eq!(dec, payload);

        let wrong_key = [0x99u8; 32];
        assert!(aesgcm_vault::decrypt_with_key(&wrong_key, &env).is_err());
    }

    #[test]
    fn redaction_strips_secrets_and_auth_headers() {
        let secrets = vec!["my-secret-token-123".to_string()];
        let val = json!({ "msg": "Bearer my-secret-token-123", "ok": true });
        let red = redact_value(&val, &secrets);
        assert_eq!(red["msg"], "Bearer [REDACTED]");
        assert_eq!(red["ok"], true);

        let wf = json!({
            "nodes": [{
                "type": "http_request",
                "config": { "headersJson": "{\"Authorization\":\"Bearer abc\",\"Accept\":\"application/json\"}" }
            }]
        });
        let safe = redact_workflow_for_llm(&wf);
        let hdr = safe.pointer("/nodes/0/config/headersJson").and_then(|v| v.as_str()).unwrap();
        assert!(hdr.contains("[REDACTED]"));
        assert!(hdr.contains("application/json"));
        assert!(!hdr.contains("Bearer abc"));
    }
}
