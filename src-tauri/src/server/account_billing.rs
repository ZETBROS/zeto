use super::{err_json, ok_json, sanitize_error_message, AppState};
use crate::db::{now_time_label, ZetoDb};
use crate::url_safety::{validate_outbound_url, UrlPolicy};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};

pub const DEFAULT_ZETBROS_ACCOUNT_URL: &str = "https://zeto.zetbros.com";
pub const DEFAULT_ZETBROS_OAUTH_AUTHORIZE_URL: &str = "https://zeto.zetbros.com/connect";
pub const DEFAULT_ZETBROS_CLIENT_ID: &str = "zeto-desktop";
pub const ACCOUNT_BILLING_KV: &str = "account_billing_v1";
pub const AUTO_TOPUP_KV: &str = "billing_auto_topup_v1";

const DEFAULT_CREDIT_PACKS_USD: &[u64] = &[10, 25, 50, 100];

pub(crate) fn account_base_url() -> String {
    if let Ok(raw) = std::env::var("ZETBROS_ACCOUNT_URL") {
        let trimmed = raw.trim().trim_end_matches('/');
        if !trimmed.is_empty() && validate_remote_url(trimmed, true).is_ok() {
            return trimmed.to_string();
        }
    }
    DEFAULT_ZETBROS_ACCOUNT_URL.to_string()
}

pub(crate) fn oauth_authorize_url() -> String {
    if let Ok(raw) = std::env::var("ZETBROS_OAUTH_URL") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && validate_remote_url(trimmed, true).is_ok() {
            return trimmed.to_string();
        }
    }
    DEFAULT_ZETBROS_OAUTH_AUTHORIZE_URL.to_string()
}

fn validate_remote_url(raw: &str, allow_loopback_http: bool) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL is empty.".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    let is_loopback = lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]");
    if !lower.starts_with("https://") && !(allow_loopback_http && is_loopback) {
        return Err("External account and billing URLs must use https://.".to_string());
    }
    let policy = UrlPolicy {
        allow_loopback: allow_loopback_http && is_loopback,
        allow_private_ips: false,
        allowed_domains: Vec::new(),
        blocked_domains: Vec::new(),
    };
    validate_outbound_url(trimmed, &policy)
}

pub(crate) fn resolve_buy_credits_url(cached_remote: Option<&str>) -> String {
    if let Ok(raw) = std::env::var("ZETBROS_BILLING_URL") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            if let Ok(valid) = validate_remote_url(trimmed, false) {
                return valid;
            }
        }
    }
    if let Some(remote) = cached_remote {
        let trimmed = remote.trim();
        if !trimmed.is_empty() {
            if let Ok(valid) = validate_remote_url(trimmed, false) {
                return valid;
            }
        }
    }
    String::new()
}

fn default_credit_packs() -> Value {
    let packs: Vec<Value> = DEFAULT_CREDIT_PACKS_USD
        .iter()
        .map(|usd| {
            json!({
                "id": format!("pack-{usd}"),
                "amountUsd": usd,
                "credits": usd,
                "label": format!("${usd}"),
                "popular": *usd == 25
            })
        })
        .collect();
    Value::Array(packs)
}

pub(crate) fn default_auto_topup() -> Value {
    json!({
        "enabled": false,
        "thresholdUsd": 5.0,
        "amountUsd": 25.0,
        "monthlyCapUsd": 100.0,
        "updatedAt": ""
    })
}

pub(crate) fn sanitize_auto_topup(input: &Value, existing: Option<&Value>) -> Result<Value, String> {
    let base = existing.cloned().unwrap_or_else(default_auto_topup);
    let obj = input
        .as_object()
        .ok_or_else(|| "Expected an automatic top-up configuration object.".to_string())?;

    let enabled = obj
        .get("enabled")
        .and_then(|v| v.as_bool())
        .or_else(|| base.get("enabled").and_then(|v| v.as_bool()))
        .unwrap_or(false);

    let raw_threshold = obj
        .get("thresholdUsd")
        .and_then(|v| v.as_f64())
        .or_else(|| base.get("thresholdUsd").and_then(|v| v.as_f64()))
        .unwrap_or(5.0);
    if !raw_threshold.is_finite() || raw_threshold < 1.0 || raw_threshold > 10_000.0 {
        return Err("Trigger threshold must be between $1 and $10,000.".to_string());
    }

    let raw_amount = obj
        .get("amountUsd")
        .and_then(|v| v.as_f64())
        .or_else(|| base.get("amountUsd").and_then(|v| v.as_f64()))
        .unwrap_or(25.0);
    if !raw_amount.is_finite() || raw_amount < 5.0 || raw_amount > 10_000.0 {
        return Err("Top-up amount must be between $5 and $10,000.".to_string());
    }

    let monthly_cap = match obj.get("monthlyCapUsd") {
        Some(Value::Null) => Value::Null,
        Some(v) => {
            let cap = v
                .as_f64()
                .ok_or_else(|| "Monthly cap must be a number or empty.".to_string())?;
            if !cap.is_finite() || cap < raw_amount || cap > 50_000.0 {
                return Err(format!(
                    "Monthly cap must be between ${raw_amount:.0} and $50,000."
                ));
            }
            json!((cap * 100.0).round() / 100.0)
        }
        None => base
            .get("monthlyCapUsd")
            .cloned()
            .unwrap_or_else(|| json!(100.0)),
    };

    Ok(json!({
        "enabled": enabled,
        "thresholdUsd": (raw_threshold * 100.0).round() / 100.0,
        "amountUsd": (raw_amount * 100.0).round() / 100.0,
        "monthlyCapUsd": monthly_cap,
        "updatedAt": now_time_label()
    }))
}

pub(crate) fn load_auto_topup(db: &ZetoDb) -> Value {
    db.get_kv(AUTO_TOPUP_KV)
        .ok()
        .flatten()
        .unwrap_or_else(default_auto_topup)
}

fn read_opt_f64(val: &Value, ptrs: &[&str]) -> Option<f64> {
    for ptr in ptrs {
        if let Some(n) = val.pointer(ptr).and_then(|v| v.as_f64()) {
            if n.is_finite() {
                return Some(n);
            }
        }
    }
    None
}

fn read_opt_str(val: &Value, ptrs: &[&str]) -> Option<String> {
    for ptr in ptrs {
        if let Some(s) = val.pointer(ptr).and_then(|v| v.as_str()) {
            let clean = s.trim();
            if !clean.is_empty() {
                return Some(clean.to_string());
            }
        }
    }
    None
}

fn parse_usage_window(raw: &Value, ptr: &str) -> Value {
    let pct = raw
        .pointer(ptr)
        .and_then(|obj| {
            obj.get("usedPct")
                .or_else(|| obj.get("used_pct"))
                .or_else(|| obj.get("percent"))
        })
        .and_then(|v| v.as_f64())
        .filter(|n| n.is_finite())
        .map(|n| n.clamp(0.0, 100.0));
    let label = raw
        .pointer(ptr)
        .and_then(|obj| obj.get("label"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            pct.map(|p| format!("{p:.0}%"))
                .unwrap_or_else(|| "—".to_string())
        });
    json!({
        "usedPct": pct,
        "label": label
    })
}

pub(crate) fn parse_remote_summary(raw: &Value) -> Value {
    let email = read_opt_str(raw, &["/email", "/account/email", "/user/email"]);
    let handle = read_opt_str(raw, &["/handle", "/account/handle", "/user/handle", "/username"]);
    let plan_name = read_opt_str(raw, &["/planName", "/plan/name", "/plan", "/subscription/tier"]);
    let balance_usd = read_opt_f64(
        raw,
        &[
            "/creditsBalanceUsd",
            "/credits/balanceUsd",
            "/credits/balance_usd",
            "/balanceUsd",
            "/balance_usd",
        ],
    );
    let credits_remaining = read_opt_f64(
        raw,
        &[
            "/creditsRemaining",
            "/credits/remaining",
            "/credits/balance",
            "/credits",
        ],
    )
    .or(balance_usd);
    let currency = read_opt_str(raw, &["/currency", "/credits/currency"])
        .unwrap_or_else(|| "USD".to_string());

    let monthly_credits_used = read_opt_f64(
        raw,
        &[
            "/usage/monthlyCreditsUsed",
            "/usage/monthly_credits_used",
            "/usage/monthCredits",
        ],
    );
    let monthly_cost_usd = read_opt_f64(
        raw,
        &[
            "/usage/monthlyCostUsd",
            "/usage/monthly_cost_usd",
            "/usage/monthCostUsd",
        ],
    );
    let monthly_tokens = read_opt_f64(
        raw,
        &[
            "/usage/monthlyTokens",
            "/usage/monthly_tokens",
            "/usage/monthTokens",
        ],
    )
    .map(|n| n.max(0.0).round() as u64);
    let total_messages = read_opt_f64(
        raw,
        &["/usage/totalMessages", "/usage/total_messages", "/usage/messages"],
    )
    .map(|n| n.max(0.0).round() as u64);

    let five_hour = if raw.pointer("/usage/fiveHour").is_some() {
        parse_usage_window(raw, "/usage/fiveHour")
    } else {
        parse_usage_window(raw, "/usage/five_hour")
    };
    let weekly = parse_usage_window(raw, "/usage/weekly");

    let buy_url = read_opt_str(
        raw,
        &["/buyCreditsUrl", "/buy_credits_url", "/billing/buyCreditsUrl"],
    )
    .and_then(|u| validate_remote_url(&u, false).ok())
    .unwrap_or_default();
    let portal_url = read_opt_str(
        raw,
        &["/billingPortalUrl", "/billing_portal_url", "/billing/portalUrl"],
    )
    .and_then(|u| validate_remote_url(&u, false).ok())
    .unwrap_or_default();

    let credit_packs = raw
        .get("creditPacks")
        .or_else(|| raw.pointer("/billing/creditPacks"))
        .and_then(|v| v.as_array())
        .filter(|arr| !arr.is_empty())
        .map(|arr| {
            let cleaned: Vec<Value> = arr
                .iter()
                .filter_map(|item| {
                    let usd = item
                        .get("amountUsd")
                        .or_else(|| item.get("amount_usd"))
                        .and_then(|v| v.as_f64())
                        .filter(|n| n.is_finite() && *n >= 1.0)?;
                    let credits = item
                        .get("credits")
                        .and_then(|v| v.as_f64())
                        .filter(|n| n.is_finite() && *n >= 0.0)
                        .unwrap_or(usd);
                    let id = item
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| format!("pack-{}", usd.round() as u64));
                    let label = item
                        .get("label")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| format!("${usd:.0}"));
                    Some(json!({
                        "id": id,
                        "amountUsd": usd,
                        "credits": credits,
                        "label": label,
                        "popular": item.get("popular").and_then(|v| v.as_bool()).unwrap_or(false)
                    }))
                })
                .collect();
            if cleaned.is_empty() {
                default_credit_packs()
            } else {
                Value::Array(cleaned)
            }
        });

    json!({
        "email": email.unwrap_or_default(),
        "handle": handle.unwrap_or_default(),
        "planName": plan_name.unwrap_or_default(),
        "credits": {
            "balanceUsd": balance_usd,
            "remaining": credits_remaining,
            "currency": currency,
        },
        "usage": {
            "fiveHour": five_hour,
            "weekly": weekly,
            "monthlyCreditsUsed": monthly_credits_used,
            "monthlyCostUsd": monthly_cost_usd,
            "monthlyTokens": monthly_tokens,
            "totalMessages": total_messages,
        },
        "creditPacks": credit_packs,
        "buyCreditsUrl": buy_url,
        "billingPortalUrl": portal_url,
        "syncedAt": now_time_label(),
        "lastSyncStatus": "synced",
        "lastSyncError": ""
    })
}

pub(crate) fn clear_remote_billing_cache(db: &ZetoDb) {
    let _ = db.set_kv(
        ACCOUNT_BILLING_KV,
        &json!({
            "email": "",
            "handle": "",
            "planName": "",
            "credits": { "balanceUsd": Value::Null, "remaining": Value::Null, "currency": "USD" },
            "usage": {
                "fiveHour": { "usedPct": Value::Null, "label": "—" },
                "weekly": { "usedPct": Value::Null, "label": "—" },
                "monthlyCreditsUsed": Value::Null,
                "monthlyCostUsd": Value::Null,
                "monthlyTokens": Value::Null,
                "totalMessages": Value::Null,
            },
            "buyCreditsUrl": "",
            "billingPortalUrl": "",
            "syncedAt": "",
            "lastSyncStatus": "not_connected",
            "lastSyncError": ""
        }),
    );
}

pub(crate) fn mark_remote_sync_unavailable(db: &ZetoDb, message: &str) {
    let mut cached = db
        .get_kv(ACCOUNT_BILLING_KV)
        .ok()
        .flatten()
        .unwrap_or_else(|| json!({}));
    if let Some(m) = cached.as_object_mut() {
        m.insert("lastSyncStatus".into(), json!("unavailable"));
        m.insert("lastSyncError".into(), json!(message));
    }
    let _ = db.set_kv(ACCOUNT_BILLING_KV, &cached);
}

pub(crate) fn build_billing_snapshot(db: &ZetoDb) -> Value {
    let account = db.get_account().unwrap_or_else(|_| json!({}));
    let oauth = db.get_oauth("oauth-zetbros", false).ok().flatten();
    let cached = db
        .get_kv(ACCOUNT_BILLING_KV)
        .ok()
        .flatten()
        .unwrap_or_else(|| json!({}));
    let auto_topup = load_auto_topup(db);

    let signed_in = account
        .get("signedIn")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || oauth
            .as_ref()
            .and_then(|o| o.get("connected"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
    let email = account
        .get("email")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| cached.get("email").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();
    let handle = oauth
        .as_ref()
        .and_then(|o| o.get("handle"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| cached.get("handle").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();

    let remote_buy = cached.get("buyCreditsUrl").and_then(|v| v.as_str());
    let remote_portal = cached.get("billingPortalUrl").and_then(|v| v.as_str());
    let buy_url = resolve_buy_credits_url(remote_buy);
    let portal_url = resolve_buy_credits_url(remote_portal.filter(|s| !s.is_empty()).or(remote_buy));

    let credit_packs = cached
        .get("creditPacks")
        .filter(|v| v.is_array())
        .cloned()
        .unwrap_or_else(default_credit_packs);

    let credits = cached.get("credits").cloned().unwrap_or_else(|| {
        json!({ "balanceUsd": Value::Null, "remaining": Value::Null, "currency": "USD" })
    });
    let usage = cached.get("usage").cloned().unwrap_or_else(|| {
        json!({
            "fiveHour": { "usedPct": Value::Null, "label": "—" },
            "weekly": { "usedPct": Value::Null, "label": "—" },
            "monthlyCreditsUsed": Value::Null,
            "monthlyCostUsd": Value::Null,
            "monthlyTokens": Value::Null,
            "totalMessages": Value::Null,
        })
    });

    let last_sync_status = cached
        .get("lastSyncStatus")
        .and_then(|v| v.as_str())
        .unwrap_or(if signed_in { "pending" } else { "not_connected" });
    let last_sync_error = cached
        .get("lastSyncError")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let last_sync_at = cached
        .get("syncedAt")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let plan_name = cached
        .get("planName")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    json!({
        "ok": true,
        "accountOrigin": account_base_url(),
        "linked": signed_in,
        "signedIn": signed_in,
        "email": email,
        "handle": handle,
        "planName": plan_name,
        "buyCreditsUrl": buy_url,
        "billingPortalUrl": portal_url,
        "buyPageConfigured": !buy_url.is_empty(),
        "creditPacks": credit_packs,
        "credits": credits,
        "usage": usage,
        "lastSyncAt": last_sync_at,
        "lastSyncStatus": last_sync_status,
        "lastSyncError": last_sync_error,
        "autoTopUp": auto_topup
    })
}

pub(crate) async fn sync_remote_summary(db: &ZetoDb, base_url_override: Option<&str>) -> Result<Value, String> {
    let Some(mut oauth) = db.get_oauth("oauth-zetbros", true)? else {
        return Err("Sign in with your zeto.zetbros.com account first to sync credits and usage.".to_string());
    };
    let token = oauth
        .get("accessToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if token.is_empty() {
        return Err("Sign in with your zeto.zetbros.com account first to sync credits and usage.".to_string());
    }

    let base = base_url_override
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .unwrap_or_else(account_base_url);
    let url = format!("{base}/api/account/summary");
    validate_remote_url(&url, true)?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|_| "Could not initialize network client for account sync.".to_string())?;

    let resp = client
        .get(&url)
        .bearer_auth(&token)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|_| {
            let msg = "Could not reach zeto.zetbros.com right now. Check your connection or try again later.";
            mark_remote_sync_unavailable(db, msg);
            msg.to_string()
        })?;

    let status = resp.status();
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        let msg = "Your zeto.zetbros.com session expired or was rejected. Please sign in again.";
        mark_remote_sync_unavailable(db, msg);
        return Err(msg.to_string());
    }
    if !status.is_success() {
        let msg = format!(
            "zeto.zetbros.com returned HTTP {} while syncing credits and usage.",
            status.as_u16()
        );
        mark_remote_sync_unavailable(db, &msg);
        return Err(msg);
    }

    let payload: Value = resp.json().await.map_err(|_| {
        let msg = "Received an invalid response while syncing from zeto.zetbros.com.";
        mark_remote_sync_unavailable(db, msg);
        msg.to_string()
    })?;

    let parsed = parse_remote_summary(&payload);
    db.set_kv(ACCOUNT_BILLING_KV, &parsed)?;

    // Update account_profile while preserving user's local preferred name.
    let mut acc = db.get_account()?;
    if let Some(m) = acc.as_object_mut() {
        m.insert("signedIn".into(), json!(true));
        if let Some(em) = parsed.get("email").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            m.insert("email".into(), json!(em));
        }
    }
    db.set_kv("account_profile", &acc)?;

    if let Some(m) = oauth.as_object_mut() {
        m.insert("connected".into(), json!(true));
        m.insert("lastSync".into(), parsed.get("syncedAt").cloned().unwrap_or_else(|| json!(now_time_label())));
        if let Some(h) = parsed.get("handle").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            m.insert("handle".into(), json!(h));
        }
        if let Some(u) = parsed.get("usage") {
            m.insert("usage".into(), u.clone());
        }
    }
    let _ = db.upsert_oauth(&oauth);

    Ok(build_billing_snapshot(db))
}

pub(crate) async fn exchange_oauth_code(
    base_url: &str,
    code: &str,
    verifier: &str,
    callback_url: &str,
) -> Result<(String, String, String), String> {
    let url = format!("{}/api/oauth/token", base_url.trim_end_matches('/'));
    validate_remote_url(&url, true)?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(|_| "Could not initialize network client for sign-in.".to_string())?;
    let resp = client
        .post(&url)
        .json(&json!({
            "grant_type": "authorization_code",
            "client_id": DEFAULT_ZETBROS_CLIENT_ID,
            "code": code,
            "redirect_uri": callback_url,
            "code_verifier": verifier
        }))
        .send()
        .await
        .map_err(|_| "Could not reach zeto.zetbros.com to finish sign-in. Try again once the account service is live.".to_string())?;

    if !resp.status().is_success() {
        return Err(format!(
            "zeto.zetbros.com rejected the sign-in code (HTTP {}).",
            resp.status().as_u16()
        ));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|_| "Received an invalid sign-in response from zeto.zetbros.com.".to_string())?;
    let access_token = body
        .get("access_token")
        .or_else(|| body.get("accessToken"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if access_token.is_empty() {
        return Err("Sign-in response from zeto.zetbros.com did not include an access token.".to_string());
    }
    let refresh_token = body
        .get("refresh_token")
        .or_else(|| body.get("refreshToken"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let handle = body
        .get("handle")
        .or_else(|| body.get("email"))
        .and_then(|v| v.as_str())
        .unwrap_or("Connected")
        .trim()
        .to_string();
    Ok((access_token, refresh_token, handle))
}

// ── HTTP Handlers ────────────────────────────────────────────────────────────
pub(super) async fn get_billing_api(State(st): State<AppState>) -> Response {
    ok_json(super::desktop_auth::build_desktop_billing_snapshot(&st.db))
}

pub(super) async fn patch_auto_topup_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let existing = load_auto_topup(&st.db);
    let next = match sanitize_auto_topup(&body, Some(&existing)) {
        Ok(v) => v,
        Err(msg) => return err_json(StatusCode::BAD_REQUEST, "INVALID_TOPUP", msg),
    };
    if let Err(e) = st.db.set_kv(AUTO_TOPUP_KV, &next) {
        return err_json(
            StatusCode::INTERNAL_SERVER_ERROR,
            "DB_ERROR",
            sanitize_error_message(&e),
        );
    }
    ok_json(json!({
        "ok": true,
        "autoTopUp": next,
        "syncedToRemote": false
    }))
}

pub(super) async fn sync_zetbros_account_api(State(st): State<AppState>) -> Response {
    match super::desktop_auth::sync_desktop_account_with_target(
        &st.db,
        super::desktop_auth::ZETBROS_API_BASE,
        super::desktop_auth::DESKTOP_CRED_TARGET,
    )
    .await
    {
        Ok(billing) => {
            let account = st.db.get_account().unwrap_or_else(|_| json!({}));
            let connections = st.llm.list_oauth_with_usage().await.unwrap_or_default();
            ok_json(json!({
                "ok": true,
                "account": account,
                "billing": billing,
                "connections": connections
            }))
        }
        Err(msg) => {
            let lower = msg.to_ascii_lowercase();
            let status = if lower.contains("not signed in") {
                StatusCode::BAD_REQUEST
            } else if lower.contains("expired") || lower.contains("rejected") {
                StatusCode::UNAUTHORIZED
            } else {
                StatusCode::BAD_GATEWAY
            };
            let billing = super::desktop_auth::build_desktop_billing_snapshot(&st.db);
            let account = st.db.get_account().unwrap_or_else(|_| json!({}));
            let _ = (billing, account);
            err_json(status, "SYNC_FAILED", msg)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db() -> (std::path::PathBuf, ZetoDb) {
        let dir = std::env::temp_dir().join(format!("zeto-billing-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");
        (dir, db)
    }

    #[test]
    fn buy_credits_url_defaults_empty_and_rejects_insecure() {
        assert_eq!(resolve_buy_credits_url(None), "");
        assert_eq!(resolve_buy_credits_url(Some("http://zeto.zetbros.com/billing")), "");
        assert_eq!(resolve_buy_credits_url(Some("javascript:alert(1)")), "");
        assert_eq!(
            resolve_buy_credits_url(Some("https://zeto.zetbros.com/billing/credits")),
            "https://zeto.zetbros.com/billing/credits"
        );
    }

    #[test]
    fn auto_topup_clamps_valid_values_and_rejects_invalid_bounds() {
        let ok = sanitize_auto_topup(
            &json!({ "enabled": true, "thresholdUsd": 10, "amountUsd": 30, "monthlyCapUsd": 120 }),
            None,
        )
        .unwrap();
        assert_eq!(ok["enabled"], true);
        assert_eq!(ok["thresholdUsd"], 10.0);
        assert_eq!(ok["amountUsd"], 30.0);
        assert_eq!(ok["monthlyCapUsd"], 120.0);

        assert!(sanitize_auto_topup(&json!({ "thresholdUsd": 0 }), None).is_err());
        assert!(sanitize_auto_topup(&json!({ "amountUsd": 2 }), None).is_err());
        assert!(sanitize_auto_topup(&json!({ "amountUsd": 50, "monthlyCapUsd": 20 }), None).is_err());
    }

    #[test]
    fn parse_remote_summary_extracts_credits_and_usage() {
        let parsed = parse_remote_summary(&json!({
            "email": "user@zetbros.com",
            "handle": "@alice",
            "planName": "Builder",
            "credits": { "balanceUsd": 42.5, "remaining": 4250, "currency": "USD" },
            "usage": {
                "fiveHour": { "usedPct": 22.4, "label": "22%" },
                "weekly": { "usedPct": 48.0 },
                "monthlyCreditsUsed": 18.25,
                "monthlyCostUsd": 18.25,
                "monthlyTokens": 123456,
                "totalMessages": 89
            },
            "buyCreditsUrl": "https://zeto.zetbros.com/credits"
        }));
        assert_eq!(parsed["email"], "user@zetbros.com");
        assert_eq!(parsed["credits"]["balanceUsd"], 42.5);
        assert_eq!(parsed["usage"]["fiveHour"]["label"], "22%");
        assert_eq!(parsed["usage"]["weekly"]["label"], "48%");
        assert_eq!(parsed["usage"]["monthlyTokens"], 123456);
        assert_eq!(parsed["buyCreditsUrl"], "https://zeto.zetbros.com/credits");
    }

    #[test]
    fn clear_cache_preserves_preferred_name_and_sync_requires_token() {
        let (dir, db) = temp_db();
        let saved = db.update_nickname("Alex").unwrap();
        assert_eq!(saved["nickname"], "Alex");

        let rt = tokio::runtime::Runtime::new().unwrap();
        let err = rt.block_on(sync_remote_summary(&db, None)).unwrap_err();
        assert!(err.contains("Sign in"));

        clear_remote_billing_cache(&db);
        let snap = build_billing_snapshot(&db);
        assert_eq!(snap["signedIn"], false);
        assert_eq!(snap["buyPageConfigured"], false);
        assert_eq!(snap["buyCreditsUrl"], "");
        assert_eq!(db.get_account().unwrap()["nickname"], "Alex");

        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
