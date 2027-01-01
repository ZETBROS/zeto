use super::*;
use crate::server::org_finance::record_finance_entry;

fn seed_org(db: &ZetoDb) {
    let nodes = json!([
        {
            "id": "ceo", "parentId": null, "employeeName": "Ava Chief", "title": "CEO",
            "role": "Chief Executive Officer", "tier": "executive",
            "modelId": "model-exec", "reasoning": "high",
            "responsibilities": "Lead company", "permissionLevel": "standard"
        },
        {
            "id": "eng-mgr", "parentId": "ceo", "employeeName": "Al", "title": "Engineering Manager",
            "role": "Tech Lead", "tier": "manager",
            "modelId": "model-mgr", "reasoning": "high",
            "responsibilities": "Manage coders", "permissionLevel": "standard"
        },
        {
            "id": "coder-1", "parentId": "eng-mgr", "employeeName": "Sam Dev", "title": "Backend Coder",
            "role": "API Engineer", "tier": "worker",
            "modelId": "model-worker", "reasoning": "medium",
            "responsibilities": "Write APIs", "permissionLevel": "standard"
        }
    ]);
    db.set_kv(ORG_KV_KEY, &nodes).unwrap();
}

#[test]
fn proposal_lifecycle_applies_add_change_delete_and_blocks_root_delete() {
    let dir = std::env::temp_dir().join(format!("zeto-org-gov-{}", uuid::Uuid::new_v4().simple()));
    let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");
    let (tx, _rx) = broadcast::channel::<Value>(16);
    seed_org(&db);

    let bad = create_org_proposal(&db, &tx, &json!({ "category": "invalid", "title": "X" }), "c1");
    assert!(bad.is_err());

    let add_prop = create_org_proposal(
        &db,
        &tx,
        &json!({
            "category": "agent_addition",
            "title": "Add QA Worker",
            "requestedBy": "Engineering Manager",
            "rationale": "Test backlog growing",
            "payload": {
                "node": {
                    "id": "qa-1",
                    "parentId": "eng-mgr",
                    "employeeName": "Quinn QA",
                    "title": "QA Engineer",
                    "role": "Automated Testing",
                    "tier": "worker",
                    "modelId": "model-fast",
                    "reasoning": "low",
                    "responsibilities": "Write regression tests",
                    "permissionLevel": "standard"
                }
            }
        }),
        "c1",
    )
    .expect("create add proposal");
    let after_add = apply_approved_proposal(&db, &add_prop).expect("apply add").0.expect("nodes");
    assert_eq!(after_add.len(), 4);
    let qa = after_add.iter().find(|n| n["id"] == "qa-1").unwrap();
    assert_eq!(qa["employeeName"], json!("Quinn QA"));

    let swap_prop = create_org_proposal(
        &db,
        &tx,
        &json!({
            "category": "agent_change",
            "title": "Swap Backend Coder model",
            "requestedBy": "Engineering Manager",
            "rationale": "Lower cost with better accuracy",
            "payload": {
                "nodeId": "coder-1",
                "patch": { "modelId": "model-alt", "reasoning": "medium", "employeeName": "Sam Sr" }
            }
        }),
        "c1",
    )
    .expect("create swap proposal");
    let after_swap = apply_approved_proposal(&db, &swap_prop).expect("apply swap").0.expect("nodes");
    let swapped = after_swap.iter().find(|n| n["id"] == "coder-1").unwrap();
    assert_eq!(swapped["modelId"], json!("model-alt"));
    assert_eq!(swapped["employeeName"], json!("Sam Sr"));

    let del_ceo = json!({ "category": "agent_deletion", "payload": { "nodeId": "ceo" } });
    assert!(apply_approved_proposal(&db, &del_ceo).is_err());

    let del_qa = json!({ "category": "agent_deletion", "payload": { "nodeId": "qa-1" } });
    let after_del = apply_approved_proposal(&db, &del_qa).expect("apply del").0.expect("nodes");
    assert_eq!(after_del.len(), 3);

    drop(db);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn wgo_isolates_org_chats_enforces_ceo_direct_chat_and_aggregates_salary_and_finance() {
    let dir = std::env::temp_dir().join(format!("zeto-org-wgo-{}", uuid::Uuid::new_v4().simple()));
    let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");
    let (tx, _rx) = broadcast::channel::<Value>(16);
    seed_org(&db);

    // Unconfigured pricing returns 0.0 (no hardcoded model prices).
    let (empty_rates, empty_def) = load_model_pricing(&db);
    assert_eq!(estimate_cost_usd_with_rates("model-exec", 1_000_000, &empty_rates, empty_def), 0.0);

    // Operator-configured per-model pricing in KV drives API cost calculations.
    db.set_kv(
        ORG_MODEL_PRICING_KV_KEY,
        &json!({
            "defaultUsdPerMillion": 0.0,
            "rates": {
                "model-exec": 25.0,
                "model-worker": 0.8
            }
        }),
    )
    .unwrap();
    let (rates, def_rate) = load_model_pricing(&db);
    assert_eq!(estimate_cost_usd_with_rates("model-exec", 1_000_000, &rates, def_rate), 25.0);
    assert_eq!(estimate_cost_usd_with_rates("model-worker", 1_000_000, &rates, def_rate), 0.8);
    assert_eq!(estimate_cost_usd_with_rates("unknown-model", 1_000_000, &rates, def_rate), 0.0);

    let today = Local::now().date_naive().format("%Y-%m-%d").to_string();
    let stamp = format!("{today} 10:00:00");

    db.upsert_chat(&json!({
        "id": "chat-personal",
        "title": "Personal dinner plans",
        "isOrgChat": false,
        "status": "running",
        "modelId": "model-exec",
        "messages": [{ "id": "m1", "role": "assistant", "text": "Pasta", "thinkingTokens": 50000, "answerTokens": 50000, "sentAt": stamp }]
    }))
    .unwrap();

    db.upsert_chat(&json!({
        "id": "head-assistant",
        "title": "Org · Fake Assistant",
        "isOrgChat": true,
        "status": "running",
        "modelId": "model-exec",
        "messages": []
    }))
    .unwrap();

    db.upsert_chat(&json!({
        "id": "chat-ceo",
        "title": "Org · Q4 Launch",
        "isOrgChat": true,
        "orgRole": "ceo",
        "orgNodeId": "ceo",
        "status": "running",
        "modelId": "model-exec",
        "messages": [{
            "id": "mc1",
            "role": "assistant",
            "text": "Delegating backend work",
            "modelId": "model-exec",
            "thinkingTokens": 100000,
            "answerTokens": 100000,
            "sentAt": stamp,
            "subAgents": [{
                "id": "sa-1",
                "name": "Sam Dev",
                "modelId": "model-worker",
                "totalTokens": 1000000,
                "sentAt": stamp
            }]
        }]
    }))
    .unwrap();

    db.upsert_chat(&json!({
        "id": "agent-coder-1",
        "title": "Org · Backend Worker",
        "isOrgChat": true,
        "isAgentChat": true,
        "orgRole": "worker",
        "orgNodeId": "coder-1",
        "agentName": "Sam Dev",
        "status": "idle",
        "modelId": "model-worker",
        "messages": []
    }))
    .unwrap();

    let org_nodes = db.get_kv(ORG_KV_KEY).unwrap().unwrap().as_array().cloned().unwrap();
    assert_eq!(match_employee_node_id(&org_nodes, "total"), None);
    assert_eq!(match_employee_node_id(&org_nodes, "Sample Data"), None);
    assert_eq!(match_employee_node_id(&org_nodes, "Al"), Some("eng-mgr".to_string()));

    assert_eq!(extract_iso_date("2026年12月26日"), None);
    assert!(extract_iso_date("2026-12-26 10:00:00").is_some());

    db.upsert_chat(&json!({
        "id": "chat-spoof-title",
        "title": "Org · Personal Notes",
        "status": "idle",
        "modelId": "model-exec",
        "messages": []
    }))
    .unwrap();
    assert!(is_non_ceo_org_chat("agent-coder-1", &json!({ "isOrgChat": true, "orgRole": "worker" })));
    assert!(!is_non_ceo_org_chat("chat-ceo", &json!({ "isOrgChat": true, "orgRole": "ceo" })));
    assert!(apply_approved_proposal(&db, &json!({ "category": "agent_change", "payload": { "nodeId": "ceo", "patch": { "parentId": "eng-mgr" } } })).is_err());
    assert!(apply_approved_proposal(&db, &json!({ "category": "agent_addition", "payload": { "node": { "parentId": "ceo", "modelId": 123 } } })).is_err());

    record_finance_entry(
        &db,
        &tx,
        &json!({
            "kind": "revenue",
            "category": "Client Revenue",
            "amountUsd": 100.0,
            "date": today
        }),
        "Accountant",
    )
    .unwrap();
    record_finance_entry(
        &db,
        &tx,
        &json!({
            "kind": "spend",
            "category": "Payroll / Salaries",
            "amountUsd": 25.0,
            "employeeId": "coder-1",
            "date": today
        }),
        "Accountant",
    )
    .unwrap();

    let snap = compute_wgo_snapshot_from_active(
        &db,
        &[json!({
            "chatId": "chat-ceo",
            "currentStep": "Reviewing API plan",
            "subAgents": [{
                "id": "sa-live",
                "name": "Sam Dev",
                "status": "running",
                "task": "Write endpoints",
                "modelId": "model-worker",
                "steps": [{ "label": "Editing routes" }]
            }]
        })],
    );

    let activities = snap["activities"].as_array().unwrap();
    assert_eq!(activities.len(), 2);
    let ceo_act = activities.iter().find(|c| c["id"] == "chat-ceo").unwrap();
    let coder_act = activities.iter().find(|c| c["id"] == "agent-coder-1").unwrap();
    assert_eq!(ceo_act["canDirectChat"], json!(true));
    assert_eq!(ceo_act["estimatedCostUsd"], json!(5.0)); // 200k model-exec * $25/M
    assert_eq!(coder_act["canDirectChat"], json!(false));

    let running = snap["running"].as_array().unwrap();
    assert!(running.iter().any(|r| r["kind"] == "ceo" && r["canDirectChat"] == json!(true)));
    assert!(running.iter().any(|r| r["kind"] == "subagent" && r["canDirectChat"] == json!(false)));
    assert!(!running.iter().any(|r| r["chatId"] == "chat-personal" || r["chatId"] == "head-assistant"));

    let employees = snap["employees"].as_array().unwrap();
    let ceo_emp = employees.iter().find(|e| e["id"] == "ceo").unwrap();
    let coder_emp = employees.iter().find(|e| e["id"] == "coder-1").unwrap();
    assert_eq!(ceo_emp["canDirectChat"], json!(true));
    assert_eq!(ceo_emp["employeeName"], json!("Ava Chief"));
    assert_eq!(ceo_emp["weeklyCostUsd"], json!(5.0));
    assert_eq!(coder_emp["canDirectChat"], json!(false));
    assert_eq!(coder_emp["weeklyApiCostUsd"], json!(0.8)); // 1M model-worker * $0.8/M
    assert_eq!(coder_emp["weeklyManualCostUsd"], json!(25.0));
    assert_eq!(coder_emp["weeklyCostUsd"], json!(25.8));

    assert_eq!(snap["finance"]["weekly"]["revenue"], json!(100.0));
    assert_eq!(snap["finance"]["weekly"]["apiSpend"], json!(5.8));
    assert_eq!(snap["finance"]["weekly"]["totalSpend"], json!(30.8));
    assert_eq!(snap["finance"]["weekly"]["profitLoss"], json!(69.2));

    drop(db);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn auto_approve_recruit_and_fire_apply_immediately_but_keep_root_ceo() {
    let dir = std::env::temp_dir().join(format!("zeto-org-auto-{}", uuid::Uuid::new_v4().simple()));
    let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");
    let (tx, _rx) = broadcast::channel::<Value>(16);
    seed_org(&db);

    db.set_kv(
        super::super::org_settings::ORG_SETTINGS_KV_KEY,
        &json!({
            "compactSizeTokens": 200000,
            "autoApproveRecruit": true,
            "autoApproveFire": true
        }),
    )
    .unwrap();

    let recruited = create_org_proposal(
        &db,
        &tx,
        &json!({
            "category": "agent_addition",
            "title": "Recruit Analyst",
            "rationale": "Workload spike",
            "payload": {
                "node": {
                    "id": "analyst-1",
                    "parentId": "ceo",
                    "employeeName": "Nia",
                    "title": "Analyst",
                    "role": "Market Research",
                    "tier": "specialist",
                    "modelId": "model-worker",
                    "reasoning": "medium",
                    "responsibilities": "Research",
                    "permissionLevel": "sandbox"
                }
            }
        }),
        "ceo-chat",
    )
    .expect("auto recruit");
    assert_eq!(recruited["status"], json!("approved"));
    assert_eq!(db.get_kv(ORG_KV_KEY).unwrap().unwrap().as_array().unwrap().len(), 4);

    // Root CEO cannot be auto-fired; remains pending (or rejected on apply)
    let root_fire = create_org_proposal(
        &db,
        &tx,
        &json!({
            "category": "agent_deletion",
            "title": "Remove CEO",
            "rationale": "Test guard",
            "payload": { "nodeId": "ceo" }
        }),
        "ceo-chat",
    )
    .expect("root fire prop");
    assert_eq!(root_fire["status"], json!("pending"));
    assert_eq!(db.get_kv(ORG_KV_KEY).unwrap().unwrap().as_array().unwrap().len(), 4);

    let fired = create_org_proposal(
        &db,
        &tx,
        &json!({
            "category": "agent_deletion",
            "title": "Fire Analyst",
            "rationale": "Project completed",
            "payload": { "nodeId": "analyst-1" }
        }),
        "ceo-chat",
    )
    .expect("auto fire");
    assert_eq!(fired["status"], json!("approved"));
    assert_eq!(db.get_kv(ORG_KV_KEY).unwrap().unwrap().as_array().unwrap().len(), 3);

    drop(db);
    let _ = std::fs::remove_dir_all(dir);
}
