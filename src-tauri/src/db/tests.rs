use super::*;

fn temp_db() -> (PathBuf, ZetoDb) {
    let dir = std::env::temp_dir().join(format!("zeto-db-test-{}", uuid::Uuid::new_v4().simple()));
    let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");
    (dir, db)
}

#[test]
fn fresh_db_has_no_personal_defaults_and_only_zetbros_oauth() {
    let (dir, db) = temp_db();
    let acc = db.get_account().unwrap();
    assert_eq!(acc["signedIn"], false);
    assert_eq!(acc["email"], "");
    assert_eq!(acc["nickname"], "");

    let oauths = db.list_oauth(false).unwrap();
    assert_eq!(oauths.len(), 1);
    assert_eq!(oauths[0]["id"], "oauth-zetbros");
    assert_eq!(oauths[0]["provider"], "zetbros");

    let home = default_home_dir();
    assert!(!home.contains("Zet Operator Harness"));

    drop(db);
    let _ = fs::remove_dir_all(dir);
}

#[cfg(windows)]
#[test]
fn provider_keys_and_oauth_tokens_are_dpapi_encrypted_and_migrated() {
    let (dir, db) = temp_db();

    // 1. Normal upsert encrypts apiKey at rest and decrypts on secret read.
    db.upsert_provider(&json!({
        "id": "prov-openai",
        "name": "OpenAI API",
        "provider": "openai",
        "apiKey": "sk-super-secret-openai-9999",
        "endpoint": "https://api.openai.com/v1",
        "models": []
    }))
    .unwrap();
    let raw_prov = db.get_table_item(PROVIDERS_TABLE, "prov-openai").unwrap().unwrap();
    let stored_key = raw_prov["apiKey"].as_str().unwrap();
    assert!(crate::credentials::is_encrypted_envelope(stored_key));
    assert!(!stored_key.contains("sk-super-secret"));

    let public_prov = db.get_provider("prov-openai", false).unwrap().unwrap();
    assert!(public_prov.get("apiKey").is_none());
    assert_eq!(public_prov["hasKey"], true);
    assert!(public_prov["maskedKey"].as_str().unwrap().ends_with("9999"));

    let secret_prov = db.get_provider("prov-openai", true).unwrap().unwrap();
    assert_eq!(secret_prov["apiKey"], "sk-super-secret-openai-9999");

    // 2. Simulate legacy plaintext records & legacy third-party OAuth row, then run migration.
    db.put_table_item(
        PROVIDERS_TABLE,
        "prov-anthropic",
        &json!({
            "id": "prov-anthropic",
            "name": "Anthropic",
            "provider": "anthropic",
            "apiKey": "sk-ant-legacy-plaintext-1234",
            "endpoint": "https://api.anthropic.com/v1"
        }),
    )
    .unwrap();
    db.put_table_item(
        OAUTH_TABLE,
        "oauth-openrouter",
        &json!({ "id": "oauth-openrouter", "provider": "openrouter", "accessToken": "or-old" }),
    )
    .unwrap();
    db.put_table_item(
        OAUTH_TABLE,
        "oauth-zetbros",
        &json!({
            "id": "oauth-zetbros",
            "name": "ZetBros",
            "provider": "zetbros",
            "connected": true,
            "accessToken": "zb-legacy-access-token",
            "refreshToken": "zb-legacy-refresh-token"
        }),
    )
    .unwrap();

    db.migrate_plaintext_secrets().unwrap();

    let raw_ant = db.get_table_item(PROVIDERS_TABLE, "prov-anthropic").unwrap().unwrap();
    assert!(crate::credentials::is_encrypted_envelope(raw_ant["apiKey"].as_str().unwrap()));
    assert_eq!(
        db.get_provider("prov-anthropic", true).unwrap().unwrap()["apiKey"],
        "sk-ant-legacy-plaintext-1234"
    );

    // Legacy third-party OAuth removed
    assert!(db.get_table_item(OAUTH_TABLE, "oauth-openrouter").unwrap().is_none());
    let raw_zb = db.get_table_item(OAUTH_TABLE, "oauth-zetbros").unwrap().unwrap();
    assert!(crate::credentials::is_encrypted_envelope(raw_zb["accessToken"].as_str().unwrap()));
    assert!(crate::credentials::is_encrypted_envelope(raw_zb["refreshToken"].as_str().unwrap()));
    let dec_zb = db.get_oauth("oauth-zetbros", true).unwrap().unwrap();
    assert_eq!(dec_zb["accessToken"], "zb-legacy-access-token");
    assert_eq!(dec_zb["refreshToken"], "zb-legacy-refresh-token");

    drop(db);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn shared_chat_snapshots_memory_and_updates_stay_isolated() {
    let dir = std::env::temp_dir().join(format!("zeto-memiso-{}", uuid::Uuid::new_v4().simple()));
    let db = ZetoDb::open(Some(dir.clone())).unwrap();

    // Seed MA global shared memories across all 3 tiers
    db.add_assistant_memory_dedup("user_profile", "City", "User lives in Tokyo.", Some(true)).unwrap();
    db.add_assistant_memory_dedup("preference", "Style", "Prefers concise replies.", Some(true)).unwrap();
    db.add_assistant_memory_dedup("episodic", "Work", "[2026-12-23 12:00] Working on Zeto.", Some(false)).unwrap();
    let ma_initial = db.list_assistant_memories().unwrap();
    let ma_initial_len = ma_initial.len();

    // Create two shared chats and one isolated chat
    db.upsert_chat(&json!({ "id": "chat-a", "title": "Shared A" })).unwrap();
    db.upsert_chat(&json!({ "id": "chat-b", "title": "Shared B" })).unwrap();
    db.upsert_chat(&json!({ "id": "chat-priv", "title": "Private" })).unwrap();

    let snap_a = db.ensure_chat_memory_snapshot("chat-a", true, true, None, false).unwrap();
    let snap_b = db.ensure_chat_memory_snapshot("chat-b", true, true, None, false).unwrap();
    let snap_p = db.ensure_chat_memory_snapshot("chat-priv", false, false, None, false).unwrap();

    // Shared chats inherit profile + preference snapshot, NEVER MA episodic
    assert!(snap_a.iter().any(|m| m["content"] == "User lives in Tokyo."));
    assert!(snap_a.iter().any(|m| m["content"] == "Prefers concise replies."));
    assert!(!snap_a.iter().any(|m| m["tier"] == "episodic"));
    assert_eq!(snap_a.len(), snap_b.len());
    assert!(snap_p.is_empty());

    // Saving inside Chat A updates ONLY Chat A (never MA, never Chat B)
    let (added_a, _) = db.add_chat_memory_dedup("chat-a", "preference", "Color", "Likes teal UI.", None).unwrap();
    let added_a_id = added_a.unwrap()["id"].as_str().unwrap().to_string();
    assert!(db.list_chat_memories("chat-a").unwrap().iter().any(|m| m["content"] == "Likes teal UI."));
    assert!(!db.list_chat_memories("chat-b").unwrap().iter().any(|m| m["content"] == "Likes teal UI."));
    assert!(!db.list_assistant_memories().unwrap().iter().any(|m| m["content"] == "Likes teal UI."));

    // Deleting snapshot item from Chat A does NOT delete from MA or Chat B
    let tokyo_id = snap_a.iter().find(|m| m["content"] == "User lives in Tokyo.").unwrap()["id"].as_str().unwrap().to_string();
    let (deleted_a, _) = db.delete_chat_memory_by_id("chat-a", &tokyo_id).unwrap();
    assert!(deleted_a);
    assert!(!db.list_chat_memories("chat-a").unwrap().iter().any(|m| m["content"] == "User lives in Tokyo."));
    assert!(db.list_chat_memories("chat-b").unwrap().iter().any(|m| m["content"] == "User lives in Tokyo."));
    assert!(db.list_assistant_memories().unwrap().iter().any(|m| m["content"] == "User lives in Tokyo."));

    // Only MA changes global shared memory; existing snapshots do NOT retroactively change
    db.add_assistant_memory_dedup("preference", "Font", "Prefers JetBrains Mono.", Some(true)).unwrap();
    assert_eq!(db.list_assistant_memories().unwrap().len(), ma_initial_len + 1);
    assert!(!db.list_chat_memories("chat-b").unwrap().iter().any(|m| m["content"] == "Prefers JetBrains Mono."));
    assert!(db.delete_chat_memory_by_id("chat-a", &added_a_id).unwrap().0);

    drop(db);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn session_search_excludes_main_agent_and_current_chat() {
    let dir = std::env::temp_dir().join(format!("zeto-sess-search-{}", uuid::Uuid::new_v4().simple()));
    let db = ZetoDb::open(Some(dir.clone())).unwrap();
    let _ = db.upsert_chat(&json!({
        "id": "head-assistant",
        "title": "Main Agent Secret",
        "updatedAt": "2026-12-24T12:00:00Z",
        "messages": [{ "role": "user", "text": "quantum banana recipe" }]
    }));
    let _ = db.upsert_chat(&json!({
        "id": "agent-abc123",
        "title": "Spawned Agent",
        "isAgentChat": true,
        "updatedAt": "2026-12-24T12:01:00Z",
        "messages": [{ "role": "user", "text": "quantum banana recipe" }]
    }));
    let _ = db.upsert_chat(&json!({
        "id": "chat-current",
        "title": "Current Chat",
        "updatedAt": "2026-12-24T12:02:00Z",
        "messages": [{ "role": "user", "text": "quantum banana recipe" }]
    }));
    let _ = db.upsert_chat(&json!({
        "id": "chat-past",
        "title": "Cooking Notes",
        "updatedAt": "2026-12-24T11:00:00Z",
        "messages": [{ "role": "user", "text": "Here is my quantum banana recipe." }]
    }));

    // Regular chat caller: hides head-assistant, agent-*, and itself
    let hits = db.search_sessions("quantum banana", "chat-current", 10, false);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0]["chatId"], json!("chat-past"));
    assert!(!hits.iter().any(|h| h["chatId"] == json!("head-assistant")));
    assert!(!hits.iter().any(|h| h["chatId"] == json!("agent-abc123")));

    // Main Assistant caller: can search ALL user + agent chats (excludes only itself)
    let ma_hits = db.search_sessions("quantum banana", "head-assistant", 10, true);
    assert_eq!(ma_hits.len(), 3);
    assert!(ma_hits.iter().any(|h| h["chatId"] == json!("agent-abc123")));
    assert!(ma_hits.iter().any(|h| h["chatId"] == json!("chat-current")));
    assert!(ma_hits.iter().any(|h| h["chatId"] == json!("chat-past")));
    assert!(!ma_hits.iter().any(|h| h["chatId"] == json!("head-assistant")));

    // Pagination envelope: total, offset, limit, hasMore
    let page1 = db.search_sessions_paginated("quantum banana", "head-assistant", 2, 0, true);
    assert_eq!(page1["total"], json!(3));
    assert_eq!(page1["offset"], json!(0));
    assert_eq!(page1["limit"], json!(2));
    assert_eq!(page1["hasMore"], json!(true));
    assert_eq!(page1["results"].as_array().unwrap().len(), 2);

    let page2 = db.search_sessions_paginated("quantum banana", "head-assistant", 2, 2, true);
    assert_eq!(page2["total"], json!(3));
    assert_eq!(page2["offset"], json!(2));
    assert_eq!(page2["hasMore"], json!(false));
    assert_eq!(page2["results"].as_array().unwrap().len(), 1);

    // Snippet word-boundary snapping + UTF-8/Japanese/emoji safety + ellipsis
    let long_msg = "This is a fairly lengthy introductory sentence mentioning unrelated filler words before the real topic starts: automation computer use, document generation, memory, workflows, browser snapshots, and 日本語テスト 🚀 tools for daily engineering work across many repositories and local environments in Windows.";
    let snip = ZetoDb::build_session_snippet(long_msg, "automation computer use", &["automation".into(), "computer".into(), "use".into()], 140);
    assert!(snip.starts_with("..."), "expected leading ellipsis: {snip}");
    assert!(snip.ends_with("..."), "expected trailing ellipsis: {snip}");
    assert!(snip.contains("automation computer use"), "matched phrase clipped: {snip}");
    assert!(!snip.starts_with("...utomation"), "sliced mid-word: {snip}");

    // Exact edge case where start lands right inside 'automation'
    let edge_msg = "alpha beta gamma delta epsilon zeta eta theta iota kappa automation computer use, document generation, memory, scheduling, browser tools, workflows, plugins, and more features.";
    let edge_snip = ZetoDb::build_session_snippet(edge_msg, "automation", &["automation".into()], 120);
    assert!(edge_snip.contains("automation"), "lost anchor word: {edge_snip}");
    assert!(!edge_snip.contains("...utomation"), "sliced anchor word mid-word: {edge_snip}");

    // Density centering picks the cluster instead of an isolated early hit
    let dense_msg = "Early automation mention. ".to_string()
        + &"filler words here and there. ".repeat(14)
        + "Here is automation with computer use and workflow memory tools together in one focused section.";
    let dense_snip = ZetoDb::build_session_snippet(&dense_msg, "automation workflow memory", &["automation".into(), "workflow".into(), "memory".into()], 140);
    assert!(dense_snip.contains("workflow memory"), "snippet did not center on densest cluster: {dense_snip}");

    // get_session_messages enforces the exact same visibility rules + pagination
    let _ = db.upsert_chat(&json!({
        "id": "chat-drill",
        "title": "Drill Target",
        "updatedAt": "2026-12-24T11:30:00Z",
        "messages": [
            { "role": "user", "sentAt": "10:00", "text": "First message" },
            { "role": "assistant", "sentAt": "10:01", "text": "Second message" },
            { "role": "user", "sentAt": "10:02", "text": "Third message" }
        ]
    }));
    assert!(db.get_session_messages("head-assistant", "chat-current", 0, 10, false).is_err());
    assert!(db.get_session_messages("agent-abc123", "chat-current", 0, 10, false).is_err());
    assert!(db.get_session_messages("chat-current", "chat-current", 0, 10, false).is_err());
    assert!(db.get_session_messages("agent-abc123", "head-assistant", 0, 10, true).is_ok());

    let m_p1 = db.get_session_messages("chat-drill", "chat-current", 0, 2, false).unwrap();
    assert_eq!(m_p1["total"], json!(3));
    assert_eq!(m_p1["hasMore"], json!(true));
    assert_eq!(m_p1["messages"].as_array().unwrap().len(), 2);
    assert_eq!(m_p1["messages"][0]["index"], json!(0));
    assert_eq!(m_p1["messages"][1]["text"], json!("Second message"));

    let m_p2 = db.get_session_messages("chat-drill", "chat-current", 2, 2, false).unwrap();
    assert_eq!(m_p2["hasMore"], json!(false));
    assert_eq!(m_p2["messages"][0]["index"], json!(2));
    assert_eq!(m_p2["messages"][0]["text"], json!("Third message"));

    drop(db);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn vault_record_detection_covers_every_encrypted_store() {
    let envelope = "aesgcm:v1:AAAAAAAAAAAAAAAA:AAAA";
    let cases: [(&str, fn(&ZetoDb, &str)); 5] = [
        ("provider key", |db, e| {
            db.put_table_item(PROVIDERS_TABLE, "p", &json!({ "id": "p", "apiKey": e })).unwrap()
        }),
        ("oauth access token", |db, e| {
            db.put_table_item(OAUTH_TABLE, "o", &json!({ "id": "o", "accessToken": e })).unwrap()
        }),
        ("oauth refresh token", |db, e| {
            db.put_table_item(OAUTH_TABLE, "o", &json!({ "id": "o", "refreshToken": e })).unwrap()
        }),
        ("credential", |db, e| {
            db.set_kv("encrypted_credentials", &json!([{ "ciphertext": e }])).unwrap()
        }),
        ("connector secret", |db, e| {
            db.set_kv("messaging_connectors", &json!([{ "config": { "botToken": e } }])).unwrap()
        }),
    ];
    for (label, store) in cases {
        let dir = std::env::temp_dir().join(format!("zeto-vault-scan-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");
        assert!(!db.has_vault_encrypted_records().unwrap(), "fresh db ({label})");
        store(&db, envelope);
        assert!(db.has_vault_encrypted_records().unwrap(), "{label}");
        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn default_chat_titles_and_client_chat_ids() {
    for title in ["", "  ", "New chat", "New Chat", "new thread", "Untitled chat", "UNTITLED CHAT "] {
        assert!(ZetoDb::is_default_chat_title(title), "{title:?}");
    }
    for title in ["Untitled chat (Branch)", "New chat ideas", "Tokyo trip"] {
        assert!(!ZetoDb::is_default_chat_title(title), "{title:?}");
    }
    assert!(ZetoDb::is_client_chat_id("chat-0123456789abcdef0123456789abcdef"));
    for id in ["chat-1", "agent-0123456789abcdef0123456789abcdef", "chat-0123456789ABCDEF0123456789abcdef", "chat-../../../../etc/passwd/aaaaaaaaaa"] {
        assert!(!ZetoDb::is_client_chat_id(id), "{id}");
    }
}

#[test]
fn unsent_chat_memory_seed_follows_shared_memory_but_keeps_chat_edits() {
    let (dir, db) = temp_db();
    let add = |content: &str| {
        db.add_assistant_memory_dedup("preference", content, content, Some(true)).unwrap();
    };
    add("Prefers concise replies.");
    add("Uses a dark theme everywhere.");

    let seed = db.build_initial_chat_memory_snapshot(true, true, None, false);
    db.upsert_chat(&json!({
        "id": "chat-new", "title": "Untitled chat", "messages": [],
        "memorySharing": { "profile": true, "preference": true, "episodic": false },
        "memories": seed, "memorySeed": seed, "memoriesInitialized": true,
        "promptMemoriesSnapshot": seed
    }))
    .unwrap();

    // Before the first message: one seeded entry removed and one added in this chat,
    // then a new shared memory is saved.
    let dark = seed.iter().find(|m| m["content"] == "Uses a dark theme everywhere.").unwrap();
    db.delete_chat_memory_by_id("chat-new", dark["id"].as_str().unwrap()).unwrap();
    db.add_chat_memory_dedup("chat-new", "preference", "Chat only", "Answer in French here.", None).unwrap();
    add("Writes Rust at work every day.");

    let contents = |chat: &Value| -> Vec<String> {
        chat["memories"].as_array().unwrap().iter().map(|m| m["content"].as_str().unwrap().to_string()).collect()
    };
    let has = |chat: &Value, text: &str| contents(chat).iter().any(|c| c == text);

    // Turning sharing off and on again drops and restores the untouched shared entries.
    let mut chat = db.get_chat("chat-new").unwrap().unwrap();
    db.refresh_unsent_chat_seed(&mut chat, Some(&json!({ "profile": false, "preference": false })), false);
    assert_eq!(contents(&chat), ["Answer in French here."]);
    db.refresh_unsent_chat_seed(&mut chat, None, false);

    let mut patch = serde_json::Map::new();
    patch.insert("defaultChatSystemPrompt".into(), json!("Be brief."));
    db.patch_ui_settings(&patch).unwrap();
    db.refresh_unsent_chat_seed(&mut chat, None, true);

    assert!(has(&chat, "Prefers concise replies."));
    assert!(has(&chat, "Writes Rust at work every day."));
    assert!(has(&chat, "Answer in French here."));
    assert!(!has(&chat, "Uses a dark theme everywhere."));
    // The seed (a fresh database ships one memory too), minus one, plus two.
    assert_eq!(contents(&chat).len(), seed.len() + 1);
    assert!(chat.get("memorySeed").is_none());
    assert!(chat.get("promptMemoriesSnapshot").is_none());
    assert_eq!(chat["systemPrompt"], "Be brief.");

    // After the first message nothing is refreshed any more.
    chat["messages"] = json!([{ "role": "user", "text": "hi" }]);
    chat["memorySeed"] = json!([]);
    add("Lives near the harbour.");
    db.refresh_unsent_chat_seed(&mut chat, None, true);
    // The seed (a fresh database ships one memory too), minus one, plus two.
    assert_eq!(contents(&chat).len(), seed.len() + 1);
    assert!(chat.get("memorySeed").is_none());

    drop(db);
    let _ = fs::remove_dir_all(dir);
}
