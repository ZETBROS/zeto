use super::{err_json, ok_json, AppState};
use crate::{connectors, workflows};
use axum::extract::{Path as AxPath, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::collections::HashMap;

// ── Messaging Connectors & Mobile Companion API ──────────────────────────────
pub(super) async fn list_connectors_api(State(st): State<AppState>) -> Response {
    ok_json(json!({
        "ok": true,
        "connectors": connectors::list_connectors_public(&st.db),
        "apiPort": st.api_port
    }))
}

pub(super) async fn create_connector_api(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    match connectors::upsert_connector(&st.db, &body, None, st.api_port) {
        Ok((conn, pairing)) => {
            if conn.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false) {
                if let Some(id) = conn.get("id").and_then(|v| v.as_str()) {
                    let _ = connectors::start_connector(st.db.clone(), st.llm.clone(), st.events_tx.clone(), id);
                }
            }
            (
                StatusCode::CREATED,
                Json(json!({
                    "ok": true,
                    "connector": conn,
                    "pairingPayload": pairing,
                    "connectors": connectors::list_connectors_public(&st.db)
                })),
            )
                .into_response()
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, "CONNECTOR_ERROR", e),
    }
}

pub(super) async fn update_connector_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    match connectors::upsert_connector(&st.db, &body, Some(&id), st.api_port) {
        Ok((conn, pairing)) => {
            if conn.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false) {
                let _ = connectors::start_connector(st.db.clone(), st.llm.clone(), st.events_tx.clone(), &id);
            } else {
                connectors::stop_connector_task(&id);
            }
            ok_json(json!({
                "ok": true,
                "connector": conn,
                "pairingPayload": pairing,
                "connectors": connectors::list_connectors_public(&st.db)
            }))
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, "CONNECTOR_ERROR", e),
    }
}

pub(super) async fn delete_connector_api(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    match connectors::delete_connector(&st.db, &id) {
        Ok(deleted) => ok_json(json!({
            "ok": true,
            "deleted": deleted,
            "connectors": connectors::list_connectors_public(&st.db)
        })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "CONNECTOR_ERROR", e),
    }
}

pub(super) async fn start_connector_api(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    match connectors::start_connector(st.db.clone(), st.llm.clone(), st.events_tx.clone(), &id) {
        Ok(conn) => ok_json(json!({
            "ok": true,
            "connector": conn,
            "connectors": connectors::list_connectors_public(&st.db)
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "CONNECTOR_START_ERROR", e),
    }
}

pub(super) async fn stop_connector_api(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    connectors::stop_connector_task(&id);
    ok_json(json!({
        "ok": true,
        "connectors": connectors::list_connectors_public(&st.db)
    }))
}

pub(super) async fn test_connector_api(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    match connectors::test_connector(&st.db, &id).await {
        Ok(res) => ok_json(res),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "CONNECTOR_TEST_FAILED", e),
    }
}

// Slack Events API incoming webhook (POST with X-Slack-Signature verification)
pub(super) async fn slack_webhook_receive(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let Some(conn) = connectors::get_connector_decrypted(&st.db, &id) else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Slack connector not found.");
    };
    let signing_secret = conn
        .pointer("/config/signingSecret")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if signing_secret.is_empty() {
        return err_json(StatusCode::FORBIDDEN, "SIGNING_SECRET_REQUIRED", "Slack signingSecret must be configured to verify webhooks.");
    }
    let ts = headers
        .get("x-slack-request-timestamp")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let sig = headers
        .get("x-slack-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !connectors::verify_slack_signature(signing_secret, ts, &body, sig) {
        return err_json(StatusCode::UNAUTHORIZED, "INVALID_SIGNATURE", "Invalid X-Slack-Signature.");
    }
    let Ok(payload) = serde_json::from_slice::<Value>(&body) else {
        return err_json(StatusCode::BAD_REQUEST, "INVALID_JSON", "Invalid JSON payload.");
    };
    if payload.get("type").and_then(|v| v.as_str()) == Some("url_verification") {
        let ch = payload.get("challenge").and_then(|v| v.as_str()).unwrap_or("");
        return ok_json(json!({ "challenge": ch }));
    }
    if let Some(ev) = payload.get("event") {
        if ev.get("bot_id").is_none() && ev.get("type").and_then(|v| v.as_str()) == Some("message") {
            let user = ev.get("user").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let channel = ev.get("channel").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let text = ev.get("text").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let bot_tok = conn
                .pointer("/config/botToken")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if !user.is_empty() && !channel.is_empty() && !text.is_empty() {
                let db_bg = st.db.clone();
                let llm_bg = st.llm.clone();
                let tx_bg = st.events_tx.clone();
                let cid = id.clone();
                tokio::spawn(async move {
                    if let Ok(reply) = connectors::dispatch_incoming_message(
                        &db_bg, &llm_bg, &tx_bg, &cid, "Slack", &user, None, &text, None,
                    )
                    .await
                    {
                        if !bot_tok.is_empty() {
                            let _ = connectors::send_slack_reply(&llm_bg.http, &bot_tok, &channel, &reply).await;
                        }
                    }
                });
            }
        }
    }
    ok_json(json!({ "ok": true }))
}

// Discord Relay / Webhook ingress (POST verified via X-Zeto-Connector-Secret)
pub(super) async fn discord_webhook_receive(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    headers: axum::http::HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let Some(conn) = connectors::get_connector_decrypted(&st.db, &id) else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Discord connector not found.");
    };
    let verify_secret = conn
        .pointer("/config/verifyToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if verify_secret.is_empty() {
        return err_json(
            StatusCode::FORBIDDEN,
            "MISSING_SECRET",
            "Configure a Verify Secret on this Discord connector before accepting webhook traffic.",
        );
    }
    let provided = headers
        .get("x-zeto-connector-secret")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !connectors::constant_time_eq(verify_secret.as_bytes(), provided.trim().as_bytes()) {
        return err_json(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "Invalid X-Zeto-Connector-Secret.");
    }
    let sender = body.get("senderId").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let handle = body.get("senderName").and_then(|v| v.as_str()).map(ToString::to_string);
    let channel = body.get("channelId").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if sender.is_empty() || text.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "INVALID", "senderId and text are required.");
    }
    match connectors::dispatch_incoming_message(
        &st.db,
        &st.llm,
        &st.events_tx,
        &id,
        "Discord",
        &sender,
        handle.as_deref(),
        &text,
        None,
    )
    .await
    {
        Ok(reply) => {
            let bot_tok = conn.pointer("/config/botToken").and_then(|v| v.as_str()).unwrap_or("");
            if !bot_tok.is_empty() && !channel.is_empty() {
                let _ = connectors::send_discord_reply(&st.llm.http, bot_tok, &channel, &reply).await;
            }
            ok_json(json!({ "ok": true, "reply": reply }))
        }
        Err(e) => err_json(StatusCode::FORBIDDEN, "DISPATCH_ERROR", e),
    }
}

// LINE Messaging API incoming webhook (POST with fail-closed X-Line-Signature HMAC-SHA256 base64 verification)
pub(super) async fn line_webhook_receive(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let Some(conn) = connectors::get_connector_decrypted(&st.db, &id) else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "LINE connector not found.");
    };
    let channel_secret = conn
        .pointer("/config/channelSecret")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let sig = headers
        .get("x-line-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !connectors::verify_line_signature(channel_secret, &body, sig) {
        return err_json(
            StatusCode::UNAUTHORIZED,
            "INVALID_SIGNATURE",
            "Missing channelSecret or invalid X-Line-Signature.",
        );
    }
    let Ok(payload) = serde_json::from_slice::<Value>(&body) else {
        return err_json(StatusCode::BAD_REQUEST, "INVALID_JSON", "Invalid JSON payload.");
    };
    let access_token = conn
        .pointer("/config/channelAccessToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if let Some(events) = payload.get("events").and_then(|v| v.as_array()) {
        for ev in events {
            if ev.get("type").and_then(|v| v.as_str()) != Some("message") {
                continue;
            }
            if ev.pointer("/message/type").and_then(|v| v.as_str()) != Some("text") {
                continue;
            }
            let text = ev
                .pointer("/message/text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let user_id = ev
                .pointer("/source/userId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let reply_token = ev
                .get("replyToken")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let sender_id = if !user_id.is_empty() {
                user_id
            } else {
                ev.pointer("/source/groupId")
                    .or_else(|| ev.pointer("/source/roomId"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string()
            };
            if sender_id.is_empty() || reply_token.is_empty() || text.is_empty() {
                continue;
            }
            let db_bg = st.db.clone();
            let llm_bg = st.llm.clone();
            let tx_bg = st.events_tx.clone();
            let cid = id.clone();
            let tok = access_token.clone();
            tokio::spawn(async move {
                if let Ok(reply) = connectors::dispatch_incoming_message(
                    &db_bg, &llm_bg, &tx_bg, &cid, "LINE", &sender_id, None, &text, None,
                )
                .await
                {
                    if !tok.is_empty() {
                        let _ = connectors::send_line_reply(&llm_bg.http, &tok, &reply_token, &reply).await;
                    }
                }
            });
        }
    }
    ok_json(json!({ "ok": true }))
}

fn parse_form_urlencoded(body: &[u8]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let s = String::from_utf8_lossy(body);
    for pair in s.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let k_sp = k.replace('+', " ");
        let v_sp = v.replace('+', " ");
        let key = urlencoding::decode(&k_sp).map(|c| c.into_owned()).unwrap_or(k_sp);
        let val = urlencoding::decode(&v_sp).map(|c| c.into_owned()).unwrap_or(v_sp);
        map.insert(key, val);
    }
    map
}

// Mattermost Outgoing Webhook (POST accepting form-urlencoded or JSON with fail-closed token check)
pub(super) async fn mattermost_webhook_receive(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let Some(conn) = connectors::get_connector_decrypted(&st.db, &id) else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Mattermost connector not found.");
    };
    let expected_token = conn
        .pointer("/config/webhookToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();

    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_json = content_type.contains("application/json")
        || body.iter().find(|b| !b.is_ascii_whitespace()).copied() == Some(b'{');

    let (supplied_token, user_id, user_name, bot_id, channel_id, post_id, text) = if is_json {
        let Ok(payload) = serde_json::from_slice::<Value>(&body) else {
            return err_json(StatusCode::BAD_REQUEST, "INVALID_JSON", "Invalid JSON payload.");
        };
        let get_s = |k: &str| payload.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        (
            get_s("token"),
            get_s("user_id"),
            get_s("user_name"),
            get_s("bot_id"),
            get_s("channel_id"),
            get_s("post_id"),
            get_s("text"),
        )
    } else {
        let form = parse_form_urlencoded(&body);
        let get_s = |k: &str| form.get(k).map(|s| s.trim().to_string()).unwrap_or_default();
        (
            get_s("token"),
            get_s("user_id"),
            get_s("user_name"),
            get_s("bot_id"),
            get_s("channel_id"),
            get_s("post_id"),
            get_s("text"),
        )
    };

    if !connectors::verify_mattermost_token(expected_token, &supplied_token) {
        return err_json(
            StatusCode::UNAUTHORIZED,
            "INVALID_TOKEN",
            "Missing webhookToken or invalid Mattermost outgoing webhook token.",
        );
    }

    if !bot_id.is_empty() || channel_id.is_empty() || text.is_empty() {
        return ok_json(json!({}));
    }

    let server_url = conn
        .pointer("/config/serverUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let bot_token = conn
        .pointer("/config/botToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let sender_id = if !user_id.is_empty() {
        user_id
    } else {
        user_name.clone()
    };
    if sender_id.is_empty() {
        return ok_json(json!({}));
    }

    let db_bg = st.db.clone();
    let llm_bg = st.llm.clone();
    let tx_bg = st.events_tx.clone();
    let cid = id.clone();
    tokio::spawn(async move {
        if let Some(bot_uname) =
            connectors::resolve_mattermost_bot_username(&llm_bg.http, &server_url, &bot_token).await
        {
            if !user_name.is_empty() && user_name.eq_ignore_ascii_case(&bot_uname) {
                return;
            }
        }
        let handle = if user_name.is_empty() {
            None
        } else {
            Some(user_name.as_str())
        };
        if let Ok(reply) = connectors::dispatch_incoming_message(
            &db_bg,
            &llm_bg,
            &tx_bg,
            &cid,
            "Mattermost",
            &sender_id,
            handle,
            &text,
            None,
        )
        .await
        {
            if !server_url.is_empty() && !bot_token.is_empty() {
                let root = if post_id.is_empty() {
                    None
                } else {
                    Some(post_id.as_str())
                };
                let _ = connectors::send_mattermost_reply(
                    &llm_bg.http,
                    &server_url,
                    &bot_token,
                    &channel_id,
                    root,
                    &reply,
                )
                .await;
            }
        }
    });

    ok_json(json!({}))
}

fn extract_bearer(headers: &axum::http::HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer ").or_else(|| h.strip_prefix("bearer ")))
        .map(str::trim)
}

// Paired Android & iOS Mobile Companion API
pub(super) async fn mobile_status_api(
    State(st): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Response {
    let Some(tok) = extract_bearer(&headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "Missing mobile device Bearer token.");
    };
    let Some(device) = connectors::authenticate_mobile_token(&st.db, tok) else {
        return err_json(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "Invalid or disabled mobile pairing token.");
    };
    let asst = st.db.get_assistant().unwrap_or_else(|_| json!({}));
    ok_json(json!({
        "ok": true,
        "app": "zeto",
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "device": device.get("name").cloned().unwrap_or_else(|| json!("Mobile")),
        "assistant": {
            "name": asst.get("name").cloned().unwrap_or_else(|| json!("Zeto")),
            "modelId": asst.get("modelId").cloned().unwrap_or_else(|| json!("")),
        },
        "chats": st.db.list_chats_summary().unwrap_or_default(),
        "workflowsCount": workflows::list_workflows(&st.db).len(),
        "runningBackgroundRuns": st.llm.list_background_runs().len(),
    }))
}

pub(super) async fn mobile_command_api(
    State(st): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let Some(tok) = extract_bearer(&headers) else {
        return err_json(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "Missing mobile device Bearer token.");
    };
    let Some(device) = connectors::authenticate_mobile_token(&st.db, tok) else {
        return err_json(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "Invalid or disabled mobile pairing token.");
    };
    let connector_id = device.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let device_name = device.get("name").and_then(|v| v.as_str()).unwrap_or("Mobile");
    let text = body.get("message").or_else(|| body.get("text")).and_then(|v| v.as_str()).unwrap_or("").trim();
    if text.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY", "message is required.");
    }
    let target = body.get("chatId").and_then(|v| v.as_str());
    match connectors::dispatch_incoming_message(
        &st.db,
        &st.llm,
        &st.events_tx,
        connector_id,
        "Mobile",
        connector_id,
        Some(device_name),
        text,
        target,
    )
    .await
    {
        Ok(reply) => ok_json(json!({ "ok": true, "reply": reply })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "MOBILE_COMMAND_ERROR", e),
    }
}