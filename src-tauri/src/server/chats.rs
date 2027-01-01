use super::memory_fmt::{load_thread_record, sanitize_memory_sharing, save_thread_record};
use super::{err_json, ok_json, AppState};
use crate::db::{now_local_stamp, now_time_label, ZetoDb};
use axum::extract::{Path as AxPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::collections::HashMap;

// ── Chats ────────────────────────────────────────────────────────────────────
pub(super) async fn list_chats(
    State(st): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let full = matches!(q.get("full").map(|s| s.as_str()), Some("1" | "true"));
    let chats = if full {
        st.db.list_chats().unwrap_or_default()
    } else {
        st.db.list_chats_summary().unwrap_or_default()
    };
    ok_json(json!({ "ok": true, "chats": chats }))
}

pub(super) async fn get_chat_by_id(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    match st.db.get_chat(&id) {
        Ok(Some(mut chat)) => {
            if let Some(m) = chat.as_object_mut() {
                m.insert("messagesLoaded".into(), json!(true));
            }
            ok_json(json!({ "ok": true, "chat": chat }))
        }
        Ok(None) => err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Chat not found."),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn create_chat(State(st): State<AppState>, Json(mut body): Json<Value>) -> Response {
    let requested = body
        .get("id")
        .and_then(|v| v.as_str())
        .filter(|id| ZetoDb::is_client_chat_id(id))
        .map(ToString::to_string);
    if let Some(existing) = requested.as_deref().and_then(|id| st.db.get_chat(id).ok().flatten()) {
        // A retry of a create that had already been stored.
        return (StatusCode::CREATED, Json(json!({ "ok": true, "chat": existing }))).into_response();
    }
    let id = requested.unwrap_or_else(|| format!("chat-{}", uuid::Uuid::new_v4().simple()));
    if let Some(m) = body.as_object_mut() {
        m.remove("memorySeed");
        m.remove("isOrgChat");
        m.remove("orgRole");
        m.remove("orgNodeId");
        m.insert("id".into(), json!(id));
        m.entry("title").or_insert_with(|| json!("New Chat"));
        m.entry("messages").or_insert_with(|| json!([]));
        m.entry("status").or_insert_with(|| json!("idle"));
        m.entry("archived").or_insert_with(|| json!(false));
        m.entry("permissionLevel").or_insert_with(|| json!("standard"));
        m.entry("modelId").or_insert_with(|| json!(""));
        m.entry("reasoningEffort").or_insert_with(|| json!("medium"));
        m.entry("maxSubAgents").or_insert_with(|| json!(0));
        m.entry("compactSizeTokens").or_insert_with(|| json!(450_000));
        m.entry("agentCharacter").or_insert_with(|| json!("balanced"));
        let grp_id = m
            .get("groupieId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let in_groupie = grp_id.is_some();
        let isolated_grp = grp_id
            .as_deref()
            .and_then(|gid| st.db.get_groupie(gid).ok().flatten())
            .and_then(|g| g.get("memoryType").and_then(|v| v.as_str()).map(|s| s == "individual"))
            .unwrap_or(false);
        let is_agent = m.get("isAgentChat").and_then(|v| v.as_bool()).unwrap_or(false);
        let raw_ms = m.get("memorySharing").and_then(|v| v.as_object()).cloned();
        let sanitized_ms =
            sanitize_memory_sharing(in_groupie, is_agent, isolated_grp, raw_ms.as_ref());
        let share_profile = sanitized_ms
            .get("profile")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let share_pref = sanitized_ms
            .get("preference")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let share_ep = in_groupie
            && sanitized_ms
                .get("episodic")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
        m.insert("memorySharing".into(), sanitized_ms);
        if is_agent {
            m.insert("memories".into(), json!([]));
            m.insert("memoriesInitialized".into(), json!(true));
        } else if m.get("memoriesInitialized").and_then(|v| v.as_bool()) != Some(true) {
            let snapshot = st.db.build_initial_chat_memory_snapshot(
                share_profile,
                share_pref,
                grp_id.as_deref(),
                share_ep,
            );
            if m.get("messages").and_then(|v| v.as_array()).is_some_and(|a| a.is_empty()) {
                m.insert("memorySeed".into(), json!(snapshot));
            }
            m.insert("memories".into(), json!(snapshot));
            m.insert("memoriesInitialized".into(), json!(true));
        }
        let has_prompt = m.get("systemPrompt").and_then(|v| v.as_str()).is_some();
        if !has_prompt {
            let default_prompt = st
                .db
                .get_ui_settings()
                .ok()
                .and_then(|s| s.get("defaultChatSystemPrompt").and_then(|v| v.as_str()).map(ToString::to_string))
                .unwrap_or_default();
            if !default_prompt.trim().is_empty() {
                m.insert("systemPrompt".into(), json!(default_prompt));
            }
        }
    }
    match st.db.upsert_chat(&body) {
        Ok(chat) => (StatusCode::CREATED, Json(json!({ "ok": true, "chat": chat }))).into_response(),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID", e),
    }
}

pub(super) async fn patch_chat(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(patch): Json<Value>,
) -> Response {
    let Some(mut cur) = st.db.get_chat(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Chat not found.");
    };
    if let (Some(cm), Some(pm)) = (cur.as_object_mut(), patch.as_object()) {
        for (k, v) in pm {
            if !matches!(k.as_str(), "id" | "isOrgChat" | "orgRole" | "orgNodeId") {
                cm.insert(k.clone(), v.clone());
            }
        }
        let is_agent = id.starts_with("agent-")
            || cm.get("isAgentChat").and_then(|v| v.as_bool()).unwrap_or(false);
        let grp_id = cm
            .get("groupieId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let in_groupie = grp_id.is_some();
        let isolated_grp = grp_id
            .as_deref()
            .and_then(|gid| st.db.get_groupie(gid).ok().flatten())
            .and_then(|g| g.get("memoryType").and_then(|v| v.as_str()).map(|s| s == "individual"))
            .unwrap_or(false);
        if is_agent {
            cm.insert("maxSubAgents".into(), json!(0));
        }
        if cm.get("isBuiltinAgent").and_then(|v| v.as_bool()).unwrap_or(false) {
            cm.insert("archived".into(), json!(false));
        }
        if is_agent || pm.contains_key("memorySharing") || pm.contains_key("groupieId") {
            let raw_ms = cm.get("memorySharing").and_then(|v| v.as_object()).cloned();
            cm.insert(
                "memorySharing".into(),
                sanitize_memory_sharing(in_groupie, is_agent, isolated_grp, raw_ms.as_ref()),
            );
        }
    }
    match st.db.upsert_chat(&cur) {
        Ok(chat) => ok_json(json!({ "ok": true, "chat": chat })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn get_chat_memories(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    let Some(mut chat) = st.db.get_chat(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Chat not found.");
    };
    let is_agent = id.starts_with("agent-")
        || chat.get("isAgentChat").and_then(|v| v.as_bool()).unwrap_or(false);
    if is_agent {
        return ok_json(json!({ "ok": true, "memories": [] }));
    }
    if chat.get("memorySeed").is_some() {
        let stored = chat.clone();
        st.db.refresh_unsent_chat_seed(&mut chat, None, false);
        if chat != stored {
            let _ = st.db.upsert_chat(&chat);
        }
    }
    let ms = chat.get("memorySharing").and_then(|v| v.as_object());
    let gid = chat
        .get("groupieId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let allow_p = ms.and_then(|o| o.get("profile").and_then(|v| v.as_bool())).unwrap_or(true);
    let allow_pr = ms.and_then(|o| o.get("preference").and_then(|v| v.as_bool())).unwrap_or(true);
    let allow_ep = gid.is_some();
    let mems = st
        .db
        .ensure_chat_memory_snapshot(&id, allow_p, allow_pr, gid.as_deref(), allow_ep)
        .unwrap_or_default();
    ok_json(json!({ "ok": true, "memories": mems }))
}

pub(super) async fn add_chat_memory(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let Some(chat) = st.db.get_chat(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Chat not found.");
    };
    let is_agent = id.starts_with("agent-")
        || chat.get("isAgentChat").and_then(|v| v.as_bool()).unwrap_or(false);
    if is_agent {
        return err_json(StatusCode::FORBIDDEN, "BLOCKED", "Agent chats cannot store memories.");
    }
    let content = body.get("content").and_then(|v| v.as_str()).unwrap_or("").trim();
    if content.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY", "Memory content cannot be empty.");
    }
    let in_groupie = chat
        .get("groupieId")
        .and_then(|v| v.as_str())
        .map(|s| !s.is_empty())
        .unwrap_or(false);
    let tier = ZetoDb::normalize_memory_tier(
        body.get("tier").and_then(|v| v.as_str()).unwrap_or("preference"),
    );
    if tier == "episodic" && !in_groupie {
        return err_json(
            StatusCode::FORBIDDEN,
            "BLOCKED",
            "Normal chats only store 'user_profile' and 'preference' memories.",
        );
    }
    let title = body.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let pinned = body.get("pinned").and_then(|v| v.as_bool());
    let stamped = if tier == "episodic" && !content.starts_with('[') {
        format!("[{}] {}", chrono::Local::now().format("%Y-%m-%d %H:%M"), content)
    } else {
        content.to_string()
    };
    match st.db.add_chat_memory_dedup(&id, tier, title, &stamped, pinned) {
        Ok((mem, updated)) => ok_json(json!({
            "ok": true,
            "memory": mem,
            "memories": updated.get("memories").cloned().unwrap_or_else(|| json!([])),
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "SAVE_FAILED", e),
    }
}

pub(super) async fn delete_chat_memory(
    State(st): State<AppState>,
    AxPath((id, mem_id)): AxPath<(String, String)>,
) -> Response {
    match st.db.delete_chat_memory_by_id(&id, &mem_id) {
        Ok((deleted, updated)) => ok_json(json!({
            "ok": true,
            "deleted": deleted,
            "memories": updated.get("memories").cloned().unwrap_or_else(|| json!([])),
        })),
        Err(e) => err_json(StatusCode::NOT_FOUND, "NOT_FOUND", e),
    }
}

pub(super) async fn delete_chat(State(st): State<AppState>, AxPath(id): AxPath<String>) -> Response {
    if id.starts_with("agent-") {
        st.llm.on_agent_chat_deleted(&id);
    }
    let deleted = st.db.delete_chat(&id).unwrap_or(false);
    ok_json(json!({ "ok": true, "deleted": deleted }))
}

pub(super) async fn enqueue_chat_btw(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let text = body
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if text.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY", "BTW message cannot be empty.");
    }

    let existing_chat = load_thread_record(&st.db, &id);
    let history = existing_chat
        .as_ref()
        .and_then(|c| c.get("messages"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let chat_model_id = body
        .get("modelId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            existing_chat
                .as_ref()
                .and_then(|c| c.get("modelId"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or("")
        .to_string();
    let workspace_path = body
        .get("workspacePath")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            existing_chat
                .as_ref()
                .and_then(|c| c.get("workspacePath"))
                .and_then(|v| v.as_str())
        })
        .map(|s| s.to_string());

    if st.llm.enqueue_btw_if_active(&id, &text) {
        return ok_json(json!({
            "ok": true,
            "chatId": id,
            "queued": true,
            "ephemeral": true,
            "attachedToActive": true
        }));
    }

    let entry = match st
        .llm
        .answer_btw_ephemeral(
            &id,
            &chat_model_id,
            &history,
            workspace_path.as_deref(),
            &text,
        )
        .await
    {
        Ok(e) => e,
        Err(err) => return err_json(StatusCode::BAD_GATEWAY, "BTW_FAILED", &err),
    };

    // Ephemeral UI-only storage: attach onto the active turn (merged into ai_msg.btwEntries on save)
    // or onto the latest assistant message when idle (skipped from all future LLM prompt history).
    let attached_to_active = st.llm.record_btw_or_else(&id, entry.clone(), |ent| {
        if let Some(mut latest) = load_thread_record(&st.db, &id) {
            let mut msgs = latest
                .get("messages")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if let Some(last_ai) = msgs.iter_mut().rev().find(|m| {
                let r = m.get("role").and_then(|v| v.as_str()).unwrap_or("");
                r == "assistant" || r == "head-agent"
            }) {
                if let Some(obj) = last_ai.as_object_mut() {
                    let mut list = obj
                        .get("btwEntries")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();
                    list.push(ent.clone());
                    obj.insert("btwEntries".into(), json!(list));
                }
            } else {
                msgs.push(json!({
                    "id": format!("msg-btw-{}", uuid::Uuid::new_v4().simple()),
                    "role": "assistant",
                    "text": "",
                    "ephemeral": true,
                    "btwEntries": [ent.clone()],
                    "timestamp": now_time_label(),
                    "sentAt": now_local_stamp()
                }));
            }
            if let Some(cm) = latest.as_object_mut() {
                cm.insert("messages".into(), json!(msgs));
            }
            let _ = save_thread_record(&st.db, &id, &latest);
        }
    });

    ok_json(json!({
        "ok": true,
        "chatId": id,
        "entry": entry,
        "ephemeral": true,
        "attachedToActive": attached_to_active
    }))
}

pub(super) async fn answer_chat_question(
    State(st): State<AppState>,
    AxPath((id, question_id)): AxPath<(String, String)>,
    Json(body): Json<Value>,
) -> Response {
    let skipped = body.get("skipped").and_then(|v| v.as_bool()).unwrap_or(false);
    let status = if skipped { "skipped" } else { "answered" };
    let answers = body.get("answers").cloned().unwrap_or_else(|| json!([]));

    let (delivered_to_active, formatted, kind) = match st
        .llm
        .submit_question_answer_or_else(&id, &question_id, status, &answers, || {
            let Some(mut chat) = load_thread_record(&st.db, &id) else {
                return None;
            };
            let mut msgs = chat
                .get("messages")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let mut found: Option<(String, String)> = None;
            for m in msgs.iter_mut().rev() {
                if let Some(uqs) = m.get_mut("userQuestions").and_then(|v| v.as_array_mut()) {
                    if let Some(prompt) = uqs
                        .iter_mut()
                        .find(|p| p.get("id").and_then(|v| v.as_str()) == Some(question_id.as_str()))
                    {
                        let q_kind = prompt
                            .get("kind")
                            .and_then(|v| v.as_str())
                            .unwrap_or("final")
                            .to_string();
                        let fmt = crate::llm::format_user_question_reply(prompt, status, &answers);
                        if let Some(obj) = prompt.as_object_mut() {
                            obj.insert("ephemeral".into(), json!(true));
                            obj.insert("status".into(), json!(status));
                            obj.insert("answers".into(), answers.clone());
                            obj.insert("answeredAt".into(), json!(now_time_label()));
                            obj.insert("deliveredToActive".into(), json!(false));
                            obj.insert("followupText".into(), json!(fmt));
                        }
                        found = Some((fmt, q_kind));
                        break;
                    }
                }
            }
            if found.is_some() {
                if let Some(cm) = chat.as_object_mut() {
                    cm.insert("messages".into(), json!(msgs));
                }
                let _ = save_thread_record(&st.db, &id, &chat);
            }
            found
        }) {
        Ok((fmt, q_kind)) => (true, fmt, q_kind),
        Err(Some((fmt, q_kind))) => (false, fmt, q_kind),
        Err(None) => {
            return err_json(
                StatusCode::NOT_FOUND,
                "QUESTION_NOT_FOUND",
                "This question is no longer active.",
            );
        }
    };

    // Final questions answered while idle immediately wake the model and continue the turn.
    let wake_agent = !delivered_to_active && !skipped && kind != "mid";

    // Mid-run / non-waking answers get an instant fast-model ephemeral confirmation without
    // blocking the main turn (whose Q&A is already queued above).
    let (ephemeral_reply, ephemeral_model_id) = if !skipped && !wake_agent {
        let existing_chat = load_thread_record(&st.db, &id);
        let history = existing_chat
            .as_ref()
            .and_then(|c| c.get("messages"))
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let chat_model_id = body
            .get("modelId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                existing_chat
                    .as_ref()
                    .and_then(|c| c.get("modelId"))
                    .and_then(|v| v.as_str())
            })
            .unwrap_or("")
            .to_string();
        let workspace_path = existing_chat
            .as_ref()
            .and_then(|c| c.get("workspacePath"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        match st
            .llm
            .acknowledge_question_ephemeral(
                &id,
                &chat_model_id,
                &history,
                workspace_path.as_deref(),
                &formatted,
                delivered_to_active,
            )
            .await
        {
            Ok((rep, mid)) => {
                let rep_clone = rep.clone();
                let mid_clone = mid.clone();
                let _ = st.llm.attach_question_ephemeral_reply_or_else(
                    &id,
                    &question_id,
                    &rep_clone,
                    &mid_clone,
                    || {
                        if let Some(mut latest) = load_thread_record(&st.db, &id) {
                            let mut msgs = latest
                                .get("messages")
                                .and_then(|v| v.as_array())
                                .cloned()
                                .unwrap_or_default();
                            for m in msgs.iter_mut().rev() {
                                if let Some(uqs) =
                                    m.get_mut("userQuestions").and_then(|v| v.as_array_mut())
                                {
                                    if let Some(prompt) = uqs.iter_mut().find(|p| {
                                        p.get("id").and_then(|v| v.as_str())
                                            == Some(question_id.as_str())
                                    }) {
                                        if let Some(obj) = prompt.as_object_mut() {
                                            obj.insert("ephemeral".into(), json!(true));
                                            obj.insert("ephemeralReply".into(), json!(rep_clone));
                                            obj.insert("ephemeralModelId".into(), json!(mid_clone));
                                        }
                                        break;
                                    }
                                }
                            }
                            if let Some(cm) = latest.as_object_mut() {
                                cm.insert("messages".into(), json!(msgs));
                            }
                            let _ = save_thread_record(&st.db, &id, &latest);
                        }
                    },
                );
                (Some(rep), Some(mid))
            }
            Err(_) => (None, None),
        }
    } else {
        (None, None)
    };

    ok_json(json!({
        "ok": true,
        "chatId": id,
        "questionId": question_id,
        "kind": kind,
        "status": status,
        "ephemeral": true,
        "deliveredToActive": delivered_to_active,
        "wakeAgent": wake_agent,
        "ephemeralReply": ephemeral_reply,
        "ephemeralModelId": ephemeral_model_id,
        "followupText": formatted
    }))
}

pub(super) async fn fork_chat(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let Some(orig) = st.db.get_chat(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Chat not found.");
    };
    let upto_msg_id = body.get("messageId").and_then(|v| v.as_str());
    let orig_msgs = orig.get("messages").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let sliced: Vec<Value> = if let Some(mid) = upto_msg_id {
        if let Some(pos) = orig_msgs.iter().position(|m| m.get("id").and_then(|v| v.as_str()) == Some(mid)) {
            orig_msgs[..=pos].to_vec()
        } else {
            orig_msgs
        }
    } else {
        orig_msgs
    };
    let mut forked = orig.clone();
    let new_id = format!("chat-{}", uuid::Uuid::new_v4().simple());
    if let Some(m) = forked.as_object_mut() {
        let orig_title = m.get("title").and_then(|v| v.as_str()).unwrap_or("Chat").to_string();
        m.insert("id".into(), json!(new_id));
        m.insert("title".into(), json!(format!("{orig_title} (Fork)")));
        m.insert("messages".into(), json!(sliced));
    }
    match st.db.upsert_chat(&forked) {
        Ok(chat) => (StatusCode::CREATED, Json(json!({ "ok": true, "chat": chat }))).into_response(),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn search_sessions_api(
    State(st): State<AppState>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    let q = params.get("q").map(String::as_str).unwrap_or("");
    let exclude = params.get("exclude").map(String::as_str).unwrap_or("");
    let limit = params
        .get("limit")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(6);
    let offset = params
        .get("offset")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    let page = st.db.search_sessions_paginated(q, exclude, limit, offset, false);
    ok_json(json!({
        "ok": true,
        "query": q,
        "total": page["total"],
        "offset": page["offset"],
        "limit": page["limit"],
        "hasMore": page["hasMore"],
        "results": page["results"],
    }))
}

pub(super) async fn get_skill_memory_index(State(st): State<AppState>) -> Response {
    match crate::skill_memory::index_overview(&st.db.data_dir) {
        Ok(val) => ok_json(val),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "SKILL_MEMORY_ERROR", e),
    }
}

pub(super) async fn get_skill_memory_pending(State(st): State<AppState>) -> Response {
    match crate::skill_memory::list_pending(&st.db.data_dir) {
        Ok(pending) => ok_json(json!({ "ok": true, "pendingCount": pending.len(), "pending": pending })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "SKILL_MEMORY_ERROR", e),
    }
}

pub(super) async fn trigger_chat_reflection(State(st): State<AppState>, AxPath(chat_id): AxPath<String>) -> Response {
    let Some(chat) = load_thread_record(&st.db, &chat_id) else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Chat not found.");
    };
    let model_id = chat
        .get("modelId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let ws = chat
        .get("workspacePath")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let msgs = chat
        .get("messages")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    match st
        .llm
        .reflect_and_queue_pending(&chat_id, &model_id, ws.as_deref(), &msgs)
        .await
    {
        Ok(res) => ok_json(res),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "REFLECTION_ERROR", e),
    }
}

pub(super) async fn save_chat_snapshot_override(
    State(st): State<AppState>,
    AxPath(chat_id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let file = body
        .get("file")
        .and_then(|v| v.as_str())
        .unwrap_or("notes.md")
        .trim();
    let content = body.get("content").and_then(|v| v.as_str()).unwrap_or("");
    match crate::skill_memory::write_chat_snapshot_override(&st.db.data_dir, &chat_id, file, content) {
        Ok(path) => ok_json(json!({
            "ok": true,
            "chatId": chat_id,
            "provenance": "chat_override",
            "path": path.to_string_lossy(),
        })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "INVALID_OVERRIDE", e),
    }
}

pub(super) async fn get_learn_mode_api(State(st): State<AppState>) -> Response {
    ok_json(crate::learn_mode::get_overview(&st.db))
}

pub(super) async fn put_learn_mode_settings_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    match crate::learn_mode::save_settings(&st.db, &body) {
        Ok(settings) => ok_json(json!({ "ok": true, "settings": settings })),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "LEARN_MODE_ERROR", e),
    }
}

pub(super) async fn run_learn_mode_now_api(State(st): State<AppState>) -> Response {
    match crate::learn_mode::run_learn_pass(&st.db, &st.llm, &st.events_tx, true).await {
        Ok(res) => ok_json(res),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "LEARN_MODE_ERROR", e),
    }
}

pub(super) async fn approve_learn_review_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
    body: Option<Json<Value>>,
) -> Response {
    let patch = body.map(|b| b.0).unwrap_or_else(|| json!({}));
    match crate::learn_mode::approve_review(&st.db, &id, &patch) {
        Ok(mut res) => {
            let s_name = res.pointer("/skill/name").or_else(|| res.pointer("/review/name")).and_then(|v| v.as_str()).unwrap_or("");
            let s_content = res.pointer("/skill/content").or_else(|| res.pointer("/review/content")).and_then(|v| v.as_str()).unwrap_or("");
            let guard = crate::skill_guard::scan_skill(s_name, s_content);
            if let Some(obj) = res.as_object_mut() {
                obj.insert("guard".into(), guard);
            }
            ok_json(res)
        }
        Err(e) => err_json(StatusCode::BAD_REQUEST, "LEARN_MODE_ERROR", e),
    }
}

pub(super) async fn reject_learn_review_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
) -> Response {
    match crate::learn_mode::reject_review(&st.db, &id) {
        Ok(res) => ok_json(res),
        Err(e) => err_json(StatusCode::BAD_REQUEST, "LEARN_MODE_ERROR", e),
    }
}

pub(super) async fn compact_chat_api(
    State(st): State<AppState>,
    AxPath(id): AxPath<String>,
) -> Response {
    if id == super::ASSISTANT_CHAT_ID {
        return err_json(
            StatusCode::BAD_REQUEST,
            "UNSUPPORTED",
            "Main Assistant uses a fixed 200k sliding window and does not support compaction.",
        );
    }
    let Some(mut chat) = st.db.get_chat(&id).ok().flatten() else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Chat not found.");
    };
    let is_agent = id.starts_with("agent-")
        || chat.get("isAgentChat").and_then(|v| v.as_bool()).unwrap_or(false);
    if is_agent {
        return err_json(
            StatusCode::BAD_REQUEST,
            "UNSUPPORTED",
            "Agent chats cannot be manually compacted.",
        );
    }
    let model_id = chat
        .get("modelId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let history = chat
        .get("messages")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let keep_tail = if history.len() > 4 { 2 } else { 0 };
    match st.llm.compact_chat_history(&model_id, &history, keep_tail).await {
        Ok(res) => {
            if res.get("compacted").and_then(|v| v.as_bool()) != Some(true) {
                return ok_json(json!({
                    "ok": false,
                    "compacted": false,
                    "reason": res.get("reason").and_then(|v| v.as_str()).unwrap_or("Nothing to compact."),
                }));
            }
            let insert_idx = res
                .get("insertIndex")
                .and_then(|v| v.as_u64())
                .unwrap_or(history.len() as u64) as usize;
            let Some(marker) = res.get("marker").cloned() else {
                return err_json(StatusCode::INTERNAL_SERVER_ERROR, "COMPACT_ERROR", "Missing compaction marker.");
            };
            let mut next_messages = history;
            next_messages.insert(insert_idx.min(next_messages.len()), marker);
            if let Some(cm) = chat.as_object_mut() {
                cm.insert("messages".into(), json!(next_messages));
                if cm.get("mode").and_then(|v| v.as_str()) == Some("compact") {
                    cm.insert("mode".into(), json!("task"));
                }
            }
            let saved = match st.db.upsert_chat(&chat) {
                Ok(mut c) => {
                    if let Some(m) = c.as_object_mut() {
                        m.insert("messagesLoaded".into(), json!(true));
                    }
                    c
                }
                Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
            };
            ok_json(json!({
                "ok": true,
                "compacted": true,
                "chat": saved,
                "beforeTokens": res.get("beforeTokens").cloned().unwrap_or(json!(0)),
                "afterTokens": res.get("afterTokens").cloned().unwrap_or(json!(0)),
                "compactedCount": res.get("compactedCount").cloned().unwrap_or(json!(0)),
                "usedFallback": res.get("usedFallback").cloned().unwrap_or(json!(false)),
            }))
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "COMPACT_ERROR", e),
    }
}