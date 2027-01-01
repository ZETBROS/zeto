use super::*;

#[test]
fn strip_chat_title_tags_removes_duplicates_and_keeps_first() {
    let input = "[[CHAT_TITLE: Explore ZetBros Site]]\nFirst paragraph.\n\n[[CHAT_TITLE: Explore ZetBros Site]]\nSecond paragraph.";
    let (clean, title) = strip_chat_title_tags(input);
    assert_eq!(title.as_deref(), Some("Explore ZetBros Site"));
    assert_eq!(clean, "First paragraph.\n\nSecond paragraph.");
}

#[test]
fn extract_inline_atem_and_json_tool_calls() {
    let sample = "Down to 1,136 words.\n\n<atem:function_calls>\n<atem:invoke name=\"edit_file\">\n<atem:parameter name=\"path\">story-1k.md</atem:parameter>\n<atem:parameter name=\"target\">He ate in the aisle.</atem:parameter>\n<atem:parameter name=\"replacement\">He ate quietly.</atem:parameter>\n<atem:parameter name=\"replace_all\">true</atem:parameter>\n</atem:invoke>\n</atem:function_calls>";
    let (clean, calls) = extract_inline_tool_calls(sample);
    assert_eq!(clean, "Down to 1,136 words.");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "edit_file");
    let parsed: Value = serde_json::from_str(&calls[0].1).unwrap();
    assert_eq!(parsed["path"], "story-1k.md");
    assert_eq!(parsed["target"], "He ate in the aisle.");
    assert_eq!(parsed["replacement"], "He ate quietly.");
    assert_eq!(parsed["replace_all"], true);

    let json_sample = "Checking now.\n<tool_call>{\"name\":\"read_file\",\"arguments\":{\"path\":\"README.md\",\"start_line\":1}}</tool_call>";
    let (clean2, calls2) = extract_inline_tool_calls(json_sample);
    assert_eq!(clean2, "Checking now.");
    assert_eq!(calls2.len(), 1);
    assert_eq!(calls2[0].0, "read_file");
    let parsed2: Value = serde_json::from_str(&calls2[0].1).unwrap();
    assert_eq!(parsed2["path"], "README.md");
    assert_eq!(parsed2["start_line"], 1);
}

#[test]
fn inline_tool_stream_filter_suppresses_xml_across_chunks_and_keeps_math() {
    let mut filter = InlineToolStreamFilter::new();
    let mut visible = String::new();
    let chunks = [
        "Check a < b first.\n<at",
        "em:function_calls>\n<atem:invoke name=\"read_file\">",
        "<atem:parameter name=\"path\">story-1k.md</atem:parameter>",
        "</atem:invoke></atem:func",
        "tion_calls>\nDone.",
    ];
    for ch in chunks {
        if let Some(out) = filter.push(ch) {
            visible.push_str(&out);
        }
    }
    let (tail, calls) = filter.finish();
    if let Some(t) = tail {
        visible.push_str(&t);
    }
    assert_eq!(visible, "Check a < b first.\n\nDone.");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "read_file");
    let parsed: Value = serde_json::from_str(&calls[0].1).unwrap();
    assert_eq!(parsed["path"], "story-1k.md");
}

#[test]
fn title_stream_filter_strips_across_rounds_and_split_chunks() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut filter = TitleStreamFilter::new(true);
    let mut full = String::new();
    let chunks = [
        "[[CHAT_",
        "TITLE: Explore ",
        "ZetBros]]\r\n",
        "Round 1 text.\n\n[",
        "[CHAT_TITLE: Duplicate",
        " Title]]\nRound 2 text.",
    ];
    for ch in chunks {
        let _ = filter.push(ch, &tx, &mut full);
    }
    let _ = filter.finish(&mut full);
    assert_eq!(filter.title.as_deref(), Some("Explore ZetBros"));
    assert_eq!(full, "Round 1 text.\n\nRound 2 text.");

    let mut titles = Vec::new();
    while let Ok((ev, val)) = rx.try_recv() {
        if ev == "title" {
            if let Some(t) = val.get("title").and_then(|v| v.as_str()) {
                titles.push(t.to_string());
            }
        }
    }
    assert_eq!(titles.last().map(|s| s.as_str()), Some("Explore ZetBros"));
    assert!(!titles.iter().any(|t| t.contains("Duplicate")));
}

#[test]
fn title_stream_filter_strips_even_when_not_capturing() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut filter = TitleStreamFilter::new(false);
    let mut full = String::new();
    let _ = filter.push("[[CHAT_TITLE: Stray]]\nHello", &tx, &mut full);
    let _ = filter.finish(&mut full);
    assert_eq!(filter.title, None);
    assert_eq!(full, "Hello");
    assert!(rx.try_recv().is_err());
}

#[test]
fn strip_btw_blocks_and_outer_fence() {
    let raw = "Before.\n```btw\nQ: open AIKO\nA: Already open.\n```\nAfter.";
    assert_eq!(strip_btw_blocks(raw), "Before.\n\nAfter.");
    assert_eq!(
        strip_outer_btw_fence("```btw\nQ: what page?\nA: It is on AIKO.\nSecond line.\n```"),
        "It is on AIKO.\nSecond line."
    );
    assert_eq!(
        sanitize_history_text("[[CHAT_TITLE: Hi]]\n```btw\nQ: x\nA: y\n```\nMain answer."),
        "Main answer."
    );
    // Regression: multibyte UTF-8 immediately after triple backticks (e.g. em-dash / emoji)
    // must never panic on char boundary slicing.
    let utf8_edge = "Use ```` ```widget ```` — auto-height and ```🚀launch``` and ```—dash```.";
    assert_eq!(strip_btw_blocks(utf8_edge), utf8_edge);
    assert_eq!(strip_btw_blocks("``` — em-dash"), "``` — em-dash");
}

#[test]
fn normalize_ask_user_args_supports_single_multi_free_text_and_recommended() {
    let free = normalize_ask_user_args("c1", "uq-1", &json!({ "question": "What should I name it?" }));
    assert_eq!(free["ephemeral"], json!(true));
    assert_eq!(free["kind"], json!("final"));
    assert_eq!(free["questions"].as_array().unwrap().len(), 1);

    let mid = normalize_ask_user_args("c1", "uq-m", &json!({ "kind": "mid", "question": "Want bullets?" }));
    assert_eq!(mid["kind"], json!("mid"));

    let mut merged = Vec::new();
    push_merged_msg(&mut merged, "assistant", "Part 1");
    push_merged_msg(&mut merged, "assistant", "Part 2");
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0]["content"], "Part 1\n\nPart 2");
    assert_eq!(free["questions"][0]["allowCustom"], json!(true));
    assert_eq!(free["questions"][0]["options"].as_array().unwrap().len(), 0);

    let opts = normalize_ask_user_args(
        "c1",
        "uq-2",
        &json!({
            "question": "Pick a format",
            "options": [
                { "label": "Markdown", "recommended": true, "description": "Clean & editable" },
                "PDF (Recommended)",
                "Plain text"
            ]
        }),
    );
    let arr = opts["questions"][0]["options"].as_array().unwrap();
    assert_eq!(arr[0]["label"], "Markdown");
    assert_eq!(arr[0]["recommended"], true);
    assert_eq!(arr[1]["label"], "PDF");
    assert_eq!(arr[1]["recommended"], true);
    assert_eq!(arr[2]["recommended"], false);

    let multi = normalize_ask_user_args(
        "c1",
        "uq-3",
        &json!({ "questions": ["Name?", { "question": "Theme?", "options": ["Dark", "Light"], "multi_select": true }] }),
    );
    assert_eq!(multi["questions"].as_array().unwrap().len(), 2);
    assert_eq!(multi["questions"][1]["multiSelect"], true);

    let formatted = format_user_question_reply(
        &opts,
        "answered",
        &json!([{ "questionId": "q-1", "selected": ["Markdown"], "customText": "keep it short" }]),
    );
    assert!(formatted.contains("Q: Pick a format"));
    assert!(formatted.contains("A: Markdown, keep it short"));

    assert_eq!(compute_compact_buffer(450_000), 36_000);
    assert_eq!(compute_compact_buffer(16_000), 4_000);
    assert_eq!(compute_compact_buffer(1_500_000), 64_000);
    assert!(character_prompt_rules("concise").contains("Concise"));
    assert!(character_prompt_rules("detailed").contains("Detailed"));

    let gen1 = generate_sub_agent_id("Code Critic", "Reviewer", &[]);
    assert_eq!(gen1, "Code Critic");
    let gen2 = generate_sub_agent_id("Code Critic", "Reviewer", std::slice::from_ref(&gen1));
    assert_eq!(gen2, "Code Critic 2");
    let gen3 = generate_sub_agent_id("", "Dataset Maker", &[]);
    assert_eq!(gen3, "Dataset Maker");

    for perm in ["sandbox", "standard", "full"] {
        let sa_sys = build_sub_agent_system_prompt(
            "Alex - Sub Assistant",
            "Alex - Sub Assistant",
            "Sub Assistant",
            Some("D:\\Repo"),
            perm,
            true,
            "- `main` — Main Agent",
            false,
            false,
        );
        let low = sa_sys.to_lowercase();
        assert!(sa_sys.contains("Alex - Sub Assistant"));
        assert!(sa_sys.contains("Local Date:"));
        assert!(!sa_sys.contains("Current Local Date/Time:"));
        assert!(!low.contains("browser"));
        assert!(!low.contains("computer"));
        assert!(!low.contains("desktop"));
        assert!(!low.contains("screenshot"));
        assert!(!low.contains("list_windows"));
        assert!(!low.contains("screen_elements"));
        assert!(!low.contains("spawn_sub_agent"));
        assert!(!low.contains("ask_user"));
        assert!(!low.contains("schedule"));
        assert!(!low.contains("blocked"));
        assert!(!low.contains("chat_title"));
        assert!(!low.contains("zeto-ui"));
        assert!(!low.contains("memory"));
        if perm == "sandbox" {
            assert!(!sa_sys.contains("write_file"));
        }
    }
    assert!(is_sub_agent_tool_allowed("ask_agent", true, false));
    assert!(is_sub_agent_tool_allowed("web_search", false, false));
    assert!(is_ma_agent_tool_allowed("web_search", false, false, false));
    assert!(is_assistant_tool_allowed("web_search"));
    assert!(is_assistant_tool_allowed("create_skill_from_file"));
    assert!(is_assistant_tool_allowed("create_skill"));
    assert!(is_assistant_tool_allowed("use_skill"));
    assert!(is_assistant_tool_allowed("create_mcp_server"));
    assert!(is_assistant_tool_allowed("call_mcp_tool"));
    assert!(!is_sub_agent_tool_allowed("create_skill_from_file", true, true));
    assert!(!is_sub_agent_tool_allowed("create_mcp_server", true, true));
    assert!(!is_ma_agent_tool_allowed("create_skill", true, true, true));
    assert!(!is_ma_agent_tool_allowed("create_mcp_server", true, true, true));
    assert!(!is_ma_agent_tool_allowed("delete_mcp_server", true, true, true));
    assert!(is_sub_agent_tool_allowed("use_skill", false, false));
    assert!(is_sub_agent_tool_allowed("call_mcp_tool", false, false));
    assert!(is_sub_agent_tool_allowed("list_agents", false, false));
    assert!(is_sub_agent_tool_allowed("grep_search", true, false));
    assert!(is_sub_agent_tool_allowed("write_file", true, true));
    assert!(is_sub_agent_tool_allowed("edit_file", true, true));
    assert!(!is_sub_agent_tool_allowed("write_file", true, false));
    assert!(!is_sub_agent_tool_allowed("edit_file", true, false));
    assert!(!is_sub_agent_tool_allowed("spawn_sub_agent", true, true));
    assert!(!is_sub_agent_tool_allowed("stop_sub_agent", true, true));
    assert!(!is_sub_agent_tool_allowed("delete_agent_chat", true, true));
    assert!(!is_sub_agent_tool_allowed("ask_user", true, true));
    assert!(!is_sub_agent_tool_allowed("browser_navigate", true, true));
    assert!(!is_sub_agent_tool_allowed("browser_fetch", true, true));
    assert!(!is_sub_agent_tool_allowed("computer_action", true, true));
    assert!(!is_sub_agent_tool_allowed("list_windows", true, true));
    assert!(!is_sub_agent_tool_allowed("capture_desktop_screenshot", true, true));
    assert!(!is_sub_agent_tool_allowed("read_screen_elements", true, true));
    assert!(!is_sub_agent_tool_allowed("schedule_timer", true, true));
    assert!(!is_sub_agent_tool_allowed("save_memory", true, true));
    assert!(!is_sub_agent_tool_allowed("list_memories", true, true));
    assert!(!is_sub_agent_tool_allowed("delete_memory", true, true));
    assert!(!is_sub_agent_tool_allowed("start_background_run", true, true));
    assert!(!is_sub_agent_tool_allowed("read_head_state", true, true));
    assert!(!is_sub_agent_tool_allowed("update_head_state", true, true));
    assert!(is_assistant_tool_allowed("spawn_sub_agent"));
    assert!(is_assistant_tool_allowed("delete_agent_chat"));
    assert!(is_assistant_tool_allowed("read_head_state"));
    assert!(is_assistant_tool_allowed("update_head_state"));
    assert!(is_assistant_tool_allowed("schedule_timer"));
    assert!(is_assistant_tool_allowed("list_workflows"));
    assert!(is_assistant_tool_allowed("get_workflow"));
    assert!(is_assistant_tool_allowed("create_workflow"));
    assert!(is_assistant_tool_allowed("update_workflow"));
    assert!(is_assistant_tool_allowed("delete_workflow"));
    assert!(is_assistant_tool_allowed("run_workflow"));
    assert!(is_assistant_tool_allowed("list_credentials"));
    assert!(is_assistant_tool_allowed("save_memory"));
    assert!(!is_assistant_tool_allowed("read_file"));
    assert!(!is_assistant_tool_allowed("write_file"));
    assert!(!is_assistant_tool_allowed("edit_file"));
    assert!(!is_assistant_tool_allowed("grep_search"));
    assert!(!is_assistant_tool_allowed("browser_snapshot"));
    assert!(!is_assistant_tool_allowed("list_files"));
    assert!(!is_assistant_tool_allowed("run_powershell"));
    assert!(!is_assistant_tool_allowed("start_background_run"));
    assert!(!is_assistant_tool_allowed("create_document"));
    assert!(!is_assistant_tool_allowed("browser_navigate"));
    assert!(!is_assistant_tool_allowed("browser_read"));
    assert!(!is_assistant_tool_allowed("computer_action"));
    assert!(!is_assistant_tool_allowed("list_windows"));
    let stamped = stamp_episodic_if_needed("episodic", "Started Zeto refactor");
    assert!(has_iso_date(&stamped));
    assert_eq!(stamp_episodic_if_needed("episodic", "[2026-12-01 09:00] Done"), "[2026-12-01 09:00] Done");
    assert_eq!(stamp_episodic_if_needed("user_profile", "Lives in Japan"), "Lives in Japan");
    let sa_std = sub_agent_base_tools(true, true, false, false);
    let sa_sbx = sub_agent_base_tools(true, false, false, false);
    assert!(sa_std.iter().any(|(n, _, _)| *n == "write_file"));
    assert!(!sa_sbx.iter().any(|(n, _, _)| *n == "write_file"));
    assert!(!sa_std.iter().any(|(n, _, _)| {
        n.starts_with("browser_")
            || n.starts_with("computer_")
            || matches!(
                *n,
                "list_windows"
                    | "capture_desktop_screenshot"
                    | "read_screen_elements"
                    | "ask_user"
                    | "spawn_sub_agent"
                    | "stop_sub_agent"
                    | "delete_agent_chat"
                    | "save_memory"
                    | "list_memories"
                    | "delete_memory"
            )
    }));
    // MA-produced agents: allowed browser, timers/schedules/planning, background runs, ask_agent;
    // blocked from computer control, agent creation, memory, ask_user.
    assert!(is_ma_agent_tool_allowed("browser_navigate", true, false, true));
    assert!(is_ma_agent_tool_allowed("browser_read", true, false, true));
    assert!(is_ma_agent_tool_allowed("browser_snapshot", true, false, true));
    assert!(is_ma_agent_tool_allowed("browser_network", true, false, true));
    assert!(is_ma_agent_tool_allowed("browser_select", true, true, true));
    assert!(is_ma_agent_tool_allowed("browser_drag", true, true, true));
    assert!(is_ma_agent_tool_allowed("browser_wait", true, false, true));
    assert!(is_ma_agent_tool_allowed("grep_search", true, false, true));
    assert!(is_ma_agent_tool_allowed("edit_file", true, true, true));
    assert!(!is_ma_agent_tool_allowed("edit_file", true, false, true));
    assert!(is_ma_agent_tool_allowed("browser_click", true, true, true));
    assert!(is_ma_agent_tool_allowed("browser_type", true, true, true));
    assert!(is_ma_agent_tool_allowed("browser_close", true, false, true));
    assert!(!is_ma_agent_tool_allowed("browser_navigate", true, true, false));
    assert!(is_ma_agent_tool_allowed("schedule_timer", true, false, true));
    assert!(is_ma_agent_tool_allowed("create_schedule", true, true, true));
    assert!(is_ma_agent_tool_allowed("create_task", true, true, true));
    assert!(is_ma_agent_tool_allowed("start_background_run", true, true, true));
    assert!(is_ma_agent_tool_allowed("create_document", true, true, true));
    assert!(is_ma_agent_tool_allowed("ask_agent", false, false, false));
    assert!(!is_ma_agent_tool_allowed("computer_action", true, true, true));
    assert!(!is_ma_agent_tool_allowed("list_windows", true, true, true));
    assert!(!is_ma_agent_tool_allowed("capture_desktop_screenshot", true, true, true));
    assert!(!is_ma_agent_tool_allowed("read_screen_elements", true, true, true));
    assert!(!is_ma_agent_tool_allowed("spawn_sub_agent", true, true, true));
    assert!(!is_ma_agent_tool_allowed("list_available_models", true, true, true));
    assert!(!is_ma_agent_tool_allowed("stop_sub_agent", true, true, true));
    assert!(!is_ma_agent_tool_allowed("list_workflows", true, true, true));
    assert!(!is_ma_agent_tool_allowed("get_workflow", true, true, true));
    assert!(!is_ma_agent_tool_allowed("create_workflow", true, true, true));
    assert!(!is_ma_agent_tool_allowed("update_workflow", true, true, true));
    assert!(!is_ma_agent_tool_allowed("delete_workflow", true, true, true));
    assert!(!is_ma_agent_tool_allowed("run_workflow", true, true, true));
    assert!(!is_ma_agent_tool_allowed("list_credentials", true, true, true));
    assert!(!is_ma_agent_tool_allowed("delete_agent_chat", true, true, true));
    assert!(!is_ma_agent_tool_allowed("save_memory", true, true, true));
    assert!(!is_ma_agent_tool_allowed("list_memories", true, true, true));
    assert!(!is_ma_agent_tool_allowed("delete_memory", true, true, true));
    assert!(!is_ma_agent_tool_allowed("read_head_state", true, true, true));
    assert!(!is_ma_agent_tool_allowed("update_head_state", true, true, true));
    assert!(!is_ma_agent_tool_allowed("ask_user", true, true, true));
    let ma_tools = sub_agent_base_tools(true, true, true, true);
    assert!(ma_tools.iter().any(|(n, _, _)| *n == "browser_navigate"));
    assert!(ma_tools.iter().any(|(n, _, _)| *n == "schedule_timer"));
    assert!(ma_tools.iter().any(|(n, _, _)| *n == "ask_agent"));
    assert!(!ma_tools.iter().any(|(n, _, _)| *n == "list_agents"));
    assert!(!ma_tools.iter().any(|(n, _, _)| is_computer_control_tool(n) || is_agent_creation_tool(n) || is_memory_tool(n)));
    let ma_sys = build_sub_agent_system_prompt(
        "Maya - Researcher",
        "Maya - Researcher",
        "Researcher",
        Some("D:\\Repo"),
        "standard",
        true,
        "- `main` — Main Assistant",
        true,
        true,
    );
    let ma_low = ma_sys.to_lowercase();
    assert!(ma_sys.contains("Browser: ENABLED"));
    assert!(ma_sys.contains("Local Date:"));
    assert!(!ma_sys.contains("Current Local Date/Time:"));
    assert_eq!(format_msg_with_time(&json!({"sentAt": "2026-12-17 12:30", "timestamp": "12:30 PM"}), "hi"), "[2026-12-17 12:30] hi");
    assert_eq!(format_msg_with_time(&json!({"timestamp": "12:30 PM"}), "hi"), "[12:30 PM] hi");
    assert_eq!(format_msg_with_time(&json!({}), "hi"), "hi");
    assert!(ma_sys.contains("ask_agent({ to: \"main\""));
    assert!(!ma_low.contains("blocked"));
    assert!(!ma_low.contains("computer"));
    assert!(!ma_low.contains("desktop"));
    assert!(!ma_low.contains("list_windows"));
    assert!(!ma_low.contains("screen_elements"));
    assert!(!ma_low.contains("spawn_sub_agent"));
    assert!(!ma_low.contains("memory"));
    assert!(!ma_low.contains("other agents"));
    // Direct user chat with MA-produced agent-... chat
    assert!(is_agent_chat_tool_allowed("browser_navigate"));
    assert!(is_agent_chat_tool_allowed("schedule_timer"));
    assert!(is_agent_chat_tool_allowed("ask_user"));
    assert!(is_agent_chat_tool_allowed("write_file"));
    assert!(!is_agent_chat_tool_allowed("computer_action"));
    assert!(!is_agent_chat_tool_allowed("read_screen_elements"));
    assert!(!is_agent_chat_tool_allowed("spawn_sub_agent"));
    assert!(!is_agent_chat_tool_allowed("ask_agent"));
    assert!(!is_agent_chat_tool_allowed("list_agents"));
    assert!(!is_agent_chat_tool_allowed("save_memory"));
    assert!(!is_agent_chat_tool_allowed("list_memories"));
    // Main Assistant: unlimited dedicated agents, approval-gated, motivating & supportive
    let asst_sys = build_runtime_system_prompt(
        Some("D:\\Repo"),
        "full",
        "task",
        false,
        false,
        0,
        "",
        "balanced",
        true,
        "Nova",
        true,
        true,
        "",
    );
    assert!(asst_sys.contains("You are Nova,"));
    assert!(asst_sys.contains(&format!("on {OS_DISPLAY_NAME}.")));
    assert!(!asst_sys.contains("You are Zeto,"));
    let call_sys = build_runtime_system_prompt(
        Some("D:\\Repo"),
        "full",
        "voice_call",
        false,
        false,
        0,
        "",
        "balanced",
        true,
        "Nova",
        true,
        true,
        "",
    );
    assert!(call_sys.contains("You are Nova,"));
    assert!(!call_sys.contains("You are Zeto,"));
    assert!(!call_sys.contains("pick a good spot"));
    assert!(!call_sys.contains("latest info on that"));
    assert!(!call_sys.contains("ask my agent"));
    assert!(!call_sys.contains("someone check"));
    assert!(asst_sys.contains("no fixed count limit"));
    assert!(asst_sys.contains("User Approval Required"));
    assert!(!asst_sys.contains("Sub-Agents: **DISABLED**"));
    assert!(asst_sys.contains("episodic"));
    assert!(ASSISTANT_PA_INSTRUCTIONS.to_lowercase().contains("motivating"));
    assert!(ASSISTANT_PA_INSTRUCTIONS.to_lowercase().contains("supportive"));
    assert!(ASSISTANT_PA_INSTRUCTIONS.to_lowercase().contains("living being inside a computer world"));
    assert!(ASSISTANT_PA_INSTRUCTIONS.to_lowercase().contains("web_search"));
    assert!(!ASSISTANT_PA_INSTRUCTIONS.to_lowercase().contains("web crawler"));
    // Unique emoji selection & variation-selector deduplication
    assert_eq!(pick_unique_agent_emoji("📧", "Gmail", "Mail", "Read emails", &[]), "📧");
    let dup = pick_unique_agent_emoji("📧", "Gmail 2", "Mail", "Backup mail", &["📧".to_string()]);
    assert_ne!(normalize_emoji_key(&dup), normalize_emoji_key("📧"));
    assert_eq!(pick_unique_agent_emoji("✉", "Mail", "", "", &["✉️".to_string()]), "📧");
    assert_eq!(pick_unique_agent_emoji("not-an-emoji", "Drive", "Storage", "Google Drive files", &[]), "📁");
}

#[test]
fn prompt_cache_ordering_and_sorted_tools() {
    let sys = build_runtime_system_prompt(
        Some("D:\\Repo"),
        "standard",
        "task",
        true,
        false,
        2,
        "- Code Critic (running)",
        "balanced",
        false,
        "Zeto",
        true,
        false,
        "[Chat Memory]\n- [user_profile] OS: Windows",
    );
    let rt_pos = sys.find("[Runtime Environment]").unwrap();
    let ws_pos = sys.find("[Workspace & Project Context]").unwrap();
    let mem_pos = sys.find("[Chat Memory]").unwrap();
    let agents_pos = sys.find("[Existing agents in this chat]").unwrap();
    assert!(rt_pos < ws_pos && ws_pos < mem_pos && mem_pos < agents_pos);
    assert!(sys[rt_pos..ws_pos].contains("Local Date:"));
    assert!(!sys.contains("Current Local Date/Time:"));
    assert!(!sys.to_lowercase().contains("episodic"));

    // Cross-turn prompt cache stability: identical inputs produce byte-identical system prompt.
    let sys2 = build_runtime_system_prompt(
        Some("D:\\Repo"),
        "standard",
        "task",
        true,
        false,
        2,
        "- Code Critic (running)",
        "balanced",
        false,
        "Zeto",
        true,
        false,
        "[Chat Memory]\n- [user_profile] OS: Windows",
    );
    assert_eq!(sys, sys2);

    // Ensure Groupie/MA prompt includes episodic guidance.
    let groupie_sys = build_runtime_system_prompt(
        Some("D:\\Repo"),
        "standard",
        "task",
        true,
        false,
        2,
        "",
        "balanced",
        false,
        "Zeto",
        true,
        true,
        "",
    );
    assert!(groupie_sys.contains("episodic"));

    // Ensure all 3 provider tool arrays are deterministically sorted by name.
    let g = gemini_tools_spec(true, false, true, false, true, false, true);
    let g_names: Vec<&str> = g[0]["functionDeclarations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["name"].as_str().unwrap())
        .collect();
    let mut g_sorted = g_names.clone();
    g_sorted.sort();
    assert_eq!(g_names, g_sorted);

    let o = openai_tools_spec(true, false, true, false, true, false, true);
    let o_names: Vec<&str> = o
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap())
        .collect();
    let mut o_sorted = o_names.clone();
    o_sorted.sort();
    assert_eq!(o_names, o_sorted);

    let a = anthropic_tools_spec(true, false, true, false, true, false, true);
    let a_names: Vec<&str> = a
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    let mut a_sorted = a_names.clone();
    a_sorted.sort();
    assert_eq!(a_names, a_sorted);

    // When allow_episodic == false, strip episodic from save_memory, update_memory, and search_memories.
    for tname in ["save_memory", "update_memory", "search_memories"] {
        let o_tool = o.as_array().unwrap().iter().find(|t| t["function"]["name"] == tname).unwrap();
        assert!(!o_tool.to_string().to_lowercase().contains("episodic"), "openai {tname} leaked episodic");
        let g_tool = g[0]["functionDeclarations"].as_array().unwrap().iter().find(|t| t["name"] == tname).unwrap();
        assert!(!g_tool.to_string().to_lowercase().contains("episodic"), "gemini {tname} leaked episodic");
        let a_tool = a.as_array().unwrap().iter().find(|t| t["name"] == tname).unwrap();
        assert!(!a_tool.to_string().to_lowercase().contains("episodic"), "anthropic {tname} leaked episodic");
    }
    let o_ep = openai_tools_spec(true, false, true, false, true, true, true);
    let save_ep = o_ep.as_array().unwrap().iter().find(|t| t["function"]["name"] == "save_memory").unwrap();
    assert_eq!(
        save_ep["function"]["parameters"]["properties"]["tier"]["enum"],
        json!(["user_profile", "preference", "episodic"])
    );
    let upd_ep = o_ep.as_array().unwrap().iter().find(|t| t["function"]["name"] == "update_memory").unwrap();
    assert_eq!(
        upd_ep["function"]["parameters"]["properties"]["tier"]["enum"],
        json!(["user_profile", "preference", "episodic"])
    );

    // Frozen primary toolset exposes toolbox + call_tool and hides nested schemas.
    let lean = openai_tools_spec(true, true, true, false, true, false, false);
    let lean_names: Vec<&str> = lean
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap())
        .collect();
    assert!(lean_names.contains(&"read_file"));
    assert!(lean_names.contains(&"use_skill"));
    assert!(lean_names.contains(&"search_memories"));
    assert!(lean_names.contains(&"save_memory"));
    assert!(lean_names.contains(&"update_memory"));
    assert!(lean_names.contains(&"toolbox"));
    assert!(lean_names.contains(&"call_tool"));
    assert!(!lean_names.contains(&"session_search"));
    assert!(!lean_names.contains(&"get_session_messages"));
    assert!(!lean_names.contains(&"org_get_status"));
    assert!(!lean_names.contains(&"org_propose_action"));
    assert!(!lean_names.contains(&"list_memories"));
    assert!(!lean_names.contains(&"delete_memory"));
    assert!(o_names.contains(&"session_search"));
    assert!(o_names.contains(&"get_session_messages"));
    assert!(o_names.contains(&"org_get_status"));
    assert!(o_names.contains(&"org_propose_action"));
    assert!(!is_assistant_tool_allowed("header"));
    assert!(!lean_names.contains(&"header"));
    assert!(!is_agent_chat_tool_allowed("search_memories"));
    assert!(!is_agent_chat_tool_allowed("get_session_messages"));
    assert!(is_assistant_tool_allowed("search_memories"));
    assert!(is_assistant_tool_allowed("get_session_messages"));
    // PA keeps stop_sub_agent primary while moving low-frequency management tools to toolbox.
    let ma_lean = openai_tools_spec(false, false, true, true, true, true, false);
    let ma_lean_names: Vec<&str> = ma_lean
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap())
        .collect();
    assert!(ma_lean_names.contains(&"stop_sub_agent"));
    assert!(ma_lean_names.contains(&"spawn_sub_agent"));
    assert!(!ma_lean_names.contains(&"delete_agent_chat"));
    assert!(!ma_lean_names.contains(&"set_assistant_voice"));
    assert!(!ma_lean_names.contains(&"session_search"));
    let sess_tool = o.as_array().unwrap().iter().find(|t| t["function"]["name"] == "session_search").unwrap();
    assert!(sess_tool["function"]["parameters"]["properties"]["offset"].is_object());
    let tb_tool = lean.as_array().unwrap().iter().find(|t| t["function"]["name"] == "toolbox").unwrap();
    let tb_desc = tb_tool["function"]["description"].as_str().unwrap();
    assert!(tb_desc.contains("session_search") && tb_desc.contains("org_get_status"));
    assert!(!lean_names.contains(&"browser_navigate"));
    assert!(!lean_names.contains(&"create_workflow"));
    assert!(!lean_names.contains(&"render_preview"));
    assert!(!lean_names.contains(&"apply_patch"));
    assert!(!lean_names.contains(&"pty_start"));
    assert!(!lean_names.contains(&"git_checkpoint"));
    for tool in [
        "apply_patch",
        "find_symbols",
        "goto_definition",
        "find_references",
        "lsp_diagnostics",
        "git_checkpoint",
        "git_list_checkpoints",
        "git_rewind",
        "pty_start",
        "pty_write",
        "pty_read",
        "pty_list",
        "pty_close",
    ] {
        assert!(o_names.contains(&tool), "missing {tool} in openai tools spec");
    }
    assert_eq!(tool_category("apply_patch"), "coding");
    assert_eq!(tool_category("git_rewind"), "coding");
    assert_eq!(tool_category("pty_start"), "terminal");
    assert!(!is_assistant_tool_allowed("apply_patch"));
    assert!(!is_assistant_tool_allowed("pty_start"));
    assert!(crate::permissions::check_tool("apply_patch", crate::permissions::PermissionLevel::Sandbox).is_err());
    assert!(crate::permissions::check_tool("git_rewind", crate::permissions::PermissionLevel::Sandbox).is_err());
    assert!(crate::permissions::check_tool("pty_start", crate::permissions::PermissionLevel::Sandbox).is_err());
    assert!(crate::permissions::check_tool("find_symbols", crate::permissions::PermissionLevel::Sandbox).is_ok());
    assert!(lean_names.len() < o_names.len());

    let mut full = sys.clone();
    full.push_str("\n\n[Memory Scope]\nIsolated.");
    move_volatile_agents_to_tail(&mut full);
    assert!(full.find("[Memory Scope]").unwrap() < full.rfind("[Existing agents in this chat]").unwrap());
    assert!(full.ends_with("- Code Critic (running)"));

    // Exact token-budget measurements (~4 chars/token)
    let measure = |label: &str, v: &Value| {
        let count = v.as_array().map(|a| a.len()).unwrap_or(0);
        let chars = v.to_string().len();
        println!("TOOLBOX_MEASURE {label}: tools={count} chars={chars} est_tokens={}", (chars + 3) / 4);
    };
    measure("full_flat", &openai_tools_spec(true, true, true, false, true, false, true));
    measure("regular_core_frozen", &lean);
    measure("ma_full_before", &openai_tools_spec(false, false, true, true, true, true, true));
    measure("ma_core_frozen", &openai_tools_spec(false, false, true, true, true, true, false));
    assert_eq!(
        short_desc("Click an element in the built-in browser by AXTree ref (e.g. 'e1'), CSS selector, or text."),
        "Click an element in the built-in browser by AXTree ref (e.g. 'e1'), CSS selector, or text."
    );
    assert_eq!(
        short_desc("Import an attached or local skill file (SKILL.md) and save it. Returns skill metadata."),
        "Import an attached or local skill file (SKILL.md) and save it"
    );
    measure("agent_chat_core_frozen", &openai_tools_spec(true, false, false, false, false, false, false));
}

#[test]
fn parallel_safe_tool_classifies_read_only_and_unwraps_call_tool() {
    assert!(is_parallel_safe_tool("web_search", &json!({ "query": "tokyo" })));
    assert!(is_parallel_safe_tool("read_file", &json!({ "path": "a.rs" })));
    assert!(is_parallel_safe_tool("call_tool", &json!({ "name": "browser_fetch", "args": { "url": "https://example.com" } })));
    assert!(is_parallel_safe_tool("call_tool", &json!({ "name": "find_symbols", "args": {} })));
    assert!(!is_parallel_safe_tool("write_file", &json!({ "path": "a.rs" })));
    assert!(!is_parallel_safe_tool("run_powershell", &json!({ "command": "dir" })));
    assert!(!is_parallel_safe_tool("capture_desktop_screenshot", &json!({})));
    assert!(!is_parallel_safe_tool("call_tool", &json!({ "name": "computer_action", "args": {} })));
    assert!(!is_parallel_safe_tool("call_tool", &json!({ "name": "capture_desktop_screenshot", "args": {} })));
}

#[test]
fn anthropic_cached_request_sets_three_ephemeral_breakpoints() {
    let sys = "Static instructions.\n\n[Existing agents in this chat]\n- Reviewer (idle)";
    let tools = json!([
        { "name": "a_tool", "description": "A", "input_schema": { "type": "object", "properties": {} } },
        { "name": "b_tool", "description": "B", "input_schema": { "type": "object", "properties": {} } }
    ]);
    let msgs = vec![
        json!({ "role": "user", "content": "Turn 1" }),
        json!({ "role": "assistant", "content": "Turn 1 reply" }),
        json!({ "role": "user", "content": "Turn 2" }),
    ];
    let req = build_anthropic_cached_request("test-model-1", 4096, true, sys, &msgs, Some(&tools));

    // Breakpoint 1: static system block cached, volatile sub-agents tail uncached
    let sys_arr = req["system"].as_array().unwrap();
    assert_eq!(sys_arr.len(), 2);
    assert_eq!(sys_arr[0]["cache_control"]["type"], json!("ephemeral"));
    assert!(sys_arr[1].get("cache_control").is_none());

    // Breakpoint 2: last message of previous turn (msgs[len - 2]) cached
    assert_eq!(req["messages"][1]["content"][0]["cache_control"]["type"], json!("ephemeral"));
    assert!(req["messages"][0].get("cache_control").is_none());
    assert!(req["messages"][2].get("cache_control").is_none());

    // Breakpoint 3: final tool cached
    let tools_arr = req["tools"].as_array().unwrap();
    assert!(tools_arr[0].get("cache_control").is_none());
    assert_eq!(tools_arr[1]["cache_control"]["type"], json!("ephemeral"));

    // Structured assistant message skips thinking blocks when placing cache_control
    let block_msgs = vec![
        json!({ "role": "user", "content": "Turn 1" }),
        json!({
            "role": "assistant",
            "content": [
                { "type": "text", "text": "Working" },
                { "type": "thinking", "thinking": "internal" }
            ]
        }),
        json!({ "role": "user", "content": "Turn 2" }),
    ];
    let req2 = build_anthropic_cached_request("test-model-1", 4096, true, "Static only", &block_msgs, Some(&tools));
    assert_eq!(req2["messages"][1]["content"][0]["cache_control"]["type"], json!("ephemeral"));
    assert!(req2["messages"][1]["content"][1].get("cache_control").is_none());
}

#[test]
fn task_reasoning_picks_effort_from_task_complexity() {
    let levels = vec!["low".to_string(), "medium".to_string(), "high".to_string()];
    assert_eq!(agent_spawn::pick_task_reasoning_effort("Quick weather lookup in Tokyo", &levels, "medium"), "low");
    assert_eq!(agent_spawn::pick_task_reasoning_effort("Deep security audit and refactor architecture", &levels, "medium"), "high");
    assert_eq!(agent_spawn::pick_task_reasoning_effort("Help organize my project folder", &levels, "medium"), "medium");
}

#[test]
fn strip_leading_timestamp_prefix_and_stream_filter() {
    assert_eq!(strip_leading_timestamp_prefix("[2026-12-28 16:58] Nice!"), "Nice!");
    assert_eq!(strip_leading_timestamp_prefix("[2026-12-28 16:58:05 JST] Hi"), "Hi");
    assert_eq!(strip_leading_timestamp_prefix("[16:58] Hello"), "Hello");
    assert_eq!(strip_leading_timestamp_prefix("[4:58 PM] Hey"), "Hey");
    assert_eq!(strip_leading_timestamp_prefix("[2026-12-28 16:58] [16:58] Double"), "Double");
    assert_eq!(strip_leading_timestamp_prefix("[Note] keep this"), "[Note] keep this");
    assert_eq!(strip_leading_timestamp_prefix("[1] first item"), "[1] first item");
    assert_eq!(strip_leading_timestamp_prefix("[docs](https://example.com)"), "[docs](https://example.com)");
    assert_eq!(strip_leading_timestamp_prefix("[2026-12-28] release log"), "[2026-12-28] release log");

    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let mut filter = TitleStreamFilter::new(false);
    let mut full = String::new();
    assert_eq!(filter.push("[2026-12-", &tx, &mut full), None);
    assert_eq!(filter.push("28 16:58]", &tx, &mut full), None);
    assert_eq!(filter.push(" Nice!", &tx, &mut full).as_deref(), Some("Nice!"));
    let _ = filter.finish(&mut full);
    assert_eq!(full, "Nice!");

    let mut filter2 = TitleStreamFilter::new(false);
    let mut full2 = String::new();
    let _ = filter2.push("[Note] hi", &tx, &mut full2);
    let _ = filter2.finish(&mut full2);
    assert_eq!(full2, "[Note] hi");
}

#[test]
fn vision_metadata_and_error_classification_without_hardcoding() {
    // 1. Metadata extraction across provider schemas
    assert_eq!(
        LlmService::vision_support_from_metadata(&json!({ "input_modalities": ["text", "image"] })),
        Some(true)
    );
    assert_eq!(
        LlmService::vision_support_from_metadata(&json!({ "architecture": { "input_modalities": ["text"] } })),
        Some(false)
    );
    assert_eq!(
        LlmService::vision_support_from_metadata(&json!({ "architecture": { "modality": "text+image->text" } })),
        Some(true)
    );
    assert_eq!(
        LlmService::vision_support_from_metadata(&json!({ "architecture": { "modality": "text->text" } })),
        Some(false)
    );
    assert_eq!(
        LlmService::vision_support_from_metadata(&json!({ "capabilities": ["completion", "vision"] })),
        Some(true)
    );
    assert_eq!(
        LlmService::vision_support_from_metadata(&json!({ "capabilities": { "vision": false } })),
        Some(false)
    );
    assert_eq!(LlmService::vision_support_from_metadata(&json!({})), None);

    // 2. HTTP error normalization produces VISION_NOT_SUPPORTED only when images were sent
    let err = classify_vision_error(
        "some-text-model",
        400,
        "Invalid content type: image_url is only supported by vision models",
        true,
    )
    .expect("should classify as vision error");
    assert!(err.starts_with(VISION_NOT_SUPPORTED_CODE));
    assert!(err.contains("some-text-model"));

    let err_ollama = classify_vision_error(
        "local-model",
        400,
        "missing vision projector (mmproj)",
        true,
    )
    .expect("should classify mmproj error");
    assert!(err_ollama.starts_with(VISION_NOT_SUPPORTED_CODE));

    assert_eq!(
        classify_vision_error("some-text-model", 400, "image_url not supported", false),
        None
    );
    assert_eq!(
        classify_vision_error("some-text-model", 400, "expected string for tool_name", true),
        None
    );
    assert_eq!(
        classify_vision_error("some-text-model", 500, "internal image server error", true),
        None
    );
}

#[test]
fn model_guide_urls_and_org_prompt_reference_guide() {
    assert!(super::providers::MODEL_GUIDE_URL.starts_with("https://github.com/zetbros/zeto/blob/main/docs/MODELS.md"));
    assert!(super::providers::MODEL_GUIDE_RAW_URL.starts_with("https://raw.githubusercontent.com/zetbros/zeto/main/docs/MODELS.md"));
    let ceo = build_org_system_prompt("You are the CEO.", OrgRoleKind::Ceo, true, None, "standard", "");
    assert!(ceo.contains("modelGuideUrl"));
    let mgr = build_org_system_prompt("You are a Manager.", OrgRoleKind::Manager, false, None, "standard", "");
    assert!(mgr.contains("modelGuideUrl"));
    let worker = build_org_system_prompt("You are a Worker.", OrgRoleKind::Member, false, None, "standard", "");
    assert!(!worker.contains("modelGuideUrl"));
}
