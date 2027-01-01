use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_ELICITATION_PROPERTIES: usize = 64;
const MAX_PENDING_OAUTH_ENTRIES: usize = 256;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PkcePair {
    pub code_verifier: String,
    pub code_challenge: String,
    pub code_challenge_method: String,
}

impl fmt::Debug for PkcePair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PkcePair")
            .field("code_verifier", &"[REDACTED]")
            .field("code_challenge", &self.code_challenge)
            .field("code_challenge_method", &self.code_challenge_method)
            .finish()
    }
}

fn has_control_chars(s: &str) -> bool {
    s.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn is_valid_pkce_verifier(verifier: &str) -> bool {
    let len = verifier.len();
    (43..=128).contains(&len)
        && verifier
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}

/// Compute an RFC 7636 S256 challenge for an already-validated code verifier.
pub fn compute_s256_challenge(code_verifier: &str) -> Result<String, String> {
    if !is_valid_pkce_verifier(code_verifier) {
        return Err(
            "PKCE code_verifier must be 43-128 RFC 3986 unreserved characters.".to_string(),
        );
    }
    let digest = Sha256::digest(code_verifier.as_bytes());
    Ok(URL_SAFE_NO_PAD.encode(digest))
}

/// Generate a fresh cryptographically random OAuth 2.1 PKCE S256 pair.
pub fn generate_pkce_s256() -> PkcePair {
    let mut raw = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut raw);
    let code_verifier = URL_SAFE_NO_PAD.encode(raw);
    let digest = Sha256::digest(code_verifier.as_bytes());
    let code_challenge = URL_SAFE_NO_PAD.encode(digest);
    PkcePair {
        code_verifier,
        code_challenge,
        code_challenge_method: "S256".to_string(),
    }
}

fn is_loopback_with_scheme(url: &str, allow_https: bool) -> bool {
    let lower = url.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("http://") {
        r
    } else if allow_https {
        let Some(r) = lower.strip_prefix("https://") else {
            return false;
        };
        r
    } else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.starts_with("[::1]") {
        let after = &authority[5..];
        if after.is_empty() {
            return true;
        }
        return after
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .filter(|p| *p > 0)
            .is_some();
    }
    let (host, port_opt) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if let Some(p) = port_opt {
        if !p.parse::<u16>().map(|n| n > 0).unwrap_or(false) {
            return false;
        }
    }
    host == "localhost" || host == "127.0.0.1"
}

fn is_loopback_http(url: &str) -> bool {
    is_loopback_with_scheme(url, false)
}

fn validate_oauth_endpoint(endpoint: &str) -> Result<String, String> {
    let clean = endpoint.trim();
    if clean.is_empty() || has_control_chars(clean) || clean.chars().any(char::is_whitespace) {
        return Err("OAuth authorization endpoint is invalid.".to_string());
    }
    if clean.contains('#') {
        return Err("OAuth authorization endpoint must not contain a fragment.".to_string());
    }
    let lower = clean.to_ascii_lowercase();
    let allow_loopback = is_loopback_with_scheme(clean, true);
    if !(lower.starts_with("https://") || allow_loopback) {
        return Err(
            "OAuth authorization endpoint must use https:// (or loopback http://).".to_string(),
        );
    }
    let policy = crate::url_safety::UrlPolicy {
        allow_loopback,
        allow_private_ips: false,
        allowed_domains: Vec::new(),
        blocked_domains: Vec::new(),
    };
    crate::url_safety::validate_outbound_url(clean, &policy)
        .map_err(|e| format!("OAuth authorization endpoint blocked: {e}"))
}

fn validate_redirect_uri(raw: &str) -> Result<String, String> {
    let clean = raw.trim();
    if clean.is_empty() || has_control_chars(clean) || clean.chars().any(char::is_whitespace) {
        return Err("OAuth redirect_uri is invalid.".to_string());
    }
    if clean.contains('#') {
        return Err("OAuth redirect_uri must not contain a fragment.".to_string());
    }
    let Some((scheme, rest)) = clean.split_once(':') else {
        return Err("OAuth redirect_uri must include a scheme.".to_string());
    };
    let lower = scheme.to_ascii_lowercase();
    if lower.is_empty()
        || !lower.as_bytes()[0].is_ascii_alphabetic()
        || !lower
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        return Err("OAuth redirect_uri scheme is invalid.".to_string());
    }
    if matches!(
        lower.as_str(),
        "javascript" | "data" | "vbscript" | "file" | "ftp" | "about" | "blob"
    ) {
        return Err(format!("OAuth redirect_uri scheme '{lower}:' is not allowed."));
    }
    if lower == "http" {
        let normalized = format!("http:{rest}");
        if !is_loopback_http(&normalized) {
            return Err(
                "Plain http:// OAuth redirect_uri is only permitted for loopback hosts.".to_string(),
            );
        }
        let authority = rest
            .strip_prefix("//")
            .unwrap_or("")
            .split(['/', '?'])
            .next()
            .unwrap_or("");
        if authority.is_empty() || authority.contains('@') {
            return Err("OAuth redirect_uri has an invalid authority.".to_string());
        }
        return Ok(clean.to_string());
    }
    if lower == "https" {
        let after = rest
            .strip_prefix("//")
            .ok_or_else(|| "OAuth https redirect_uri must start with https://.".to_string())?;
        let authority = after.split(['/', '?']).next().unwrap_or("");
        if authority.is_empty() || authority.contains('@') {
            return Err("OAuth redirect_uri has an invalid authority.".to_string());
        }
        return Ok(clean.to_string());
    }
    // Custom native app URI scheme (e.g. `zeto://oauth/callback`).
    let after = rest
        .strip_prefix("//")
        .ok_or_else(|| "Custom OAuth redirect_uri must use 'scheme://...'.".to_string())?;
    let authority = after.split(['/', '?']).next().unwrap_or("");
    if authority.contains('@') {
        return Err("OAuth redirect_uri must not contain embedded credentials.".to_string());
    }
    Ok(clean.to_string())
}

/// Build an OAuth 2.1 Authorization Code + PKCE URL with properly encoded query parameters.
pub fn build_authorization_url(
    authorization_endpoint: &str,
    client_id: &str,
    redirect_uri: &str,
    scope: &str,
    state: &str,
    pkce: &PkcePair,
    resource: Option<&str>,
) -> Result<String, String> {
    let base = validate_oauth_endpoint(authorization_endpoint)?;
    if pkce.code_challenge_method != "S256" {
        return Err("Only PKCE code_challenge_method 'S256' is permitted.".to_string());
    }
    if client_id.trim().is_empty() || has_control_chars(client_id) {
        return Err("OAuth client_id is required.".to_string());
    }
    let clean_redirect = validate_redirect_uri(redirect_uri)?;
    if state.trim().len() < 8 || has_control_chars(state) {
        return Err("OAuth state must be at least 8 characters.".to_string());
    }
    if pkce.code_challenge.trim().is_empty() || has_control_chars(&pkce.code_challenge) {
        return Err("PKCE code_challenge is required.".to_string());
    }

    let mut params: Vec<(&str, &str)> = vec![
        ("response_type", "code"),
        ("client_id", client_id.trim()),
        ("redirect_uri", clean_redirect.as_str()),
        ("state", state.trim()),
        ("code_challenge", pkce.code_challenge.trim()),
        ("code_challenge_method", "S256"),
    ];
    let scope_trim = scope.trim();
    if !scope_trim.is_empty() {
        if has_control_chars(scope_trim) {
            return Err("OAuth scope contains invalid characters.".to_string());
        }
        params.push(("scope", scope_trim));
    }
    let res_trim = resource.map(str::trim).filter(|s| !s.is_empty());
    if let Some(res) = res_trim {
        if has_control_chars(res) {
            return Err("OAuth resource parameter contains invalid characters.".to_string());
        }
        params.push(("resource", res));
    }

    let query = params
        .into_iter()
        .map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let sep = if base.contains('?') { '&' } else { '?' };
    Ok(format!("{base}{sep}{query}"))
}

/// Build `application/x-www-form-urlencoded` fields for an OAuth 2.1 PKCE token exchange.
pub fn build_token_exchange_form(
    code: &str,
    redirect_uri: &str,
    client_id: &str,
    code_verifier: &str,
    resource: Option<&str>,
) -> Result<Vec<(String, String)>, String> {
    if code.trim().is_empty() || has_control_chars(code) {
        return Err("OAuth authorization code is required.".to_string());
    }
    if redirect_uri.trim().is_empty() || has_control_chars(redirect_uri) {
        return Err("OAuth redirect_uri is required.".to_string());
    }
    if client_id.trim().is_empty() || has_control_chars(client_id) {
        return Err("OAuth client_id is required.".to_string());
    }
    if !is_valid_pkce_verifier(code_verifier) {
        return Err(
            "PKCE code_verifier must be 43-128 RFC 3986 unreserved characters.".to_string(),
        );
    }
    let mut form = vec![
        ("grant_type".to_string(), "authorization_code".to_string()),
        ("code".to_string(), code.trim().to_string()),
        ("redirect_uri".to_string(), redirect_uri.trim().to_string()),
        ("client_id".to_string(), client_id.trim().to_string()),
        ("code_verifier".to_string(), code_verifier.to_string()),
    ];
    if let Some(res) = resource.map(str::trim).filter(|s| !s.is_empty()) {
        if has_control_chars(res) {
            return Err("OAuth resource parameter contains invalid characters.".to_string());
        }
        form.push(("resource".to_string(), res.to_string()));
    }
    Ok(form)
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PendingOAuthEntry {
    pub state: String,
    pub server_id: String,
    pub client_id: String,
    pub redirect_uri: String,
    pub code_verifier: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    pub created_at_epoch_secs: u64,
    pub expires_at_epoch_secs: u64,
}

impl fmt::Debug for PendingOAuthEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PendingOAuthEntry")
            .field("state", &"[REDACTED]")
            .field("server_id", &self.server_id)
            .field("client_id", &self.client_id)
            .field("redirect_uri", &self.redirect_uri)
            .field("code_verifier", &"[REDACTED]")
            .field("resource", &self.resource)
            .field("created_at_epoch_secs", &self.created_at_epoch_secs)
            .field("expires_at_epoch_secs", &self.expires_at_epoch_secs)
            .finish()
    }
}

/// Thread-safe, one-time-use state store for in-flight MCP OAuth 2.1 PKCE flows with TTL expiry.
#[derive(Default)]
pub struct PendingMcpOAuth {
    entries: Mutex<HashMap<String, PendingOAuthEntry>>,
}

impl PendingMcpOAuth {
    pub fn new() -> Self {
        Self::default()
    }

    /// Store a pending PKCE flow and return its freshly generated opaque `state` token.
    pub fn insert(
        &self,
        server_id: &str,
        client_id: &str,
        redirect_uri: &str,
        code_verifier: &str,
        resource: Option<String>,
        ttl_secs: u64,
    ) -> Result<String, String> {
        self.insert_at(
            server_id,
            client_id,
            redirect_uri,
            code_verifier,
            resource,
            now_secs(),
            ttl_secs,
        )
    }

    pub fn insert_at(
        &self,
        server_id: &str,
        client_id: &str,
        redirect_uri: &str,
        code_verifier: &str,
        resource: Option<String>,
        created_at_epoch_secs: u64,
        ttl_secs: u64,
    ) -> Result<String, String> {
        if server_id.trim().is_empty() {
            return Err("MCP server_id is required.".to_string());
        }
        if client_id.trim().is_empty() || redirect_uri.trim().is_empty() {
            return Err("OAuth client_id and redirect_uri are required.".to_string());
        }
        if !is_valid_pkce_verifier(code_verifier) {
            return Err("PKCE code_verifier is invalid.".to_string());
        }
        if ttl_secs == 0 {
            return Err("OAuth pending state TTL must be > 0 seconds.".to_string());
        }

        let mut raw = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut raw);
        let state = URL_SAFE_NO_PAD.encode(raw);
        let entry = PendingOAuthEntry {
            state: state.clone(),
            server_id: server_id.trim().to_string(),
            client_id: client_id.trim().to_string(),
            redirect_uri: redirect_uri.trim().to_string(),
            code_verifier: code_verifier.to_string(),
            resource: resource.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            created_at_epoch_secs,
            expires_at_epoch_secs: created_at_epoch_secs.saturating_add(ttl_secs),
        };
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, e| e.expires_at_epoch_secs > created_at_epoch_secs);
        if guard.len() >= MAX_PENDING_OAUTH_ENTRIES {
            return Err("Too many pending OAuth flows; try again shortly.".to_string());
        }
        guard.insert(state.clone(), entry);
        Ok(state)
    }

    /// Consume a pending flow exactly once using constant-time state comparison.
    pub fn consume(
        &self,
        state: &str,
        now_epoch_secs: Option<u64>,
    ) -> Result<PendingOAuthEntry, String> {
        let now = now_epoch_secs.unwrap_or_else(now_secs);
        let clean = state.trim();
        if clean.is_empty() {
            return Err("OAuth state is missing.".to_string());
        }
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, e| e.expires_at_epoch_secs > now);
        let matched_key = guard
            .keys()
            .find(|k| constant_time_eq(k.as_bytes(), clean.as_bytes()))
            .cloned();
        match matched_key {
            Some(k) => guard
                .remove(&k)
                .ok_or_else(|| "OAuth state already consumed.".to_string()),
            None => Err("Unknown or expired OAuth state.".to_string()),
        }
    }

    pub fn purge_expired(&self, now_epoch_secs: Option<u64>) -> usize {
        let now = now_epoch_secs.unwrap_or_else(now_secs);
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let before = guard.len();
        guard.retain(|_, e| e.expires_at_epoch_secs > now);
        before.saturating_sub(guard.len())
    }

    pub fn len(&self) -> usize {
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Validate a flat primitive MCP Elicitation JSON Schema.
pub fn validate_elicitation_schema(schema: &Value) -> Result<(), String> {
    let obj = schema
        .as_object()
        .ok_or_else(|| "Elicitation schema must be a JSON object.".to_string())?;
    if obj.get("type").and_then(|v| v.as_str()) != Some("object") {
        return Err("Elicitation schema must have type \"object\".".to_string());
    }
    let props = obj
        .get("properties")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "Elicitation schema must include a \"properties\" object.".to_string())?;
    if props.len() > MAX_ELICITATION_PROPERTIES {
        return Err(format!(
            "Elicitation schema exceeds maximum of {MAX_ELICITATION_PROPERTIES} properties."
        ));
    }

    for (name, prop_val) in props {
        if name.trim().is_empty() {
            return Err("Elicitation schema property name must not be empty.".to_string());
        }
        let prop = prop_val
            .as_object()
            .ok_or_else(|| format!("Property '{name}' must be a JSON object."))?;
        let ptype = prop
            .get("type")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("Property '{name}' missing string 'type'."))?;
        match ptype {
            "string" => {
                if let Some(fmt_val) = prop.get("format") {
                    let f = fmt_val
                        .as_str()
                        .ok_or_else(|| format!("Property '{name}' format must be a string."))?;
                    if !matches!(f, "email" | "uri" | "date" | "date-time") {
                        return Err(format!(
                            "Property '{name}' uses unsupported string format '{f}'."
                        ));
                    }
                }
                if let Some(enum_val) = prop.get("enum") {
                    let arr = enum_val
                        .as_array()
                        .ok_or_else(|| format!("Property '{name}' enum must be an array."))?;
                    if arr.is_empty() || !arr.iter().all(Value::is_string) {
                        return Err(format!(
                            "Property '{name}' enum must be a non-empty array of strings."
                        ));
                    }
                    if let Some(names_val) = prop.get("enumNames") {
                        let names = names_val.as_array().ok_or_else(|| {
                            format!("Property '{name}' enumNames must be an array.")
                        })?;
                        if names.len() != arr.len() || !names.iter().all(Value::is_string) {
                            return Err(format!(
                                "Property '{name}' enumNames must match enum length with strings."
                            ));
                        }
                    }
                }
                if let (Some(min), Some(max)) = (
                    prop.get("minLength").and_then(Value::as_u64),
                    prop.get("maxLength").and_then(Value::as_u64),
                ) {
                    if min > max {
                        return Err(format!("Property '{name}' minLength exceeds maxLength."));
                    }
                }
            }
            "number" | "integer" => {
                if let (Some(min), Some(max)) = (
                    prop.get("minimum").and_then(Value::as_f64),
                    prop.get("maximum").and_then(Value::as_f64),
                ) {
                    if !min.is_finite() || !max.is_finite() || min > max {
                        return Err(format!(
                            "Property '{name}' has invalid minimum/maximum bounds."
                        ));
                    }
                }
            }
            "boolean" => {}
            other => {
                return Err(format!(
                    "Property '{name}' uses unsupported type '{other}'; elicitation only allows flat string/number/integer/boolean fields."
                ));
            }
        }
    }

    if let Some(req_val) = obj.get("required") {
        let req_arr = req_val
            .as_array()
            .ok_or_else(|| "Elicitation schema 'required' must be an array.".to_string())?;
        let mut seen = HashSet::new();
        for item in req_arr {
            let key = item
                .as_str()
                .ok_or_else(|| "Elicitation schema 'required' entries must be strings.".to_string())?;
            if !props.contains_key(key) {
                return Err(format!(
                    "Elicitation schema requires unknown property '{key}'."
                ));
            }
            if !seen.insert(key) {
                return Err(format!(
                    "Elicitation schema 'required' contains duplicate property '{key}'."
                ));
            }
        }
    }
    Ok(())
}

fn check_string_format(name: &str, value: &str, format_kind: &str) -> Result<(), String> {
    match format_kind {
        "email" => {
            let mut parts = value.split('@');
            let local = parts.next().unwrap_or("");
            let domain = parts.next().unwrap_or("");
            if parts.next().is_some()
                || local.is_empty()
                || !domain.contains('.')
                || value.chars().any(char::is_whitespace)
            {
                return Err(format!("Property '{name}' must be a valid email address."));
            }
        }
        "uri" => {
            if !(value.starts_with("https://") || value.starts_with("http://"))
                || value.chars().any(char::is_whitespace)
            {
                return Err(format!("Property '{name}' must be a valid http(s) URI."));
            }
        }
        "date" => {
            let b = value.as_bytes();
            let ok = b.len() == 10
                && b[4] == b'-'
                && b[7] == b'-'
                && b.iter()
                    .enumerate()
                    .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
            if !ok {
                return Err(format!("Property '{name}' must use YYYY-MM-DD date format."));
            }
        }
        "date-time" => {
            if value.len() < 19 || !(value.contains('T') || value.contains(' ')) {
                return Err(format!(
                    "Property '{name}' must be a valid ISO date-time string."
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

/// Validate a user's MCP Elicitation response object against its flat schema.
pub fn validate_elicitation_response(schema: &Value, response: &Value) -> Result<Value, String> {
    validate_elicitation_schema(schema)?;
    let props = schema["properties"]
        .as_object()
        .ok_or_else(|| "Elicitation schema missing properties.".to_string())?;
    let resp_obj = response
        .as_object()
        .ok_or_else(|| "Elicitation response must be a JSON object.".to_string())?;

    for key in resp_obj.keys() {
        if !props.contains_key(key) {
            return Err(format!("Unexpected elicitation response field '{key}'."));
        }
    }

    if let Some(req_arr) = schema.get("required").and_then(Value::as_array) {
        for item in req_arr {
            if let Some(key) = item.as_str() {
                match resp_obj.get(key) {
                    None | Some(Value::Null) => {
                        return Err(format!("Missing required elicitation field '{key}'."));
                    }
                    Some(_) => {}
                }
            }
        }
    }

    let mut sanitized = Map::new();
    for (key, val) in resp_obj {
        if val.is_null() {
            continue;
        }
        let prop = props[key].as_object().unwrap();
        let ptype = prop["type"].as_str().unwrap();
        match ptype {
            "string" => {
                let s = val
                    .as_str()
                    .ok_or_else(|| format!("Field '{key}' must be a string."))?;
                let char_len = s.chars().count() as u64;
                if let Some(min) = prop.get("minLength").and_then(Value::as_u64) {
                    if char_len < min {
                        return Err(format!("Field '{key}' must be at least {min} characters."));
                    }
                }
                if let Some(max) = prop.get("maxLength").and_then(Value::as_u64) {
                    if char_len > max {
                        return Err(format!("Field '{key}' must be at most {max} characters."));
                    }
                }
                if let Some(enum_arr) = prop.get("enum").and_then(Value::as_array) {
                    if !enum_arr.iter().any(|e| e.as_str() == Some(s)) {
                        return Err(format!("Field '{key}' must match one of the allowed options."));
                    }
                }
                if let Some(fmt_str) = prop.get("format").and_then(Value::as_str) {
                    check_string_format(key, s, fmt_str)?;
                }
                sanitized.insert(key.clone(), Value::String(s.to_string()));
            }
            "integer" => {
                if !(val.is_i64() || val.is_u64()) {
                    return Err(format!("Field '{key}' must be an integer."));
                }
                let n = val.as_f64().unwrap();
                if let Some(min) = prop.get("minimum").and_then(Value::as_f64) {
                    if n < min {
                        return Err(format!("Field '{key}' must be >= {min}."));
                    }
                }
                if let Some(max) = prop.get("maximum").and_then(Value::as_f64) {
                    if n > max {
                        return Err(format!("Field '{key}' must be <= {max}."));
                    }
                }
                sanitized.insert(key.clone(), val.clone());
            }
            "number" => {
                let n = val
                    .as_f64()
                    .filter(|x| x.is_finite())
                    .ok_or_else(|| format!("Field '{key}' must be a finite number."))?;
                if let Some(min) = prop.get("minimum").and_then(Value::as_f64) {
                    if n < min {
                        return Err(format!("Field '{key}' must be >= {min}."));
                    }
                }
                if let Some(max) = prop.get("maximum").and_then(Value::as_f64) {
                    if n > max {
                        return Err(format!("Field '{key}' must be <= {max}."));
                    }
                }
                sanitized.insert(key.clone(), val.clone());
            }
            "boolean" => {
                if !val.is_boolean() {
                    return Err(format!("Field '{key}' must be a boolean."));
                }
                sanitized.insert(key.clone(), val.clone());
            }
            _ => return Err(format!("Field '{key}' has unsupported type.")),
        }
    }
    Ok(Value::Object(sanitized))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pkce_pair_matches_rfc7636_s256() {
        let pair = generate_pkce_s256();
        assert_eq!(pair.code_challenge_method, "S256");
        assert_eq!(pair.code_verifier.len(), 43);
        assert_eq!(
            compute_s256_challenge(&pair.code_verifier).unwrap(),
            pair.code_challenge
        );
        let pair_dbg = format!("{pair:?}");
        assert!(!pair_dbg.contains(&pair.code_verifier));
        assert!(pair_dbg.contains("[REDACTED]"));
        // Official RFC 7636 Appendix B test vector.
        assert_eq!(
            compute_s256_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap(),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert!(compute_s256_challenge("too-short").is_err());
    }

    #[test]
    fn build_auth_url_and_token_form_enforce_security_rules() {
        let pair = generate_pkce_s256();
        let url = build_authorization_url(
            "https://auth.example.org/authorize",
            "client-123",
            "http://127.0.0.1:41999/callback",
            "read write",
            "state-token-012345",
            &pair,
            Some("https://mcp.example.org"),
        )
        .unwrap();
        assert!(url.starts_with("https://auth.example.org/authorize?"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("resource=https%3A%2F%2Fmcp.example.org"));
        assert!(url.contains("scope=read%20write"));

        assert!(build_authorization_url(
            "http://insecure.example.org/authorize",
            "c",
            "http://127.0.0.1/cb",
            "",
            "state-token-012345",
            &pair,
            None,
        )
        .is_err());
        assert!(build_authorization_url(
            "http://127.0.0.1:8080/authorize",
            "c",
            "http://127.0.0.1/cb",
            "",
            "state-token-012345",
            &pair,
            None,
        )
        .is_ok());
        assert!(build_authorization_url(
            "https://auth.example.org/authorize",
            "c",
            "javascript:alert(1)",
            "",
            "state-token-012345",
            &pair,
            None,
        )
        .is_err());
        assert!(build_authorization_url(
            "https://auth.example.org/authorize",
            "c",
            "http://remote.example.org/cb",
            "",
            "state-token-012345",
            &pair,
            None,
        )
        .is_err());
        assert!(build_authorization_url(
            "https://auth.example.org/authorize",
            "c",
            "zeto://oauth/callback",
            "",
            "state-token-012345",
            &pair,
            None,
        )
        .is_ok());

        let form = build_token_exchange_form(
            "auth-code-xyz",
            "http://127.0.0.1:41999/callback",
            "client-123",
            &pair.code_verifier,
            Some("https://mcp.example.org"),
        )
        .unwrap();
        assert!(form.iter().any(|(k, v)| k == "grant_type" && v == "authorization_code"));
        assert!(form.iter().any(|(k, v)| k == "code_verifier" && v == &pair.code_verifier));
        assert!(form.iter().any(|(k, v)| k == "resource" && v == "https://mcp.example.org"));
    }

    #[test]
    fn pending_oauth_store_enforces_one_time_use_and_expiry() {
        let store = PendingMcpOAuth::new();
        let pair = generate_pkce_s256();
        let state = store
            .insert_at(
                "srv-1",
                "cid",
                "http://127.0.0.1/cb",
                &pair.code_verifier,
                None,
                1000,
                300,
            )
            .unwrap();
        assert_eq!(store.len(), 1);
        assert!(store.consume(&state, Some(1300)).is_err());
        assert!(store.is_empty());

        let state2 = store
            .insert_at(
                "srv-2",
                "cid",
                "http://127.0.0.1/cb",
                &pair.code_verifier,
                Some("https://mcp.example.org".into()),
                2000,
                300,
            )
            .unwrap();
        let entry = store.consume(&state2, Some(2100)).unwrap();
        assert_eq!(entry.server_id, "srv-2");
        let dbg = format!("{entry:?}");
        assert!(!dbg.contains(&pair.code_verifier));
        assert!(dbg.contains("[REDACTED]"));
        assert!(store.consume(&state2, Some(2101)).is_err());

        for i in 0..MAX_PENDING_OAUTH_ENTRIES {
            store
                .insert_at(
                    &format!("srv-{i}"),
                    "cid",
                    "http://127.0.0.1/cb",
                    &pair.code_verifier,
                    None,
                    3000,
                    300,
                )
                .unwrap();
        }
        assert!(store
            .insert_at(
                "srv-overflow",
                "cid",
                "http://127.0.0.1/cb",
                &pair.code_verifier,
                None,
                3000,
                300,
            )
            .is_err());
    }

    #[test]
    fn elicitation_schema_and_response_validation() {
        let schema = json!({
            "type": "object",
            "properties": {
                "email": { "type": "string", "format": "email" },
                "env": { "type": "string", "enum": ["dev", "prod"], "enumNames": ["Dev", "Prod"] },
                "retries": { "type": "integer", "minimum": 1, "maximum": 5 },
                "confirm": { "type": "boolean" }
            },
            "required": ["email", "confirm"]
        });
        assert!(validate_elicitation_schema(&schema).is_ok());

        let ok = validate_elicitation_response(
            &schema,
            &json!({ "email": "alice@example.org", "env": "dev", "retries": 3, "confirm": true }),
        )
        .unwrap();
        assert_eq!(ok["retries"], 3);

        assert!(validate_elicitation_response(
            &schema,
            &json!({ "email": "bad-email", "confirm": true })
        )
        .is_err());
        assert!(validate_elicitation_response(
            &schema,
            &json!({ "email": "alice@example.org" })
        )
        .is_err());
        assert!(validate_elicitation_response(
            &schema,
            &json!({ "email": "alice@example.org", "confirm": true, "extra": 1 })
        )
        .is_err());
        assert!(validate_elicitation_response(
            &schema,
            &json!({ "email": "alice@example.org", "confirm": true, "retries": 1.5 })
        )
        .is_err());

        let nested = json!({
            "type": "object",
            "properties": {
                "bad": { "type": "object" }
            }
        });
        assert!(validate_elicitation_schema(&nested).is_err());
    }
}
