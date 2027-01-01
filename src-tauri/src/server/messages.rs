use super::memory_fmt::{
    build_plan_retry_prompt, build_task_continuation_prompt, collect_prior_sub_agents,
    ensure_active_goal_record, format_memories_list_block, format_work_items_block,
    has_draft_plan_for_chat, list_open_chat_tasks, merge_sub_agents_into_messages,
    parse_chat_memory_sharing, preserve_mid_turn_alerts, push_loop_note_step,
    report_direct_agent_message_to_ma, round_made_tool_progress, sanitize_memory_sharing,
    schedule_slash_hint, spawn_auto_memory_task, wrap_goal_continuation_prompt, wrap_goal_prompt,
    wrap_plan_prompt, ActiveTurnGuard, DEFAULT_TASK_MAX_ITERS,
};
use super::{err_json, ok_json, AppState};
use crate::db::{now_date_label, now_local_stamp, now_time_label, ZetoDb};
use crate::permissions::PermissionLevel;
use crate::{hooks, skills, workflows};
use axum::extract::{Path as AxPath, State};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::Json;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::convert::Infallible;
use tokio_stream::wrappers::UnboundedReceiverStream;

pub(super) async fn send_chat_message(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    crate::learn_mode::record_activity();
    let Some(mut chat) = st.db.get_chat(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Chat not found.");
    };
    st.db.refresh_unsent_chat_seed(&mut chat, body.get("memorySharing"), true);
    let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let attachments = body.get("attachments").cloned().unwrap_or_else(|| json!([]));
    if text.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY", "Message text cannot be empty.");
    }

    let model_id = chat
        .get("modelId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let ws = chat.get("workspacePath").and_then(|v| v.as_str()).map(|s| s.to_string());
    let perm = body
        .get("permissionLevel")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| chat.get("permissionLevel").and_then(|v| v.as_str()))
        .map(|s| PermissionLevel::parse(s).as_str().to_string())
        .unwrap_or_else(|| "standard".to_string());
    let mode = body
        .get("mode")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| chat.get("mode").and_then(|v| v.as_str()))
        .unwrap_or("task")
        .to_string();
    let max_sub_agents = body
        .get("maxSubAgents")
        .and_then(|v| v.as_u64())
        .or_else(|| chat.get("maxSubAgents").and_then(|v| v.as_u64()))
        .unwrap_or(0)
        .min(12) as usize;
    let compact_size_tokens = if super::org_governance::is_org_chat_record(&chat) {
        body.get("compactSizeTokens")
            .and_then(|v| v.as_u64())
            .unwrap_or_else(|| super::org_settings::load_org_settings(&st.db).compact_size_tokens)
            .clamp(64_000, 1_000_000)
    } else {
        body.get("compactSizeTokens")
            .and_then(|v| v.as_u64())
            .or_else(|| chat.get("compactSizeTokens").and_then(|v| v.as_u64()))
            .unwrap_or(450_000)
            .clamp(16_000, 2_000_000)
    };
    let agent_character = body
        .get("agentCharacter")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| chat.get("agentCharacter").and_then(|v| v.as_str()))
        .unwrap_or("balanced")
        .trim()
        .to_lowercase();
    let custom_system_prompt = body
        .get("systemPrompt")
        .and_then(|v| v.as_str())
        .map(ToString::to_string)
        .or_else(|| {
            chat.get("systemPrompt")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
        })
        .unwrap_or_default();
    let is_agent_chat = id.starts_with("agent-")
        || chat
            .get("isAgentChat")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
    if super::org_governance::is_non_ceo_org_chat(&id, &chat) { return err_json(StatusCode::FORBIDDEN, "ORG_DIRECT_CHAT_FORBIDDEN", "Direct chat is restricted to the CEO."); }
    let max_sub_agents = if is_agent_chat { 0 } else { max_sub_agents };
    if let Some(cm) = chat.as_object_mut() {
        cm.insert("permissionLevel".into(), json!(perm));
        cm.insert("mode".into(), json!(mode));
        cm.insert("maxSubAgents".into(), json!(max_sub_agents));
        cm.insert("compactSizeTokens".into(), json!(compact_size_tokens));
        cm.insert("agentCharacter".into(), json!(agent_character));
        if body.get("systemPrompt").and_then(|v| v.as_str()).is_some() {
            cm.insert("systemPrompt".into(), json!(custom_system_prompt));
        }
        let in_groupie = cm
            .get("groupieId")
            .and_then(|v| v.as_str())
            .map(|s| !s.is_empty())
            .unwrap_or(false);
        let isolated_grp = cm
            .get("groupieId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .and_then(|gid| st.db.get_groupie(gid).ok().flatten())
            .and_then(|g| g.get("memoryType").and_then(|v| v.as_str()).map(|s| s == "individual"))
            .unwrap_or(false);
        if is_agent_chat {
            cm.insert("maxSubAgents".into(), json!(0));
            cm.insert(
                "memorySharing".into(),
                json!({ "profile": false, "preference": false, "episodic": false }),
            );
        } else if let Some(ms) = body.get("memorySharing").and_then(|v| v.as_object()) {
            cm.insert(
                "memorySharing".into(),
                sanitize_memory_sharing(in_groupie, false, isolated_grp, Some(ms)),
            );
        }
    }

    if is_agent_chat {
        report_direct_agent_message_to_ma(&st, &chat, &id, &model_id, &text, false);
    }

    let mut messages = chat
        .get("messages")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let user_msg = json!({
        "id": format!("msg-u-{}", uuid::Uuid::new_v4().simple()),
        "role": "user",
        "text": text,
        "attachments": attachments,
        "timestamp": now_time_label(),
        "sentAt": now_local_stamp()
    });
    messages.push(user_msg);

    let turn = st
        .llm
        .run_turn(&model_id, "", &messages[..messages.len().saturating_sub(1)], &text, ws.as_deref(), &perm)
        .await
        .unwrap_or_else(|e| json!({ "reply": format!("Error: {e}"), "modelUsed": model_id, "live": false }));

    let ai_msg = json!({
        "id": format!("msg-a-{}", uuid::Uuid::new_v4().simple()),
        "role": "assistant",
        "text": turn.get("reply").and_then(|v| v.as_str()).unwrap_or(""),
        "modelId": model_id,
        "timestamp": now_time_label(),
        "sentAt": now_local_stamp(),
        "artifacts": turn.get("artifacts").cloned().unwrap_or_else(|| json!([]))
    });
    messages.push(ai_msg);

    if let Some(cm) = chat.as_object_mut() {
        let cur_title = cm.get("title").and_then(|v| v.as_str()).unwrap_or("");
        if ZetoDb::is_default_chat_title(cur_title) {
            let derived: String = text.split_whitespace().take(6).collect::<Vec<_>>().join(" ");
            if !derived.is_empty() {
                cm.insert("title".into(), json!(derived));
            }
        }
        cm.insert("messages".into(), json!(messages));
        cm.insert("lastUsedAt".into(), json!(format!("{} · {}", now_date_label(), now_time_label())));
        cm.insert("status".into(), json!("idle"));
    }

    match st.db.upsert_chat(&chat) {
        Ok(saved) => ok_json(json!({ "ok": true, "chat": saved, "turn": turn })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn send_chat_message_stream(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    crate::learn_mode::record_activity();
    let Some(mut chat) = st.db.get_chat(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Chat not found.");
    };
    st.db.refresh_unsent_chat_seed(&mut chat, body.get("memorySharing"), true);
    let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let attachments = body.get("attachments").cloned().unwrap_or_else(|| json!([]));
    if text.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY", "Message text cannot be empty.");
    }

    let is_agent_chat = id.starts_with("agent-")
        || chat
            .get("isAgentChat")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
    if super::org_governance::is_non_ceo_org_chat(&id, &chat) { return err_json(StatusCode::FORBIDDEN, "ORG_DIRECT_CHAT_FORBIDDEN", "Direct chat is restricted to the CEO."); }
    // For MA agents, model, reasoning, permission, and mode are fixed by the Main Assistant.
    let model_id = if is_agent_chat {
        chat.get("modelId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| body.get("modelId").and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_string()
    } else {
        body.get("modelId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| chat.get("modelId").and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_string()
    };
    let reasoning_effort = if is_agent_chat {
        chat.get("reasoningEffort")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| body.get("reasoningEffort").and_then(|v| v.as_str()))
            .map(|s| s.to_string())
    } else {
        body.get("reasoningEffort")
            .and_then(|v| v.as_str())
            .or_else(|| chat.get("reasoningEffort").and_then(|v| v.as_str()))
            .map(|s| s.to_string())
    };
    let ws = chat.get("workspacePath").and_then(|v| v.as_str()).map(|s| s.to_string());
    let perm = if is_agent_chat {
        chat.get("permissionLevel")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| body.get("permissionLevel").and_then(|v| v.as_str()))
            .map(|s| PermissionLevel::parse(s).as_str().to_string())
            .unwrap_or_else(|| "sandbox".to_string())
    } else {
        body.get("permissionLevel")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| chat.get("permissionLevel").and_then(|v| v.as_str()))
            .map(|s| PermissionLevel::parse(s).as_str().to_string())
            .unwrap_or_else(|| "standard".to_string())
    };
    let mode = if is_agent_chat {
        chat.get("mode")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("task")
            .to_string()
    } else {
        body.get("mode")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| chat.get("mode").and_then(|v| v.as_str()))
            .unwrap_or("task")
            .to_string()
    };
    let groupie_id = chat
        .get("groupieId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let max_sub_agents = body
        .get("maxSubAgents")
        .and_then(|v| v.as_u64())
        .or_else(|| chat.get("maxSubAgents").and_then(|v| v.as_u64()))
        .unwrap_or(0)
        .min(12) as usize;
    let compact_size_tokens = if super::org_governance::is_org_chat_record(&chat) {
        body.get("compactSizeTokens")
            .and_then(|v| v.as_u64())
            .unwrap_or_else(|| super::org_settings::load_org_settings(&st.db).compact_size_tokens)
            .clamp(64_000, 1_000_000)
    } else {
        body.get("compactSizeTokens")
            .and_then(|v| v.as_u64())
            .or_else(|| chat.get("compactSizeTokens").and_then(|v| v.as_u64()))
            .unwrap_or(450_000)
            .clamp(16_000, 2_000_000)
    };
    let agent_character = body
        .get("agentCharacter")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| chat.get("agentCharacter").and_then(|v| v.as_str()))
        .unwrap_or("balanced")
        .trim()
        .to_lowercase();
    let custom_system_prompt = body
        .get("systemPrompt")
        .and_then(|v| v.as_str())
        .map(ToString::to_string)
        .or_else(|| {
            chat.get("systemPrompt")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
        })
        .unwrap_or_default();
    let max_sub_agents = if is_agent_chat { 0 } else { max_sub_agents };
    let groupie_record = groupie_id
        .as_deref()
        .and_then(|gid| st.db.get_groupie(gid).ok().flatten());
    let in_groupie = groupie_id.is_some();
    let isolated_groupie_memory = groupie_record
        .as_ref()
        .and_then(|g| g.get("memoryType").and_then(|v| v.as_str()))
        == Some("individual");
    if let Some(cm) = chat.as_object_mut() {
        cm.insert("permissionLevel".into(), json!(perm));
        cm.insert("mode".into(), json!(mode));
        cm.insert("maxSubAgents".into(), json!(max_sub_agents));
        cm.insert("compactSizeTokens".into(), json!(compact_size_tokens));
        cm.insert("agentCharacter".into(), json!(agent_character));
        if body.get("systemPrompt").and_then(|v| v.as_str()).is_some() {
            cm.insert("systemPrompt".into(), json!(custom_system_prompt));
        }
        if is_agent_chat {
            cm.insert("maxSubAgents".into(), json!(0));
            cm.insert(
                "memorySharing".into(),
                json!({ "profile": false, "preference": false, "episodic": false }),
            );
        } else if let Some(ms) = body.get("memorySharing").and_then(|v| v.as_object()) {
            cm.insert(
                "memorySharing".into(),
                sanitize_memory_sharing(in_groupie, false, isolated_groupie_memory, Some(ms)),
            );
        }
    }
    let _ = st.db.upsert_chat(&chat);

    let mut messages = chat
        .get("messages")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let ephemeral_input = body
        .get("ephemeralInput")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if is_agent_chat && !ephemeral_input {
        report_direct_agent_message_to_ma(&st, &chat, &id, &model_id, &text, false);
    }
    let history_snapshot = messages.clone();
    let edited = body
        .get("edited")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !ephemeral_input {
        let mut user_msg = json!({
            "id": format!("msg-u-{}", uuid::Uuid::new_v4().simple()),
            "role": "user",
            "text": text,
            "attachments": attachments,
            "timestamp": now_time_label(),
            "sentAt": now_local_stamp()
        });
        if edited {
            if let Some(um) = user_msg.as_object_mut() {
                um.insert("edited".into(), json!(true));
            }
        }
        messages.push(user_msg);
    }

    let mut context_parts: Vec<String> = Vec::new();
    if !custom_system_prompt.trim().is_empty() {
        context_parts.push(format!(
            "[User Custom System Prompt]\n{}",
            custom_system_prompt.trim()
        ));
    }
    let (share_profile, share_pref, share_episodic) =
        parse_chat_memory_sharing(&chat, body.get("memorySharing"), isolated_groupie_memory);
    if let Some(ref grp) = groupie_record {
        let gname = grp.get("name").and_then(|v| v.as_str()).unwrap_or("");
        if !gname.is_empty() {
            context_parts.push(format!("Project (Groupie): {gname}"));
        }
        if let Some(inst) = grp.get("agentInstructions").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
            context_parts.push(format!("Project Instructions:\n{inst}"));
        }
        if let Some(files) = grp.get("sourceFiles").and_then(|v| v.as_array()) {
            let flines: Vec<String> = files.iter().filter_map(|f| {
                f.get("path").and_then(|v| v.as_str()).map(|p| {
                    if std::path::Path::new(p).is_file() { format!("- {p}") }
                    else { format!("- {p} (missing on disk — re-upload in Groupie settings)") }
                })
            }).collect();
            if !flines.is_empty() {
                context_parts.push(format!("Project Source Files:\n{}", flines.join("\n")));
            }
        }
    }
    if !is_agent_chat {
        // Every non-MA chat reads its prompt [Chat Memory] strictly from its session-frozen
        // `promptMemoriesSnapshot` so mid-chat saves/updates do NOT bust the LLM prefix cache.
        // Live `chat.memories` and `list_memories` always reflect the latest edits immediately.
        let chat_mems = st
            .db
            .get_chat_prompt_memory_snapshot(
                &id,
                share_profile,
                share_pref,
                groupie_id.as_deref(),
                share_episodic,
            )
            .unwrap_or_default();
        let label = if in_groupie {
            if isolated_groupie_memory {
                "Chat Memory (isolated to this chat — never modifies global shared memory)"
            } else {
                "Chat Memory (started from shared snapshot; updates apply only to this chat)"
            }
        } else if share_profile || share_pref {
            "Chat Memory (started from shared snapshot; updates apply only to this chat)"
        } else {
            "Chat Memory (private to this chat)"
        };
        if let Some(mem_block) = format_memories_list_block(
            label,
            &chat_mems,
            share_profile,
            share_pref,
            in_groupie && share_episodic,
        ) {
            context_parts.push(mem_block);
        }
        if let Some(snap_block) = crate::skill_memory::format_chat_snapshot_block(
            &st.db.data_dir,
            &id,
            &text,
            ws.as_deref(),
        ) {
            context_parts.push(snap_block);
        }
    }
    // Volatile tail blocks placed strictly AFTER all session-stable blocks for max prefix-cache hits.
    if let Some(canvas) = body.get("canvas").and_then(|v| v.as_object()) {
        let c_title = canvas.get("title").and_then(|v| v.as_str()).unwrap_or("Canvas");
        let c_content = canvas.get("content").and_then(|v| v.as_str()).unwrap_or("");
        if !c_content.trim().is_empty() {
            let trimmed: String = c_content.chars().take(16_000).collect();
            context_parts.push(format!(
                "[Active Canvas Document (live user-edited content)]\nTitle: {c_title}\n```markdown\n{trimmed}\n```\nYou CAN see the user's latest live edits in the Canvas above directly — refer to them accurately when asked."
            ));
        }
    }
    if let Some(runs_block) = st.llm.active_runs_summary_for_chat(&id) {
        context_parts.push(runs_block);
    }
    let mcp_active_keys = crate::mcp_pool::try_active_keys();
    if let Some(mcp_block) = skills::format_mcp_status_block(&st.db, &mcp_active_keys) {
        context_parts.push(mcp_block);
    }
    if let Some(work_block) = format_work_items_block(&st.db) {
        context_parts.push(work_block);
    }
    if let Some(hint) = schedule_slash_hint(&text) {
        context_parts.push(hint.to_string());
    }
    let extra_system = context_parts.join("\n\n");

    let needs_title = ZetoDb::is_default_chat_title(chat.get("title").and_then(|v| v.as_str()).unwrap_or(""));

    let attachments_vec = attachments.as_array().cloned().unwrap_or_default();
    let (prior_sub_agents, prior_sub_agent_ids) = collect_prior_sub_agents(&messages);

    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<(String, Value)>();
    let turn_started_at_ms = chrono::Utc::now().timestamp_millis();
    let active_goal_record = if !is_agent_chat && mode.eq_ignore_ascii_case("goal") {
        let saved = ensure_active_goal_record(&st.db, &id, groupie_id.as_deref(), &text);
        if let Some(ref g) = saved {
            let g_max = g.get("maxIterations").and_then(|v| v.as_u64()).unwrap_or(12).clamp(1, 30);
            let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "goals", "item": g }));
            let _ = tx.send((
                "step".to_string(),
                json!({
                    "id": format!("step-goal-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Goal started: {}", g["title"].as_str().unwrap_or("Chat goal")),
                    "detail": format!("Autonomous loop active (round 1/{g_max})"),
                    "sync": "goals",
                    "duration": "0ms"
                }),
            ));
        }
        saved
    } else {
        None
    };
    st.llm.begin_active_turn_with_config(
        &id,
        &text,
        max_sub_agents,
        compact_size_tokens,
        &agent_character,
        prior_sub_agents,
    );

    tokio::spawn(async move {
        let mut turn_guard = ActiveTurnGuard {
            llm: st.llm.clone(),
            db: st.db.clone(),
            events_tx: st.events_tx.clone(),
            workspace: ws.clone(),
            chat_id: id.clone(),
            finished: false,
        };
        crate::shadow_vault::ensure_turn_vault(&st.db, &ws, is_agent_chat).await;

        let active_goal_id = active_goal_record
            .as_ref()
            .and_then(|g| g.get("id").and_then(|v| v.as_str()))
            .map(ToString::to_string);
        let goal_title_str = active_goal_record
            .as_ref()
            .and_then(|g| g.get("title").and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_string();
        let goal_max_iters = active_goal_record
            .as_ref()
            .and_then(|g| g.get("maxIterations").and_then(|v| v.as_u64()))
            .unwrap_or(12)
            .clamp(1, 30);

        let mut loop_history = history_snapshot;
        let mut cur_prompt = if let Some(ref gid) = active_goal_id {
            wrap_goal_prompt(gid, goal_max_iters, &text)
        } else if !is_agent_chat && mode.eq_ignore_ascii_case("plan") {
            wrap_plan_prompt(&text)
        } else {
            text.clone()
        };
        let mut cur_attachments = attachments_vec;
        let mut cur_needs_title = needs_title;
        let mut goal_round: u64 = 1;
        let mut task_round: u64 = 1;
        let mut plan_round: u64 = 1;
        let mut consecutive_no_tool: u64 = 0;
        let mut goal_completed = false;

        let mut acc_reply = String::new();
        let mut acc_thinking = String::new();
        let mut acc_steps: Vec<Value> = Vec::new();
        let mut acc_used_model = model_id.clone();
        let mut acc_title: Option<String> = None;
        let mut acc_think_ms: u64 = 0;
        let mut acc_ans_ms: u64 = 0;
        let mut acc_think_tok: u64 = 0;
        let mut acc_ans_tok: u64 = 0;
        let mut loop_err: Option<String> = None;
        let mut interrupted = false;

        loop {
            let round_res = st
                .llm
                .run_turn_stream(
                    &id,
                    groupie_id.as_deref(),
                    &model_id,
                    reasoning_effort.as_deref(),
                    &extra_system,
                    &loop_history,
                    &cur_prompt,
                    &cur_attachments,
                    ws.as_deref(),
                    &perm,
                    &mode,
                    cur_needs_title,
                    tx.clone(),
                )
                .await;

            match round_res {
                Ok((r_reply, r_thinking, r_used_model, r_steps, r_title, r_metrics)) => {
                    cur_needs_title = false;
                    cur_attachments = Vec::new();
                    if acc_title.is_none() && r_title.is_some() {
                        acc_title = r_title;
                    }
                    acc_used_model = r_used_model;
                    if !r_reply.trim().is_empty() {
                        if !acc_reply.is_empty() {
                            acc_reply.push_str("\n\n");
                        }
                        acc_reply.push_str(r_reply.trim());
                    }
                    if !r_thinking.trim().is_empty() {
                        if !acc_thinking.is_empty() {
                            acc_thinking.push_str("\n\n---\n\n");
                        }
                        acc_thinking.push_str(r_thinking.trim());
                    }
                    acc_think_ms += r_metrics.thinking_duration_ms;
                    acc_ans_ms += r_metrics.answer_duration_ms;
                    acc_think_tok += r_metrics.thinking_tokens;
                    acc_ans_tok += r_metrics.answer_tokens;
                    let round_had_tools = round_made_tool_progress(&r_steps);
                    acc_steps.extend(r_steps);
                    if r_metrics.interrupted {
                        interrupted = true;
                        break;
                    }

                    if let Some(ref gid) = active_goal_id {
                        let Some(mut cur_goal) = st.db.get_goal(gid).ok().flatten() else {
                            break;
                        };
                        let g_status = cur_goal
                            .get("status")
                            .and_then(|v| v.as_str())
                            .unwrap_or("active")
                            .to_ascii_lowercase();
                        if g_status == "completed" {
                            goal_completed = true;
                            break;
                        }
                        let mode_still_goal = st
                            .db
                            .get_chat(&id)
                            .ok()
                            .flatten()
                            .and_then(|c| c.get("mode").and_then(|v| v.as_str()).map(|s| s.eq_ignore_ascii_case("goal")))
                            .unwrap_or(true);
                        if g_status != "active"
                            || !mode_still_goal
                            || tx.is_closed()
                            || st.llm.has_pending_final_question(&id)
                            || crate::tool_cache::is_emergency_paused()
                        {
                            break;
                        }
                        if round_had_tools {
                            consecutive_no_tool = 0;
                        } else {
                            consecutive_no_tool += 1;
                        }
                        if consecutive_no_tool >= 2 || goal_round >= goal_max_iters {
                            let pause_reason = if goal_round >= goal_max_iters {
                                format!("Reached max autonomous rounds ({goal_max_iters}/{goal_max_iters}).")
                            } else {
                                "Paused after 2 consecutive rounds without tool progress.".to_string()
                            };
                            if let Some(gm) = cur_goal.as_object_mut() {
                                gm.insert("status".into(), json!("paused"));
                                gm.insert("verificationNote".into(), json!(pause_reason));
                            }
                            let _ = st.db.upsert_goal(&cur_goal);
                            let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "goals", "item": cur_goal }));
                            if !acc_reply.is_empty() {
                                acc_reply.push_str("\n\n");
                            }
                            acc_reply.push_str(&format!("*Goal paused automatically: {pause_reason}*"));
                            break;
                        }

                        goal_round += 1;
                        if let Some(gm) = cur_goal.as_object_mut() {
                            gm.insert("iteration".into(), json!(goal_round));
                        }
                        let _ = st.db.upsert_goal(&cur_goal);
                        let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "goals", "item": cur_goal }));
                        push_loop_note_step(&r_reply, &tx, &mut acc_steps, &mut acc_reply);
                        let cont_step = json!({
                            "id": format!("step-goal-r{goal_round}-{}", uuid::Uuid::new_v4().simple()),
                            "kind": "tool",
                            "label": format!("Goal round {goal_round}/{goal_max_iters}"),
                            "detail": format!("Continuing \"{goal_title_str}\""),
                            "sync": "goals",
                            "duration": "0ms"
                        });
                        let _ = tx.send(("step".to_string(), cont_step.clone()));
                        acc_steps.push(cont_step);

                        let hist_user = if goal_round == 2 { text.clone() } else { format!("[Goal round {} continued]", goal_round - 1) };
                        loop_history.push(json!({ "role": "user", "text": hist_user, "sentAt": now_local_stamp() }));
                        if !r_reply.trim().is_empty() {
                            loop_history.push(json!({ "role": "assistant", "text": r_reply.trim(), "sentAt": now_local_stamp() }));
                        }
                        let (_, tasks_block) = list_open_chat_tasks(&st.db, &id);
                        cur_prompt = wrap_goal_continuation_prompt(gid, goal_round, goal_max_iters, &text, &tasks_block);
                    } else if !is_agent_chat && mode.eq_ignore_ascii_case("task") {
                        if tx.is_closed() || st.llm.has_pending_final_question(&id) || crate::tool_cache::is_emergency_paused() {
                            break;
                        }
                        let (actionable_count, tasks_block) = list_open_chat_tasks(&st.db, &id);
                        if actionable_count == 0 || (task_round == 1 && !round_had_tools) {
                            break;
                        }
                        if round_had_tools {
                            consecutive_no_tool = 0;
                        } else {
                            consecutive_no_tool += 1;
                        }
                        if consecutive_no_tool >= 2 || task_round >= DEFAULT_TASK_MAX_ITERS {
                            let stop_reason = if task_round >= DEFAULT_TASK_MAX_ITERS {
                                format!("Reached max task rounds ({DEFAULT_TASK_MAX_ITERS}/{DEFAULT_TASK_MAX_ITERS}).")
                            } else {
                                "Stopped after 2 consecutive rounds without tool progress.".to_string()
                            };
                            if !acc_reply.is_empty() {
                                acc_reply.push_str("\n\n");
                            }
                            acc_reply.push_str(&format!("*Task loop stopped: {stop_reason}*"));
                            break;
                        }

                        task_round += 1;
                        let _ = st.events_tx.send(json!({ "type": "work_sync", "sync": "tasks" }));
                        push_loop_note_step(&r_reply, &tx, &mut acc_steps, &mut acc_reply);
                        let cont_step = json!({
                            "id": format!("step-task-r{task_round}-{}", uuid::Uuid::new_v4().simple()),
                            "kind": "tool",
                            "label": format!("Task round {task_round}/{DEFAULT_TASK_MAX_ITERS}"),
                            "detail": format!("{actionable_count} open task{} remaining", if actionable_count == 1 { "" } else { "s" }),
                            "sync": "tasks",
                            "duration": "0ms"
                        });
                        let _ = tx.send(("step".to_string(), cont_step.clone()));
                        acc_steps.push(cont_step);

                        let hist_user = if task_round == 2 { text.clone() } else { format!("[Task round {} continued]", task_round - 1) };
                        loop_history.push(json!({ "role": "user", "text": hist_user, "sentAt": now_local_stamp() }));
                        if !r_reply.trim().is_empty() {
                            loop_history.push(json!({ "role": "assistant", "text": r_reply.trim(), "sentAt": now_local_stamp() }));
                        }
                        cur_prompt = build_task_continuation_prompt(task_round, DEFAULT_TASK_MAX_ITERS, &text, &tasks_block);
                    } else if !is_agent_chat && mode.eq_ignore_ascii_case("plan") {
                        if plan_round >= 2
                            || tx.is_closed()
                            || st.llm.has_pending_final_question(&id)
                            || has_draft_plan_for_chat(&st.db, &id)
                        {
                            break;
                        }
                        plan_round += 1;
                        push_loop_note_step(&r_reply, &tx, &mut acc_steps, &mut acc_reply);
                        let cont_step = json!({
                            "id": format!("step-plan-r{plan_round}-{}", uuid::Uuid::new_v4().simple()),
                            "kind": "tool",
                            "label": "Draft plan missing — requesting save",
                            "detail": "Plan mode requires a draft plan before approval",
                            "sync": "plans",
                            "duration": "0ms"
                        });
                        let _ = tx.send(("step".to_string(), cont_step.clone()));
                        acc_steps.push(cont_step);
                        loop_history.push(json!({ "role": "user", "text": cur_prompt, "sentAt": now_local_stamp() }));
                        if !r_reply.trim().is_empty() {
                            loop_history.push(json!({ "role": "assistant", "text": r_reply.trim(), "sentAt": now_local_stamp() }));
                        }
                        cur_prompt = build_plan_retry_prompt(&text);
                    } else {
                        break;
                    }
                }
                Err(e) => {
                    loop_err = Some(e);
                    break;
                }
            }
        }

        let metrics = crate::llm::StreamMetrics {
            thinking_duration_ms: acc_think_ms,
            answer_duration_ms: acc_ans_ms,
            thinking_tokens: acc_think_tok,
            answer_tokens: acc_ans_tok,
            interrupted,
        };
        let outcome = match loop_err {
            Some(e) if acc_reply.is_empty() && acc_steps.is_empty() => Err(e),
            err => {
                if let Some(e) = err {
                    if !acc_reply.is_empty() {
                        acc_reply.push_str("\n\n");
                    }
                    let loop_label = if active_goal_id.is_some() { "Goal" } else { "Task" };
                    acc_reply.push_str(&format!("*{loop_label} round interrupted: {e}*"));
                }
                Ok((acc_reply, acc_thinking, acc_used_model, acc_steps, acc_title, metrics))
            }
        };

        match outcome {
            Ok((reply, thinking, used_model, steps, generated_title, metrics)) => {
                if let Ok(Some(latest)) = st.db.get_chat(&id) {
                    if let (Some(cm), Some(m)) = (chat.as_object_mut(), latest.get("mode").cloned()) {
                        cm.insert("mode".into(), m);
                    }
                    if let (Some(cm), Some(p)) = (chat.as_object_mut(), latest.get("permissionLevel").cloned()) {
                        cm.insert("permissionLevel".into(), p);
                    }
                    for key in [
                        "maxSubAgents",
                        "compactSizeTokens",
                        "agentCharacter",
                        "systemPrompt",
                        "memorySharing",
                    ] {
                        if let (Some(cm), Some(val)) = (chat.as_object_mut(), latest.get(key).cloned()) {
                            cm.insert(key.into(), val);
                        }
                    }
                    preserve_mid_turn_alerts(&mut messages, &latest);
                }
                if goal_completed {
                    if let Some(cm) = chat.as_object_mut() {
                        if cm.get("mode").and_then(|v| v.as_str()).map(|s| s.eq_ignore_ascii_case("goal")).unwrap_or(false) {
                            cm.insert("mode".into(), json!("task"));
                        }
                    }
                }
                let pending_compaction = st.llm.take_pending_compaction(&id);
                let saved = st.llm.finish_active_turn_with(&id, |btw_entries, user_questions, sub_agents, _| {
                    let mut ai_msg = json!({
                        "id": format!("msg-a-{}", uuid::Uuid::new_v4().simple()),
                        "role": "assistant",
                        "text": reply,
                        "thoughtSummary": if thinking.trim().is_empty() { Value::Null } else { json!(thinking) },
                        "thinkingDurationMs": metrics.thinking_duration_ms,
                        "answerDurationMs": metrics.answer_duration_ms,
                        "turnStartedAtMs": turn_started_at_ms,
                        "thinkingTokens": metrics.thinking_tokens,
                        "answerTokens": metrics.answer_tokens,
                        "steps": if steps.is_empty() { Value::Null } else { json!(steps) },
                        "modelId": used_model,
                        "timestamp": now_time_label(),
                        "sentAt": now_local_stamp()
                    });
                    if !btw_entries.is_empty() {
                        if let Some(am) = ai_msg.as_object_mut() {
                            am.insert("btwEntries".into(), json!(btw_entries));
                        }
                    }
                    if !user_questions.is_empty() {
                        if let Some(am) = ai_msg.as_object_mut() {
                            am.insert("userQuestions".into(), json!(user_questions));
                        }
                    }
                    merge_sub_agents_into_messages(
                        &mut messages,
                        &mut ai_msg,
                        sub_agents,
                        &prior_sub_agent_ids,
                    );
                    let had_compaction = if let Some((insert_idx, marker)) = pending_compaction {
                        let pos = insert_idx.min(messages.len());
                        messages.insert(pos, marker);
                        true
                    } else {
                        false
                    };
                    messages.push(ai_msg);
                    if let Some(cm) = chat.as_object_mut() {
                        if had_compaction && cm.get("mode").and_then(|v| v.as_str()) == Some("compact") {
                            cm.insert("mode".into(), json!("task"));
                        }
                        if needs_title {
                            let chosen = generated_title
                                .map(|t| t.trim().to_string())
                                .filter(|t| !t.is_empty())
                                .unwrap_or_else(|| {
                                    text.split_whitespace().take(6).collect::<Vec<_>>().join(" ")
                                });
                            if !chosen.is_empty() {
                                cm.insert("title".into(), json!(chosen));
                            }
                        }
                        cm.insert("modelId".into(), json!(used_model));
                        cm.insert("messages".into(), json!(messages));
                        cm.insert("lastUsedAt".into(), json!(format!("{} · {}", now_date_label(), now_time_label())));
                        cm.insert("status".into(), json!("idle"));
                    }
                    // Preserve any chat-scoped memory updates made by tool calls during this turn.
                    if let Ok(Some(latest)) = st.db.get_chat(&id) {
                        if let Some(cm) = chat.as_object_mut() {
                            if let Some(m) = latest.get("memories") {
                                cm.insert("memories".into(), m.clone());
                            }
                            if let Some(mi) = latest.get("memoriesInitialized") {
                                cm.insert("memoriesInitialized".into(), mi.clone());
                            }
                        }
                    }
                    st.db.upsert_chat(&chat).unwrap_or_else(|_| chat.clone())
                });
                turn_guard.finished = true;
                hooks::spawn_on_stop(
                    st.db.clone(),
                    st.events_tx.clone(),
                    id.clone(),
                    if metrics.interrupted { "error" } else { "completed" },
                    reply.clone(),
                    ws.clone(),
                );
                if !metrics.interrupted {
                    let done = json!({ "chatId": id, "modelUsed": used_model, "output": reply });
                    workflows::dispatch_app_event(st.db.clone(), st.llm.clone(), st.events_tx.clone(), "chat_completed", done);
                }
                crate::shadow_vault::finish_turn_vault(&st.db, &ws, &text, is_agent_chat).await;
                let _ = tx.send(("done".to_string(), json!({ "ok": true, "chat": saved, "modelUsed": used_model })));
                if !is_agent_chat && !metrics.interrupted {
                    // Always scope auto-memory updates strictly to this chat's own memory.
                    // Only MA (`target_chat_id: None`) may update global shared memory.
                    spawn_auto_memory_task(
                        st.clone(),
                        used_model,
                        text,
                        reply,
                        ephemeral_input,
                        Some(id.clone()),
                        in_groupie,
                    );
                }
            }
            Err(err_msg) => {
                turn_guard.finished = true;
                st.llm.finish_active_turn_with(&id, |_, _, _, _| {});
                // Persist the failed user message + error box on the chat so switching chats,
                // reloading, editing, or saying "Continue" never wipes the prior turn/error.
                if let Ok(Some(mut latest)) = st.db.get_chat(&id) {
                    let mut saved_msgs = messages.clone();
                    saved_msgs.push(json!({
                        "id": format!("msg-err-{}", uuid::Uuid::new_v4().simple()),
                        "role": "head-agent",
                        "author": "Zeto",
                        "text": err_msg,
                        "isError": true,
                        "timestamp": now_time_label(),
                        "sentAt": now_local_stamp()
                    }));
                    if let Some(cm) = latest.as_object_mut() {
                        cm.insert("messages".into(), json!(saved_msgs));
                        cm.insert("status".into(), json!("idle"));
                        cm.insert("lastUsedAt".into(), json!(format!("{} · {}", now_date_label(), now_time_label())));
                    }
                    let _ = st.db.upsert_chat(&latest);
                }
                hooks::spawn_on_stop(
                    st.db.clone(),
                    st.events_tx.clone(),
                    id.clone(),
                    "error",
                    err_msg.clone(),
                    ws.clone(),
                );
                let _ = tx.send(("error".to_string(), json!({ "error": err_msg })));
            }
        }
    });

    let stream = UnboundedReceiverStream::new(rx).map(|(ev_name, payload)| {
        Ok::<Event, Infallible>(Event::default().event(ev_name).data(payload.to_string()))
    });

    Sse::new(stream).keep_alive(KeepAlive::default()).into_response()
}