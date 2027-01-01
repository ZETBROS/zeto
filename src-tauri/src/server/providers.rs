use super::{err_json, ok_json, AppState};
use crate::db::{mask_secret, now_time_label};
use axum::extract::{Path as AxPath, Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::collections::HashMap;

// ── Settings & Providers ─────────────────────────────────────────────────────
pub(super) async fn patch_ui_settings(State(st): State<AppState>, Json(mut body): Json<Value>) -> Response {
    let Some(map) = body.as_object_mut() else {
        return err_json(StatusCode::BAD_REQUEST, "INVALID", "Expected JSON object.");
    };
    if let Some(routing_val) = map.remove("routing") {
        if let Some(rmap) = routing_val.as_object() {
            let _ = st.db.patch_routing(rmap);
        }
    }
    match st.db.patch_ui_settings(map) {
        Ok(settings) => {
            let _ = st.db.apply_chat_retention_policies();
            let routing = st.db.get_routing().unwrap_or_else(|_| json!({}));
            ok_json(json!({
                "ok": true,
                "settings": settings,
                "routing": routing,
                "chats": st.db.list_chats().unwrap_or_default()
            }))
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn patch_routing(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let Some(map) = body.as_object() else {
        return err_json(StatusCode::BAD_REQUEST, "INVALID", "Expected JSON object.");
    };
    match st.db.patch_routing(map) {
        Ok(routing) => ok_json(json!({ "ok": true, "routing": routing })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn create_provider(State(st): State<AppState>, Json(mut body): Json<Value>) -> Response {
    let id = format!("prov-{}", uuid::Uuid::new_v4().simple());
    let mut should_auto_fetch = false;
    if let Some(m) = body.as_object_mut() {
        m.insert("id".into(), json!(id));
        let key = m.get("apiKey").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let provider_kind = m.get("provider").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let endpoint = m.get("endpoint").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let is_local = crate::db::ZetoDb::is_local_provider(&provider_kind, &endpoint);
        let has_key = is_local || !key.trim().is_empty();
        m.insert(
            "maskedKey".into(),
            json!(if is_local && key.trim().is_empty() {
                "Local".to_string()
            } else {
                mask_secret(&key)
            }),
        );
        m.insert("hasKey".into(), json!(has_key));
        m.insert(
            "status".into(),
            json!(if !key.trim().is_empty() {
                "verified"
            } else if is_local {
                "local"
            } else {
                "unconfigured"
            }),
        );
        let models_empty = m
            .get("models")
            .and_then(|v| v.as_array())
            .map(|a| a.is_empty())
            .unwrap_or(true);
        m.entry("models").or_insert_with(|| json!([]));
        should_auto_fetch = has_key && models_empty;
    }
    let _ = st.db.upsert_provider(&body);

    // Auto-fetch models for newly added configured/local providers so models appear immediately
    let mut fetch_ok: Option<bool> = None;
    let mut fetch_detail: Option<String> = None;
    let mut added_models_count: usize = 0;
    if should_auto_fetch {
        match st.llm.fetch_provider_models(&id, None, None).await {
            Ok(fetched) => {
                let ok = fetched.get("ok").and_then(|v| v.as_bool()) == Some(true);
                fetch_ok = Some(ok);
                fetch_detail = fetched.get("detail").and_then(|v| v.as_str()).map(ToString::to_string);
                if ok {
                    let ids: Vec<String> = fetched
                        .get("models")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|item| item.get("id").and_then(|x| x.as_str()).map(ToString::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    added_models_count = ids.len();
                    if !ids.is_empty() {
                        if let Ok(Some(mut saved)) = st.db.get_provider(&id, true) {
                            if let Some(sm) = saved.as_object_mut() {
                                sm.insert("models".into(), json!(ids));
                            }
                            let _ = st.db.upsert_provider(&saved);
                        }
                    }
                }
            }
            Err(e) => {
                fetch_ok = Some(false);
                fetch_detail = Some(e);
            }
        }
    }

    ok_json(json!({
        "ok": true,
        "providerId": id,
        "fetchOk": fetch_ok,
        "fetchDetail": fetch_detail,
        "addedModelsCount": added_models_count,
        "providers": st.db.list_providers(false).unwrap_or_default(),
        "modelCapabilities": st.llm.model_capabilities()
    }))
}

pub(super) async fn patch_provider(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(patch): Json<Value>,
) -> Response {
    let Some(mut cur) = st.db.get_provider(&id, true).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Provider not found.");
    };
    let explicit_models_supplied = patch.get("models").is_some();
    let mut should_auto_fetch = false;
    if let (Some(cm), Some(pm)) = (cur.as_object_mut(), patch.as_object()) {
        let explicit_clear = pm
            .get("clearApiKey")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let key_just_added = pm
            .get("apiKey")
            .and_then(|v| v.as_str())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        for (k, v) in pm {
            if k == "id" || k == "clearApiKey" {
                continue;
            }
            if k == "apiKey" {
                let is_empty = v.as_str().map(|s| s.trim().is_empty()).unwrap_or(true);
                if is_empty && !explicit_clear {
                    continue;
                }
            }
            cm.insert(k.clone(), v.clone());
        }
        let key = cm.get("apiKey").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let provider_kind = cm.get("provider").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let endpoint = cm.get("endpoint").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let is_local = crate::db::ZetoDb::is_local_provider(&provider_kind, &endpoint);
        let has_key = is_local || !key.trim().is_empty();
        if explicit_clear {
            cm.insert("apiKey".into(), json!(""));
            if is_local {
                cm.insert("status".into(), json!("local"));
                cm.insert("maskedKey".into(), json!("Local"));
                cm.insert("hasKey".into(), json!(true));
            } else {
                cm.insert("status".into(), json!("unverified"));
                cm.insert("maskedKey".into(), json!(""));
                cm.insert("hasKey".into(), json!(false));
            }
        } else if !key.trim().is_empty() {
            cm.insert("status".into(), json!("verified"));
            cm.insert("maskedKey".into(), json!(mask_secret(&key)));
            cm.insert("hasKey".into(), json!(true));
        } else if is_local {
            cm.insert("status".into(), json!("local"));
            cm.insert("maskedKey".into(), json!("Local"));
        }
        let models_empty = cm
            .get("models")
            .and_then(|v| v.as_array())
            .map(|a| a.is_empty())
            .unwrap_or(true);
        should_auto_fetch = has_key && models_empty && (!explicit_models_supplied || key_just_added || is_local) && !explicit_clear;
    }
    let _ = st.db.upsert_provider(&cur);

    if should_auto_fetch {
        if let Ok(fetched) = st.llm.fetch_provider_models(&id, None, None).await {
            if fetched.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                let ids: Vec<String> = fetched
                    .get("models")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|item| item.get("id").and_then(|x| x.as_str()).map(ToString::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                if !ids.is_empty() {
                    if let Ok(Some(mut saved)) = st.db.get_provider(&id, true) {
                        if let Some(sm) = saved.as_object_mut() {
                            sm.insert("models".into(), json!(ids));
                        }
                        let _ = st.db.upsert_provider(&saved);
                    }
                }
            }
        }
    }

    ok_json(json!({
        "ok": true,
        "providers": st.db.list_providers(false).unwrap_or_default(),
        "modelCapabilities": st.llm.model_capabilities()
    }))
}

pub(super) async fn delete_provider(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let _ = st.db.delete_provider(&id);
    ok_json(json!({ "ok": true, "providers": st.db.list_providers(false).unwrap_or_default() }))
}

pub(super) async fn test_provider(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    match st.llm.test_provider(&id).await {
        Ok(mut res) => {
            if let Some(m) = res.as_object_mut() {
                m.insert("providers".into(), json!(st.db.list_providers(false).unwrap_or_default()));
            }
            ok_json(res)
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, "PROVIDER_ERROR", e),
    }
}

pub(super) async fn fetch_provider_models(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let api_key = body.get("apiKey").and_then(|v| v.as_str());
    let endpoint = body.get("endpoint").and_then(|v| v.as_str());
    match st.llm.fetch_provider_models(&id, api_key, endpoint).await {
        Ok(res) => ok_json(res),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "FETCH_MODELS_ERROR", e),
    }
}

// ── OAuth ────────────────────────────────────────────────────────────────────
pub(super) async fn list_oauth(State(st): State<AppState>) -> Response {
    let conns = st.llm.list_oauth_with_usage().await.unwrap_or_default();
    ok_json(json!({ "ok": true, "connections": conns }))
}

pub(super) async fn start_oauth(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let origin_host = format!("127.0.0.1:{}", st.api_port);
    match st.llm.start_oauth_flow(&id, &origin_host) {
        Ok(flow) => ok_json(flow),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "OAUTH_ERROR", e),
    }
}

pub(super) async fn disconnect_oauth(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    if id == "oauth-zetbros" {
        super::desktop_auth::revoke_and_clear_session(&st.db).await;
    } else if let Some(mut cur) = st.db.get_oauth(&id, true).ok().flatten() {
        if let Some(m) = cur.as_object_mut() {
            m.insert("connected".into(), json!(false));
            m.insert("handle".into(), json!(""));
            m.insert("accessToken".into(), json!(""));
            m.insert("refreshToken".into(), json!(""));
            m.insert("lastSync".into(), json!("Never"));
            m.remove("usage");
        }
        let _ = st.db.upsert_oauth(&cur);
    }
    let conns = st.llm.list_oauth_with_usage().await.unwrap_or_default();
    let account = st.db.get_account().unwrap_or_else(|_| json!({}));
    let billing = super::desktop_auth::build_desktop_billing_snapshot(&st.db);
    ok_json(json!({ "ok": true, "connections": conns, "account": account, "billing": billing }))
}

pub(super) async fn manual_oauth(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let token = body
        .get("accessToken")
        .or_else(|| body.get("token"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let handle = body.get("handle").and_then(|v| v.as_str()).unwrap_or("Connected").trim().to_string();
    if let Some(mut cur) = st.db.get_oauth(&id, true).ok().flatten() {
        if let Some(m) = cur.as_object_mut() {
            m.insert("connected".into(), json!(!token.is_empty()));
            m.insert("accessToken".into(), json!(token));
            m.insert("handle".into(), json!(if handle.is_empty() { "Connected".to_string() } else { handle }));
            m.insert("lastSync".into(), json!(now_time_label()));
        }
        let _ = st.db.upsert_oauth(&cur);
    }
    let mut sync_error = String::new();
    if id == "oauth-zetbros" {
        if !token.is_empty() {
            if let Ok(mut acc) = st.db.get_account() {
                if let Some(m) = acc.as_object_mut() {
                    m.insert("signedIn".into(), json!(true));
                }
                let _ = st.db.set_kv("account_profile", &acc);
            }
            if let Err(err) = super::account_billing::sync_remote_summary(&st.db, None).await {
                sync_error = err;
            }
        } else {
            super::account_billing::clear_remote_billing_cache(&st.db);
        }
    }
    let conns = st.llm.list_oauth_with_usage().await.unwrap_or_default();
    let account = st.db.get_account().unwrap_or_else(|_| json!({}));
    let billing = super::account_billing::build_billing_snapshot(&st.db);
    ok_json(json!({
        "ok": true,
        "connections": conns,
        "account": account,
        "billing": billing,
        "syncError": sync_error
    }))
}

pub(super) async fn oauth_callback(
    State(st): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let state_key = q.get("state").cloned().unwrap_or_default();
    let oauth_err = q.get("error").cloned().unwrap_or_default();
    let code = q.get("code").cloned().unwrap_or_default();
    let pending = if state_key.trim().is_empty() {
        None
    } else {
        st.llm
            .pending_oauth
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&state_key)
    };
    let (ok, status, heading, message) = if !oauth_err.is_empty() {
        (false, StatusCode::BAD_REQUEST, "Sign-In Cancelled or Failed", format!("OAuth error: {oauth_err}"))
    } else if pending.is_none() {
        (false, StatusCode::BAD_REQUEST, "Invalid OAuth Session", "The sign-in state was missing or expired. Please try again from Zeto.".to_string())
    } else if code.trim().is_empty() {
        (false, StatusCode::BAD_REQUEST, "Missing Sign-In Code", "zeto.zetbros.com did not return an authorization code. Please try again.".to_string())
    } else {
        let pend = pending.unwrap();
        let base_url = super::account_billing::account_base_url();
        match super::account_billing::exchange_oauth_code(&base_url, code.trim(), &pend.verifier, &pend.callback_url).await {
            Ok((access_token, refresh_token, handle)) => {
                if let Some(mut cur) = st.db.get_oauth(&pend.connection_id, true).ok().flatten() {
                    if let Some(m) = cur.as_object_mut() {
                        m.insert("connected".into(), json!(true));
                        m.insert("accessToken".into(), json!(access_token));
                        m.insert("refreshToken".into(), json!(refresh_token));
                        m.insert("handle".into(), json!(handle));
                        m.insert("lastSync".into(), json!(now_time_label()));
                    }
                    let _ = st.db.upsert_oauth(&cur);
                }
                if let Ok(mut acc) = st.db.get_account() {
                    if let Some(m) = acc.as_object_mut() {
                        m.insert("signedIn".into(), json!(true));
                    }
                    let _ = st.db.set_kv("account_profile", &acc);
                }
                let sync_note = match super::account_billing::sync_remote_summary(&st.db, Some(&base_url)).await {
                    Ok(_) => "Your account, credits, and usage are now linked.",
                    Err(_) => "Signed in, but credits and usage could not sync yet. Click Refresh in Settings.",
                };
                (true, StatusCode::OK, "Connected to zeto.zetbros.com", sync_note.to_string())
            }
            Err(msg) => (false, StatusCode::BAD_GATEWAY, "Sign-In Could Not Complete", msg),
        }
    };
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let ok_js = if ok { "true" } else { "false" };
    let msg_json = serde_json::to_string(if ok { "" } else { message.as_str() }).unwrap_or_else(|_| "\"\"".to_string());
    let target_origin = format!("http://127.0.0.1:{}", st.api_port);
    let body_html = format!(
        "<!doctype html><html><body style=\"font-family:sans-serif;background:#141416;color:#eef4f6;display:flex;align-items:center;justify-content:center;height:100vh\">\
        <div><h2>{}</h2><p>{}</p>\
        <script>if(window.opener){{window.opener.postMessage({{type:'zetbros-oauth-complete',ok:{},error:{}}},'{}');}}setTimeout(()=>window.close(),1400);</script></div></body></html>",
        esc(heading),
        esc(&message),
        ok_js,
        msg_json,
        target_origin
    );
    (status, Html(body_html))
}