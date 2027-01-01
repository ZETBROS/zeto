use super::{err_json, ok_json, AppState};
use crate::db::{now_time_label, ZetoDb};
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{extract::State, Router};
use base64::Engine;
use rand::RngCore;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::{broadcast, oneshot};

pub(crate) use super::desktop_auth_cred::{
    delete_token_named, load_token_named, store_token_named, DESKTOP_CRED_TARGET,
};

pub const ZETBROS_CONNECT_URL: &str = "https://zeto.zetbros.com/connect";
pub const ZETBROS_API_BASE: &str = "https://zetbros.com";
pub const ZETBROS_BUY_CREDITS_URL: &str = "https://zeto.zetbros.com/dashboard?tab=credits";
pub const DESKTOP_AUTH_META_KV: &str = "desktop_auth_meta_v1";
const FLOW_TIMEOUT_SECS: u64 = 120;

#[derive(Clone, Debug)]
struct LoginFlowStatus {
    state: String, // idle | waiting | exchanging | connected | expired | error
    connect_url: String,
    port: u16,
    device_name: String,
    error: String,
}

impl Default for LoginFlowStatus {
    fn default() -> Self {
        Self {
            state: "idle".to_string(),
            connect_url: String::new(),
            port: 0,
            device_name: String::new(),
            error: String::new(),
        }
    }
}

struct ActiveFlowHandle {
    cancel_tx: Option<oneshot::Sender<()>>,
    status: LoginFlowStatus,
}

static FLOW_STATE: OnceLock<Mutex<ActiveFlowHandle>> = OnceLock::new();

fn flow_mutex() -> &'static Mutex<ActiveFlowHandle> {
    FLOW_STATE.get_or_init(|| {
        Mutex::new(ActiveFlowHandle {
            cancel_tx: None,
            status: LoginFlowStatus::default(),
        })
    })
}

fn update_flow_phase(phase: &str, err: &str) {
    if let Ok(mut g) = flow_mutex().lock() {
        g.status.state = phase.to_string();
        g.status.error = err.to_string();
        if matches!(phase, "connected" | "expired" | "error" | "idle") {
            g.cancel_tx = None;
        }
    }
}

fn cancel_active_flow() {
    if let Ok(mut g) = flow_mutex().lock() {
        if let Some(tx) = g.cancel_tx.take() {
            let _ = tx.send(());
        }
        g.status = LoginFlowStatus::default();
    }
}

// ── PKCE & State Helpers (RFC 7636 / RFC 8252) ───────────────────────────────
pub(crate) fn generate_code_verifier() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub(crate) fn compute_code_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

pub(crate) fn generate_state() -> String {
    let mut bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub(crate) fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub(crate) fn detect_device_name() -> String {
    let raw = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default();
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    if clean.is_empty() {
        "Zeto Desktop".to_string()
    } else {
        clean
    }
}

pub(crate) fn build_connect_url(
    connect_base: &str,
    challenge: &str,
    state: &str,
    port: u16,
    device_name: &str,
) -> String {
    let sep = if connect_base.contains('?') { '&' } else { '?' };
    format!(
        "{connect_base}{sep}challenge={}&state={}&port={port}&device={}",
        urlencoding::encode(challenge),
        urlencoding::encode(state),
        urlencoding::encode(device_name),
    )
}

async fn bind_loopback_listener() -> Result<(tokio::net::TcpListener, u16), String> {
    for _ in 0..10 {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|_| "Could not start local sign-in callback listener.".to_string())?;
        let port = listener
            .local_addr()
            .map_err(|_| "Could not read local callback port.".to_string())?
            .port();
        if port >= 1024 {
            return Ok((listener, port));
        }
    }
    Err("Could not allocate an unprivileged local callback port.".to_string())
}

// ── Metadata & Billing Snapshot Helpers ──────────────────────────────────────
pub(crate) fn clear_desktop_session_with_target(db: &ZetoDb, cred_target: &str) {
    delete_token_named(cred_target);
    let _ = db.set_kv(DESKTOP_AUTH_META_KV, &json!({}));
    super::account_billing::clear_remote_billing_cache(db);
    if let Ok(mut acc) = db.get_account() {
        if let Some(m) = acc.as_object_mut() {
            m.insert("signedIn".into(), json!(false));
            m.insert("email".into(), json!(""));
        }
        let _ = db.set_kv("account_profile", &acc);
    }
    if let Ok(Some(mut cur)) = db.get_oauth("oauth-zetbros", true) {
        if let Some(m) = cur.as_object_mut() {
            m.insert("connected".into(), json!(false));
            m.insert("handle".into(), json!(""));
            m.insert("accessToken".into(), json!(""));
            m.insert("refreshToken".into(), json!(""));
            m.insert("lastSync".into(), json!("Never"));
            m.remove("usage");
        }
        let _ = db.upsert_oauth(&cur);
    }
}

fn emit_auth_event(events_tx: &broadcast::Sender<Value>, db: &ZetoDb, flow_state: &str, err: &str) {
    let acc = db.get_account().unwrap_or_else(|_| json!({}));
    let billing = build_desktop_billing_snapshot(db);
    let _ = events_tx.send(json!({
        "type": "account_auth_changed",
        "signedIn": acc.get("signedIn").and_then(|v| v.as_bool()).unwrap_or(false),
        "email": acc.get("email").and_then(|v| v.as_str()).unwrap_or(""),
        "flowState": flow_state,
        "error": err,
        "billing": billing
    }));
}

fn normalize_packs(raw: Option<&Value>) -> Value {
    let Some(arr) = raw.and_then(|v| v.as_array()) else {
        return json!([]);
    };
    let cleaned: Vec<Value> = arr
        .iter()
        .filter_map(|p| {
            let id = p.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
            let price_usd = p.get("priceUsd").or_else(|| p.get("amountUsd")).and_then(|v| v.as_f64())?;
            let credits = p.get("credits").and_then(|v| v.as_f64()).unwrap_or(price_usd);
            let label = p
                .get("label")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("{credits:.0} credits"));
            let bonus_pct = p.get("bonusPct").and_then(|v| v.as_f64()).unwrap_or(0.0);
            Some(json!({
                "id": if id.is_empty() { format!("pack-{}", price_usd.round() as u64) } else { id.to_string() },
                "label": label,
                "credits": credits,
                "priceUsd": price_usd,
                "amountUsd": price_usd,
                "bonusPct": bonus_pct,
                "popular": p.get("popular").and_then(|v| v.as_bool()).unwrap_or(false)
            }))
        })
        .collect();
    Value::Array(cleaned)
}

pub(crate) fn build_desktop_billing_snapshot_with_target(db: &ZetoDb, cred_target: &str) -> Value {
    let account = db.get_account().unwrap_or_else(|_| json!({}));
    let meta = db
        .get_kv(DESKTOP_AUTH_META_KV)
        .ok()
        .flatten()
        .unwrap_or_else(|| json!({}));
    let auto_topup = super::account_billing::load_auto_topup(db);

    let has_token = load_token_named(cred_target).is_some();
    let signed_in = has_token
        && account
            .get("signedIn")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
    let user = meta.get("user").cloned().unwrap_or_else(|| json!({}));
    let email = if signed_in {
        account
            .get("email")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| user.get("email").and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_string()
    } else {
        String::new()
    };
    let display_name = if signed_in {
        user.get("displayName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    } else {
        String::new()
    };
    let credits_raw = meta.get("credits").cloned().unwrap_or_else(|| json!({}));
    let balance_credits = if signed_in {
        credits_raw
            .get("balanceCredits")
            .and_then(|v| v.as_f64())
    } else {
        None
    };
    let balance_micro = if signed_in {
        credits_raw
            .get("balanceMicroCredits")
            .and_then(|v| v.as_i64())
    } else {
        None
    };

    let usage_raw = meta.get("usage").cloned().unwrap_or_else(|| json!({}));
    let packs = if signed_in {
        normalize_packs(credits_raw.get("packs"))
    } else {
        json!([])
    };
    let orders = if signed_in {
        credits_raw.get("orders").cloned().unwrap_or_else(|| json!([]))
    } else {
        json!([])
    };
    let batches = if signed_in {
        credits_raw.get("batches").cloned().unwrap_or_else(|| json!([]))
    } else {
        json!([])
    };
    let stripe_enabled = credits_raw
        .get("stripeEnabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let models = if signed_in {
        meta.get("models").filter(|v| v.is_array()).cloned().unwrap_or_else(|| json!([]))
    } else {
        json!([])
    };
    let selected_model = if signed_in {
        meta.get("selectedModel").and_then(|v| v.as_str()).unwrap_or("").to_string()
    } else {
        String::new()
    };

    let selected_model_ids = super::desktop_models::load_selected_model_ids(db);
    json!({
        "ok": true,
        "accountOrigin": "https://zeto.zetbros.com",
        "linked": signed_in,
        "signedIn": signed_in,
        "email": email,
        "handle": display_name,
        "displayName": display_name,
        "deviceId": if signed_in { meta.get("deviceId").cloned().unwrap_or_else(|| json!("")) } else { json!("") },
        "deviceName": if signed_in { meta.get("deviceName").cloned().unwrap_or_else(|| json!("")) } else { json!("") },
        "expiresAt": if signed_in { meta.get("expiresAt").cloned().unwrap_or_else(|| json!("")) } else { json!("") },
        "onboardingCompleted": meta.get("onboardingCompleted").and_then(|v| v.as_bool()).unwrap_or(false),
        "buyCreditsUrl": ZETBROS_BUY_CREDITS_URL,
        "billingPortalUrl": ZETBROS_BUY_CREDITS_URL,
        "buyPageConfigured": true,
        "stripeEnabled": stripe_enabled,
        "creditPacks": packs,
        "orders": orders,
        "batches": batches,
        "credits": {
            "balanceCredits": balance_credits,
            "balanceMicroCredits": balance_micro,
            "currency": "credits",
        },
        "usage": usage_raw,
        "models": models,
        "selectedModel": selected_model,
        "selectedModelIds": selected_model_ids,
        "lastSyncAt": if signed_in { meta.get("lastSyncAt").and_then(|v| v.as_str()).unwrap_or("") } else { "" },
        "lastSyncStatus": if signed_in { meta.get("lastSyncStatus").and_then(|v| v.as_str()).unwrap_or("pending") } else { "not_connected" },
        "lastSyncError": meta.get("lastSyncError").and_then(|v| v.as_str()).unwrap_or(""),
        "autoTopUp": auto_topup
    })
}

pub(crate) fn build_desktop_billing_snapshot(db: &ZetoDb) -> Value {
    build_desktop_billing_snapshot_with_target(db, DESKTOP_CRED_TARGET)
}

// ── Token Exchange, Authenticated Reads, and Revoke ──────────────────────────
pub(crate) async fn exchange_desktop_token(
    api_base: &str,
    code: &str,
    code_verifier: &str,
    redirect_uri: &str,
    device_name: &str,
) -> Result<Value, String> {
    let url = format!("{}/api/zeto/desktop/token", api_base.trim_end_matches('/'));
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|_| "Could not initialize network client.".to_string())?;
    // Do NOT send an Origin header on the desktop token exchange.
    let resp = client
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .json(&json!({
            "code": code,
            "codeVerifier": code_verifier,
            "redirectUri": redirect_uri,
            "deviceName": device_name
        }))
        .send()
        .await
        .map_err(|_| "Could not reach zetbros.com to complete sign-in. Please check your connection.".to_string())?;

    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    if !status.is_success() || body.get("ok").and_then(|v| v.as_bool()) == Some(false) {
        let remote_err = body
            .get("error")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        return Err(match remote_err {
            Some(m) => m.to_string(),
            None => format!("Sign-in token exchange failed (HTTP {}).", status.as_u16()),
        });
    }
    let token = body
        .get("accessToken")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if token.is_empty() {
        return Err("Sign-in response did not include an access token.".to_string());
    }
    Ok(body)
}

pub(crate) async fn sync_desktop_account_with_target(
    db: &ZetoDb,
    api_base: &str,
    cred_target: &str,
) -> Result<Value, String> {
    let Some(token) = load_token_named(cred_target) else {
        clear_desktop_session_with_target(db, cred_target);
        return Err("Not signed in to zeto.zetbros.com.".to_string());
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|_| "Could not initialize network client.".to_string())?;
    let base = api_base.trim_end_matches('/');

    let (cred_res, dash_res, models_res) = tokio::join!(
        client
            .get(format!("{base}/api/zeto/credits"))
            .bearer_auth(&token)
            .header("Accept", "application/json")
            .send(),
        client
            .get(format!("{base}/api/zeto/dashboard?range=30d"))
            .bearer_auth(&token)
            .header("Accept", "application/json")
            .send(),
        client
            .get(format!("{base}/api/zeto/v1/models"))
            .bearer_auth(&token)
            .header("Accept", "application/json")
            .send()
    );

    let cred_resp = cred_res.map_err(|_| {
        let msg = "Could not reach zetbros.com right now to sync credits.";
        save_sync_error(db, msg);
        msg.to_string()
    })?;
    if cred_resp.status() == StatusCode::UNAUTHORIZED {
        clear_desktop_session_with_target(db, cred_target);
        return Err("Your zeto.zetbros.com session expired. Please sign in again.".to_string());
    }
    if !cred_resp.status().is_success() {
        let msg = format!(
            "zetbros.com returned HTTP {} while loading credits.",
            cred_resp.status().as_u16()
        );
        save_sync_error(db, &msg);
        return Err(msg);
    }
    let credits_json: Value = cred_resp.json().await.map_err(|_| {
        let msg = "Received an invalid credits response from zetbros.com.";
        save_sync_error(db, msg);
        msg.to_string()
    })?;
    if credits_json.get("authenticated").and_then(|v| v.as_bool()) == Some(false) {
        clear_desktop_session_with_target(db, cred_target);
        return Err("Your zeto.zetbros.com session expired. Please sign in again.".to_string());
    }

    let mut dash_json = json!({});
    if let Ok(resp) = dash_res {
        if resp.status() == StatusCode::UNAUTHORIZED {
            clear_desktop_session_with_target(db, cred_target);
            return Err("Your zeto.zetbros.com session expired. Please sign in again.".to_string());
        }
        if resp.status().is_success() {
            if let Ok(parsed) = resp.json::<Value>().await {
                if parsed.get("authenticated").and_then(|v| v.as_bool()) == Some(false) {
                    clear_desktop_session_with_target(db, cred_target);
                    return Err("Your zeto.zetbros.com session expired. Please sign in again.".to_string());
                }
                dash_json = parsed;
            }
        }
    }

    let mut models_pair: Option<(Value, String)> = None;
    if let Ok(resp) = models_res {
        if resp.status() == StatusCode::UNAUTHORIZED {
            clear_desktop_session_with_target(db, cred_target);
            return Err("Your zeto.zetbros.com session expired. Please sign in again.".to_string());
        }
        if resp.status().is_success() {
            if let Ok(parsed) = resp.json::<Value>().await {
                if parsed.get("authenticated").and_then(|v| v.as_bool()) == Some(false) {
                    clear_desktop_session_with_target(db, cred_target);
                    return Err("Your zeto.zetbros.com session expired. Please sign in again.".to_string());
                }
                models_pair = Some(super::desktop_models::normalize_remote_models(&parsed));
            }
        }
    }

    let mut meta = db
        .get_kv(DESKTOP_AUTH_META_KV)
        .ok()
        .flatten()
        .unwrap_or_else(|| json!({}));
    if let Some(m) = meta.as_object_mut() {
        m.insert("credits".into(), credits_json.clone());
        if let Some(u) = dash_json.get("user").filter(|v| v.is_object()) {
            m.insert("user".into(), u.clone());
        }
        if let Some(p) = dash_json.get("profile") {
            m.insert("profile".into(), p.clone());
        }
        if let Some(u) = dash_json.get("usage") {
            m.insert("usage".into(), u.clone());
        }
        if let Some(ob) = dash_json.get("onboardingCompleted") {
            m.insert("onboardingCompleted".into(), ob.clone());
        }
        if let Some((models_val, selected_model)) = models_pair {
            m.insert("models".into(), models_val);
            m.insert("selectedModel".into(), json!(selected_model));
        }
        m.insert("lastSyncAt".into(), json!(now_time_label()));
        m.insert("lastSyncStatus".into(), json!("synced"));
        m.insert("lastSyncError".into(), json!(""));
    }
    let _ = db.set_kv(DESKTOP_AUTH_META_KV, &meta);

    let email = meta
        .pointer("/user/email")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let display_name = meta
        .pointer("/user/displayName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    if let Ok(mut acc) = db.get_account() {
        if let Some(m) = acc.as_object_mut() {
            m.insert("signedIn".into(), json!(true));
            if !email.is_empty() {
                m.insert("email".into(), json!(&email));
            }
        }
        let _ = db.set_kv("account_profile", &acc);
    }

    if let Ok(Some(mut cur)) = db.get_oauth("oauth-zetbros", true) {
        if let Some(m) = cur.as_object_mut() {
            m.insert("connected".into(), json!(true));
            m.insert("handle".into(), json!(if display_name.is_empty() { &email } else { &display_name }));
            m.insert("accessToken".into(), json!(""));
            m.insert("refreshToken".into(), json!(""));
            m.insert("lastSync".into(), json!(now_time_label()));
        }
        let _ = db.upsert_oauth(&cur);
    }

    Ok(build_desktop_billing_snapshot_with_target(db, cred_target))
}

fn save_sync_error(db: &ZetoDb, msg: &str) {
    let mut meta = db
        .get_kv(DESKTOP_AUTH_META_KV)
        .ok()
        .flatten()
        .unwrap_or_else(|| json!({}));
    if let Some(m) = meta.as_object_mut() {
        m.insert("lastSyncStatus".into(), json!("unavailable"));
        m.insert("lastSyncError".into(), json!(msg));
    }
    let _ = db.set_kv(DESKTOP_AUTH_META_KV, &meta);
}

pub(crate) async fn revoke_and_clear_session_with_target(
    db: &ZetoDb,
    api_base: &str,
    cred_target: &str,
) {
    if let Some(token) = load_token_named(cred_target) {
        if let Ok(client) = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
        {
            let _ = client
                .post(format!("{}/api/zeto/desktop/revoke", api_base.trim_end_matches('/')))
                .bearer_auth(&token)
                .send()
                .await;
        }
    }
    clear_desktop_session_with_target(db, cred_target);
    cancel_active_flow();
}

pub(crate) async fn revoke_and_clear_session(db: &ZetoDb) {
    revoke_and_clear_session_with_target(db, ZETBROS_API_BASE, DESKTOP_CRED_TARGET).await;
}

// ── Loopback /callback Server ────────────────────────────────────────────────
#[derive(Clone)]
struct CallbackCtx {
    expected_state: String,
    code_verifier: String,
    redirect_uri: String,
    device_name: String,
    api_base: String,
    cred_target: String,
    db: ZetoDb,
    events_tx: Option<broadcast::Sender<Value>>,
    consumed: Arc<Mutex<bool>>,
    shutdown_tx: Arc<Mutex<Option<oneshot::Sender<()>>>>,
}

async fn handle_loopback_callback(
    State(ctx): State<CallbackCtx>,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    if let Some(err) = q.get("error").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        update_flow_phase("error", "Sign-in was cancelled or denied in the browser.");
        if let Some(tx) = &ctx.events_tx {
            emit_auth_event(tx, &ctx.db, "error", "Sign-in was cancelled or denied in the browser.");
        }
        if let Some(stx) = ctx.shutdown_tx.lock().ok().and_then(|mut g| g.take()) {
            let _ = stx.send(());
        }
        let _ = err;
        return (
            StatusCode::BAD_REQUEST,
            Html(callback_html("Sign-in cancelled", "You can close this tab and return to Zeto.")),
        );
    }

    let got_state = q.get("state").map(String::as_str).unwrap_or("");
    let code = q.get("code").map(|s| s.trim()).unwrap_or("");
    if got_state.is_empty() || !constant_time_eq(got_state, &ctx.expected_state) {
        return (
            StatusCode::BAD_REQUEST,
            Html(callback_html("Invalid sign-in state", "State verification failed. Please start sign-in from Zeto again.")),
        );
    }
    if code.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Html(callback_html("Missing sign-in code", "No authorization code was received. Please try again from Zeto.")),
        );
    }

    {
        let Ok(mut used) = ctx.consumed.lock() else {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Html(callback_html("Sign-in error", "Please try signing in again from Zeto.")),
            );
        };
        if *used {
            return (
                StatusCode::CONFLICT,
                Html(callback_html("Already connected", "You can close this tab and return to Zeto.")),
            );
        }
        *used = true;
    }

    update_flow_phase("exchanging", "");
    if let Some(stx) = ctx.shutdown_tx.lock().ok().and_then(|mut g| g.take()) {
        let _ = stx.send(());
    }

    let code_owned = code.to_string();
    let ctx_bg = ctx.clone();
    tokio::spawn(async move {
        let result = exchange_desktop_token(
            &ctx_bg.api_base,
            &code_owned,
            &ctx_bg.code_verifier,
            &ctx_bg.redirect_uri,
            &ctx_bg.device_name,
        )
        .await;

        match result {
            Ok(body) => {
                let token = body
                    .get("accessToken")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                if let Err(store_err) = store_token_named(&ctx_bg.cred_target, token) {
                    update_flow_phase("error", &store_err);
                    if let Some(tx) = &ctx_bg.events_tx {
                        emit_auth_event(tx, &ctx_bg.db, "error", &store_err);
                    }
                    return;
                }

                let user = body.get("user").cloned().unwrap_or_else(|| json!({}));
                let email = user
                    .get("email")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let display_name = user
                    .get("displayName")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let meta = json!({
                    "user": user,
                    "deviceId": body.get("deviceId").cloned().unwrap_or_else(|| json!("")),
                    "deviceName": body.get("deviceName").cloned().unwrap_or_else(|| json!(&ctx_bg.device_name)),
                    "expiresAt": body.get("expiresAt").cloned().unwrap_or_else(|| json!("")),
                    "lastSyncStatus": "pending",
                    "lastSyncError": ""
                });
                let _ = ctx_bg.db.set_kv(DESKTOP_AUTH_META_KV, &meta);

                if let Ok(mut acc) = ctx_bg.db.get_account() {
                    if let Some(m) = acc.as_object_mut() {
                        m.insert("signedIn".into(), json!(true));
                        if !email.is_empty() {
                            m.insert("email".into(), json!(&email));
                        }
                    }
                    let _ = ctx_bg.db.set_kv("account_profile", &acc);
                }
                if let Ok(Some(mut cur)) = ctx_bg.db.get_oauth("oauth-zetbros", true) {
                    if let Some(m) = cur.as_object_mut() {
                        m.insert("connected".into(), json!(true));
                        m.insert("handle".into(), json!(if display_name.is_empty() { &email } else { &display_name }));
                        m.insert("accessToken".into(), json!(""));
                        m.insert("refreshToken".into(), json!(""));
                        m.insert("lastSync".into(), json!(now_time_label()));
                    }
                    let _ = ctx_bg.db.upsert_oauth(&cur);
                }

                let _ = sync_desktop_account_with_target(&ctx_bg.db, &ctx_bg.api_base, &ctx_bg.cred_target).await;
                update_flow_phase("connected", "");
                if let Some(tx) = &ctx_bg.events_tx {
                    emit_auth_event(tx, &ctx_bg.db, "connected", "");
                }
            }
            Err(msg) => {
                update_flow_phase("error", &msg);
                if let Some(tx) = &ctx_bg.events_tx {
                    emit_auth_event(tx, &ctx_bg.db, "error", &msg);
                }
            }
        }
    });

    (
        StatusCode::OK,
        Html(callback_html(
            "Connected — you can close this tab",
            "Your Zeto desktop app is linking now. You can safely close this browser tab.",
        )),
    )
}

fn callback_html(title: &str, subtitle: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{title}</title></head>\
        <body style=\"margin:0;font-family:Segoe UI,system-ui,sans-serif;background:#141416;color:#eef4f6;\
        display:flex;align-items:center;justify-content:center;min-height:100vh\">\
        <div style=\"max-width:420px;padding:28px 32px;border-radius:14px;background:#1e2228;border:1px solid rgba(255,255,255,0.1);text-align:center\">\
        <h2 style=\"margin:0 0 8px;font-size:18px\">{title}</h2>\
        <p style=\"margin:0;color:#b4b4bc;font-size:14px;line-height:1.5\">{subtitle}</p>\
        </div></body></html>"
    )
}

async fn spawn_loopback_flow(
    db: ZetoDb,
    events_tx: Option<broadcast::Sender<Value>>,
    connect_base: &str,
    api_base: &str,
    cred_target: &str,
) -> Result<(String, u16, String), String> {
    cancel_active_flow();
    let (listener, port) = bind_loopback_listener().await?;
    let code_verifier = generate_code_verifier();
    let code_challenge = compute_code_challenge(&code_verifier);
    let state = generate_state();
    let device_name = detect_device_name();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let connect_url = build_connect_url(connect_base, &code_challenge, &state, port, &device_name);

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let (cancel_tx, cancel_rx) = oneshot::channel::<()>();
    let consumed = Arc::new(Mutex::new(false));
    let shutdown_slot = Arc::new(Mutex::new(Some(shutdown_tx)));

    let ctx = CallbackCtx {
        expected_state: state,
        code_verifier,
        redirect_uri,
        device_name: device_name.clone(),
        api_base: api_base.to_string(),
        cred_target: cred_target.to_string(),
        db: db.clone(),
        events_tx: events_tx.clone(),
        consumed: consumed.clone(),
        shutdown_tx: shutdown_slot.clone(),
    };

    let router = Router::new()
        .route("/callback", get(handle_loopback_callback))
        .with_state(ctx);

    {
        if let Ok(mut g) = flow_mutex().lock() {
            g.cancel_tx = Some(cancel_tx);
            g.status = LoginFlowStatus {
                state: "waiting".to_string(),
                connect_url: connect_url.clone(),
                port,
                device_name: device_name.clone(),
                error: String::new(),
            };
        }
    }

    tokio::spawn(async move {
        let server = axum::serve(listener, router).with_graceful_shutdown(async move {
            tokio::select! {
                _ = shutdown_rx => {},
                _ = cancel_rx => {},
                _ = tokio::time::sleep(std::time::Duration::from_secs(FLOW_TIMEOUT_SECS)) => {
                    let was_used = consumed.lock().map(|g| *g).unwrap_or(false);
                    if !was_used {
                        update_flow_phase("expired", "Sign-in timed out after 120 seconds. Click Sign in to try again.");
                        if let Some(tx) = &events_tx {
                            emit_auth_event(tx, &db, "expired", "Sign-in timed out after 120 seconds.");
                        }
                    }
                }
            }
        });
        let _ = server.await;
    });

    Ok((connect_url, port, device_name))
}

// ── Axum API Handlers ────────────────────────────────────────────────────────
pub(super) async fn start_desktop_login_api(State(st): State<AppState>) -> Response {
    match spawn_loopback_flow(
        st.db.clone(),
        Some(st.events_tx.clone()),
        ZETBROS_CONNECT_URL,
        ZETBROS_API_BASE,
        DESKTOP_CRED_TARGET,
    )
    .await
    {
        Ok((connect_url, port, device_name)) => ok_json(json!({
            "ok": true,
            "connectUrl": connect_url,
            "port": port,
            "deviceName": device_name,
            "expiresInSecs": FLOW_TIMEOUT_SECS
        })),
        Err(msg) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "LOOPBACK_START_FAILED", msg),
    }
}

pub(super) async fn cancel_desktop_login_api() -> Response {
    cancel_active_flow();
    ok_json(json!({ "ok": true, "state": "idle" }))
}

pub(super) async fn desktop_login_status_api(State(st): State<AppState>) -> Response {
    let status = flow_mutex()
        .lock()
        .map(|g| g.status.clone())
        .unwrap_or_default();
    let billing = build_desktop_billing_snapshot(&st.db);
    let account = st.db.get_account().unwrap_or_else(|_| json!({}));
    ok_json(json!({
        "ok": true,
        "state": status.state,
        "connectUrl": status.connect_url,
        "port": status.port,
        "deviceName": status.device_name,
        "error": status.error,
        "signedIn": billing.get("signedIn").cloned().unwrap_or(json!(false)),
        "email": account.get("email").cloned().unwrap_or(json!("")),
        "billing": billing
    }))
}

pub(super) async fn logout_desktop_account_api(State(st): State<AppState>) -> Response {
    revoke_and_clear_session(&st.db).await;
    emit_auth_event(&st.events_tx, &st.db, "idle", "");
    let conns = st.llm.list_oauth_with_usage().await.unwrap_or_default();
    let account = st.db.get_account().unwrap_or_else(|_| json!({}));
    ok_json(json!({
        "ok": true,
        "account": account,
        "billing": build_desktop_billing_snapshot(&st.db),
        "connections": conns
    }))
}

pub(super) async fn get_desktop_models_api(State(st): State<AppState>) -> Response {
    let snap = build_desktop_billing_snapshot(&st.db);
    ok_json(json!({
        "ok": true,
        "signedIn": snap.get("signedIn").cloned().unwrap_or(json!(false)),
        "selectedModel": snap.get("selectedModel").cloned().unwrap_or(json!("")),
        "selectedModelIds": snap.get("selectedModelIds").cloned().unwrap_or_else(|| json!([])),
        "models": snap.get("models").cloned().unwrap_or_else(|| json!([])),
        "lastSyncAt": snap.get("lastSyncAt").cloned().unwrap_or(json!(""))
    }))
}

#[cfg(test)]
#[path = "desktop_auth_tests.rs"]
mod tests;
