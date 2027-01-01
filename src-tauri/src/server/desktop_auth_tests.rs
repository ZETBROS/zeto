use super::*;
use axum::http::HeaderMap;
use axum::routing::post;
use axum::Json;

#[test]
fn pkce_verifier_challenge_and_state_conform_to_rfc_specs() {
    let v = generate_code_verifier();
    assert!((43..=128).contains(&v.len()));
    assert!(v
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '~' | '-')));

    let c = compute_code_challenge(&v);
    assert!(!c.contains('='));
    assert!(!c.contains('+'));
    assert!(!c.contains('/'));
    assert_eq!(c, compute_code_challenge(&v));

    let s = generate_state();
    assert!((16..=128).contains(&s.len()));
    assert!(s
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')));
    assert!(constant_time_eq(&s, &s));
    assert!(!constant_time_eq(&s, "different-state-val"));
}

#[test]
fn build_connect_url_matches_contract() {
    let url = build_connect_url(ZETBROS_CONNECT_URL, "abc_123", "xyz-789", 45123, "My PC");
    assert_eq!(
        url,
        "https://zeto.zetbros.com/connect?challenge=abc_123&state=xyz-789&port=45123&device=My%20PC"
    );
}

#[test]
fn credential_store_roundtrip_and_delete_isolated() {
    let target = format!("zeto-test-desktop-auth-{}", uuid::Uuid::new_v4().simple());
    assert!(load_token_named(&target).is_none());
    store_token_named(&target, "zd_test_token_12345").expect("store token");
    assert_eq!(load_token_named(&target).as_deref(), Some("zd_test_token_12345"));
    delete_token_named(&target);
    assert!(load_token_named(&target).is_none());
}

#[tokio::test]
async fn full_loopback_pkce_exchange_sync_unauth_clear_and_revoke() {
    let dir = std::env::temp_dir().join(format!("zeto-pkce-test-{}", uuid::Uuid::new_v4().simple()));
    let db = ZetoDb::open(Some(dir.clone())).expect("temp db");
    let cred_target = format!("zeto-test-desktop-auth-{}", uuid::Uuid::new_v4().simple());
    let revoked = Arc::new(Mutex::new(false));
    let force_unauth = Arc::new(Mutex::new(false));
    let saw_origin = Arc::new(Mutex::new(false));

    let r_rev = revoked.clone();
    let r_unauth = force_unauth.clone();
    let r_origin = saw_origin.clone();

    let mock = Router::new()
        .route(
            "/api/zeto/desktop/token",
            post({
                let r_origin = r_origin.clone();
                move |headers: HeaderMap, Json(body): Json<Value>| {
                    let r_origin = r_origin.clone();
                    async move {
                        if headers.contains_key("origin") {
                            *r_origin.lock().unwrap() = true;
                        }
                        assert_eq!(body["code"], "one-time-code");
                        assert!(body["codeVerifier"].as_str().unwrap().len() >= 43);
                        assert!(body["redirectUri"].as_str().unwrap().ends_with("/callback"));
                        Json(json!({
                            "ok": true,
                            "accessToken": "zd_live_mock_token",
                            "tokenType": "Bearer",
                            "expiresAt": "2027-03-29T00:00:00Z",
                            "deviceId": "dev-1",
                            "deviceName": "TestBox",
                            "user": { "id": "u1", "email": "dev@example.org", "displayName": "Dev" }
                        }))
                    }
                }
            }),
        )
        .route(
            "/api/zeto/credits",
            get({
                let r_unauth = r_unauth.clone();
                move |headers: HeaderMap| {
                    let r_unauth = r_unauth.clone();
                    async move {
                        let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
                        if *r_unauth.lock().unwrap() || auth != "Bearer zd_live_mock_token" {
                            return (StatusCode::OK, Json(json!({ "authenticated": false })));
                        }
                        (
                            StatusCode::OK,
                            Json(json!({
                                "authenticated": true,
                                "balanceCredits": 125.5,
                                "balanceMicroCredits": 125500000,
                                "batches": [],
                                "orders": [],
                                "packs": [{ "id": "starter", "label": "Starter", "credits": 100, "priceUsd": 10, "bonusPct": 0 }],
                                "stripeEnabled": false
                            })),
                        )
                    }
                }
            }),
        )
        .route(
            "/api/zeto/dashboard",
            get({
                let r_unauth = r_unauth.clone();
                move |headers: HeaderMap| {
                    let r_unauth = r_unauth.clone();
                    async move {
                        let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
                        if *r_unauth.lock().unwrap() || auth != "Bearer zd_live_mock_token" {
                            return (StatusCode::UNAUTHORIZED, Json(json!({ "authenticated": false })));
                        }
                        (
                            StatusCode::OK,
                            Json(json!({
                                "authenticated": true,
                                "onboardingCompleted": true,
                                "user": { "id": "u1", "email": "dev@example.org", "displayName": "Dev" },
                                "profile": {},
                                "credits": { "balanceCredits": 125.5 },
                                "usage": {
                                    "range": "30d",
                                    "totalCredits": 12.4,
                                    "totalEvents": 14,
                                    "totalInputTokens": 6000,
                                    "totalOutputTokens": 3000,
                                    "topModel": "sample-model-a",
                                    "byModel": [{ "model": "sample-model-a", "provider": "demo", "requests": 14, "credits": 12.4 }],
                                    "recentEvents": []
                                }
                            })),
                        )
                    }
                }
            }),
        )
        .route(
            "/api/zeto/v1/models",
            get({
                let r_unauth = r_unauth.clone();
                move |headers: HeaderMap| {
                    let r_unauth = r_unauth.clone();
                    async move {
                        let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
                        if *r_unauth.lock().unwrap() || auth != "Bearer zd_live_mock_token" {
                            return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "unauthorized" })));
                        }
                        (
                            StatusCode::OK,
                            Json(json!({
                                "selectedModel": "sample-model-a",
                                "balanceCredits": 125.5,
                                "data": [
                                    { "id": "sample-model-a", "display_name": "Sample Model A", "owned_by": "demo", "provider_label": "Demo", "context_length": 128000, "supports_vision": true }
                                ]
                            })),
                        )
                    }
                }
            }),
        )
        .route(
            "/api/zeto/desktop/revoke",
            post({
                let r_rev = r_rev.clone();
                move |headers: HeaderMap| {
                    let r_rev = r_rev.clone();
                    async move {
                        if headers.get("authorization").and_then(|v| v.to_str().ok()) == Some("Bearer zd_live_mock_token") {
                            *r_rev.lock().unwrap() = true;
                        }
                        Json(json!({ "ok": true }))
                    }
                }
            }),
        );

    let mock_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mock_port = mock_listener.local_addr().unwrap().port();
    let mock_base = format!("http://127.0.0.1:{mock_port}");
    tokio::spawn(async move {
        let _ = axum::serve(mock_listener, mock).await;
    });

    let (connect_url, port, _dev) =
        spawn_loopback_flow(db.clone(), None, "https://zeto.zetbros.com/connect", &mock_base, &cred_target)
            .await
            .unwrap();
    let state_param = connect_url
        .split("state=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .to_string();

    let client = reqwest::Client::new();
    let bad = client
        .get(format!("http://127.0.0.1:{port}/callback?code=one-time-code&state=wrong-state-value"))
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

    let good = client
        .get(format!("http://127.0.0.1:{port}/callback?code=one-time-code&state={state_param}"))
        .send()
        .await
        .unwrap();
    assert_eq!(good.status(), StatusCode::OK);
    let html = good.text().await.unwrap();
    assert!(html.contains("Connected"));

    for _ in 0..40 {
        if load_token_named(&cred_target).is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(*saw_origin.lock().unwrap(), false);
    assert_eq!(load_token_named(&cred_target).as_deref(), Some("zd_live_mock_token"));

    let synced = sync_desktop_account_with_target(&db, &mock_base, &cred_target).await.unwrap();
    assert_eq!(synced["credits"]["balanceCredits"], 125.5);
    assert_eq!(synced["usage"]["totalInputTokens"], 6000);
    assert_eq!(synced["usage"]["totalOutputTokens"], 3000);
    assert_eq!(synced["usage"]["totalEvents"], 14);
    assert_eq!(synced["selectedModel"], "sample-model-a");
    assert_eq!(synced["models"].as_array().unwrap().len(), 1);
    assert_eq!(synced["models"][0]["displayName"], "Sample Model A");

    *force_unauth.lock().unwrap() = true;
    assert!(sync_desktop_account_with_target(&db, &mock_base, &cred_target).await.is_err());
    assert!(load_token_named(&cred_target).is_none());

    store_token_named(&cred_target, "zd_live_mock_token").unwrap();
    revoke_and_clear_session_with_target(&db, &mock_base, &cred_target).await;
    assert_eq!(*revoked.lock().unwrap(), true);
    assert!(load_token_named(&cred_target).is_none());

    drop(db);
    let _ = std::fs::remove_dir_all(dir);
}
