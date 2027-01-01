use super::chats::{answer_chat_question, enqueue_chat_btw};
use super::memory_fmt::{
    collect_prior_sub_agents, format_assistant_agent_notes_block, format_head_state_block,
    format_persistent_memories_block_filtered, format_work_items_block,
    merge_sub_agents_into_messages, preserve_mid_turn_alerts, schedule_slash_hint,
    spawn_auto_memory_task,
};
use super::{err_json, ok_json, AppState, ASSISTANT_CHAT_ID};
use crate::db::{now_local_stamp, now_time_label, ZetoDb};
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
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use tokio_stream::wrappers::UnboundedReceiverStream;

static ASSISTANT_TURN_GEN: AtomicU64 = AtomicU64::new(0);
static ASSISTANT_TURN_ABORT: OnceLock<Mutex<Option<(u64, tokio::task::AbortHandle)>>> =
    OnceLock::new();

fn assistant_turn_abort_slot() -> &'static Mutex<Option<(u64, tokio::task::AbortHandle)>> {
    ASSISTANT_TURN_ABORT.get_or_init(|| Mutex::new(None))
}

pub(super) fn abort_active_assistant_turn() -> u64 {
    let next_gen = ASSISTANT_TURN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    if let Ok(mut slot) = assistant_turn_abort_slot().lock() {
        if let Some((_, handle)) = slot.take() {
            handle.abort();
        }
    }
    next_gen
}

fn register_assistant_turn_abort(gen: u64, handle: tokio::task::AbortHandle) {
    if let Ok(mut slot) = assistant_turn_abort_slot().lock() {
        if ASSISTANT_TURN_GEN.load(Ordering::SeqCst) == gen {
            if let Some((_, prev)) = slot.replace((gen, handle)) {
                prev.abort();
            }
        } else {
            handle.abort();
        }
    }
}

fn clear_assistant_turn_abort(gen: u64) {
    if let Ok(mut slot) = assistant_turn_abort_slot().lock() {
        if slot.as_ref().map(|(g, _)| *g) == Some(gen) {
            slot.take();
        }
    }
}

fn classify_assistant_phase(kind: &str, label: &str) -> &'static str {
    let k = kind.trim().to_lowercase();
    let l = label.trim().to_lowercase();
    let looks_web = l.contains("search")
        || l.contains("web")
        || l.contains("brows")
        || l.contains("fetch")
        || l.contains("page")
        || l.contains("duckduckgo")
        || l.contains("google")
        || l.contains("url")
        || l.contains("snapshot")
        || l.contains("crawl");
    match k.as_str() {
        "browser" => "browser",
        "agent" | "subagent" => {
            if looks_web { "browser" } else { "agent" }
        }
        "schedule" | "timer" => "schedule",
        "memory" => "memory",
        "question" => "question",
        "typing" => "typing",
        "thinking" => "thinking",
        "tool" => {
            if looks_web { "browser" } else { "tool" }
        }
        _ => {
            if looks_web { "browser" } else { "thinking" }
        }
    }
}

fn emit_assistant_status(
    events_tx: &tokio::sync::broadcast::Sender<Value>,
    client_run_id: &str,
    phase: &str,
    kind: &str,
    label: &str,
) {
    let _ = events_tx.send(json!({
        "type": "assistant_status",
        "clientRunId": client_run_id,
        "phase": phase,
        "kind": kind,
        "label": label,
    }));
}

pub(super) async fn stop_assistant_turn(State(st): State<AppState>) -> Response {
    let _ = abort_active_assistant_turn();
    st.llm.finish_active_turn_with(ASSISTANT_CHAT_ID, |_, _, _, _| {});
    emit_assistant_status(&st.events_tx, "", "idle", "idle", "");
    ok_json(json!({ "ok": true }))
}

struct StartedAssistantTurn {
    turn_gen: u64,
    client_run_id: String,
    rx: tokio::sync::mpsc::UnboundedReceiver<(String, Value)>,
    abort_handle: tokio::task::AbortHandle,
}

fn start_assistant_turn(st: AppState, body: Value) -> Result<StartedAssistantTurn, Response> {
    let turn_gen = abort_active_assistant_turn();
    let client_run_id = body
        .get("clientRunId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut cur = st.db.get_assistant().unwrap_or_else(|_| json!({}));
    let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let attachments = body.get("attachments").cloned().unwrap_or_else(|| json!([]));
    if text.is_empty() {
        return Err(err_json(StatusCode::BAD_REQUEST, "EMPTY", "Message text cannot be empty."));
    }
    let model_id = body
        .get("modelId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| cur.get("modelId").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()))
        .unwrap_or("")
        .to_string();
    let reasoning_effort = body
        .get("reasoningEffort")
        .or_else(|| body.get("reasoning"))
        .and_then(|v| v.as_str())
        .or_else(|| cur.get("reasoning").or_else(|| cur.get("reasoningEffort")).and_then(|v| v.as_str()))
        .map(ToString::to_string);
    let perm = body
        .get("permissionLevel")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| cur.get("permissionLevel").and_then(|v| v.as_str()))
        .map(|s| PermissionLevel::parse(s).as_str().to_string())
        .unwrap_or_else(|| "full".to_string());
    let mode = body
        .get("mode")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| cur.get("mode").and_then(|v| v.as_str()))
        .unwrap_or("task")
        .to_string();
    let max_sub_agents = usize::MAX;
    let compact_size_tokens: u64 = 200_000;
    let voice_call = body.get("voiceCall").and_then(|v| v.as_bool()).unwrap_or(false);
    let mode = if voice_call {
        "voice_call".to_string()
    } else if mode == "compact" {
        "task".to_string()
    } else {
        mode
    };
    let agent_character = body
        .get("agentCharacter")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| cur.get("agentCharacter").and_then(|v| v.as_str()))
        .unwrap_or("balanced")
        .trim()
        .to_lowercase();
    let ws = body
        .get("workspacePath")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            st.db
                .list_groupies()
                .ok()
                .and_then(|gs| gs.into_iter().next())
                .and_then(|g| g.get("workspacePath").and_then(|v| v.as_str()).map(ToString::to_string))
        })
        .unwrap_or_else(crate::db::default_home_dir);
    let asst_name = cur
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Zeto")
        .to_string();
    let instructions = cur
        .get("instructions")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    let mut messages = cur
        .get("messages")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let ephemeral_input = body
        .get("ephemeralInput")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let history_snapshot = messages.clone();
    let edited = body
        .get("edited")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !ephemeral_input {
        let mut user_msg = json!({
            "id": format!("msg-u-{}", uuid::Uuid::new_v4().simple()),
            "role": "user",
            "author": "You",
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
        // Persist user message immediately so direct steering preserves prior user messages.
        if let Some(cm) = cur.as_object_mut() {
            cm.insert("messages".into(), json!(messages));
        }
        let _ = st.db.save_assistant(&cur);
    }

    let mut context_parts: Vec<String> = vec![format!("[Main Personal Assistant: {asst_name}]")];
    if !instructions.is_empty() {
        context_parts.push(format!("[Assistant Custom Instructions]\n{instructions}"));
    }
    if let Some(mem_block) = format_persistent_memories_block_filtered(&st.db, true, true, true) {
        context_parts.push(mem_block);
    }
    if let Some(state_block) = format_head_state_block(&st.db) {
        context_parts.push(state_block);
    }
    let cur_voice = crate::tts::active_voice_or_default(
        cur.get("voiceId").and_then(|v| v.as_str()),
    );
    context_parts.push(format!(
        "[Active Spoken Voice]\nCurrent voice: {} ({}, {}).",
        cur_voice.name, cur_voice.gender, cur_voice.id
    ));
    if let Some(agent_notes_block) = format_assistant_agent_notes_block(&st.db) {
        context_parts.push(agent_notes_block);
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
    let attachments_vec = attachments.as_array().cloned().unwrap_or_default();
    let (prior_sub_agents, prior_sub_agent_ids) = collect_prior_sub_agents(&messages);

    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<(String, Value)>();
    st.llm.begin_active_turn_with_config(
        ASSISTANT_CHAT_ID,
        &text,
        max_sub_agents,
        compact_size_tokens,
        &agent_character,
        prior_sub_agents,
    );

    let client_run_id_task = client_run_id.clone();
    let join = tokio::spawn(async move {
        struct AssistantTurnGuard {
            llm: crate::llm::LlmService,
            db: ZetoDb,
            events_tx: tokio::sync::broadcast::Sender<Value>,
            workspace: String,
            turn_gen: u64,
            client_run_id: String,
            finished: bool,
        }
        impl Drop for AssistantTurnGuard {
            fn drop(&mut self) {
                clear_assistant_turn_abort(self.turn_gen);
                let is_current = ASSISTANT_TURN_GEN.load(Ordering::SeqCst) == self.turn_gen;
                if !self.finished && is_current {
                    self.llm.finish_active_turn_with(ASSISTANT_CHAT_ID, |_, _, _, _| {});
                    emit_assistant_status(&self.events_tx, &self.client_run_id, "idle", "idle", "");
                    hooks::spawn_on_stop(
                        self.db.clone(),
                        self.events_tx.clone(),
                        ASSISTANT_CHAT_ID.to_string(),
                        "aborted",
                        String::new(),
                        Some(self.workspace.clone()),
                    );
                }
            }
        }
        let mut turn_guard = AssistantTurnGuard {
            llm: st.llm.clone(),
            db: st.db.clone(),
            events_tx: st.events_tx.clone(),
            workspace: ws.clone(),
            turn_gen,
            client_run_id: client_run_id_task,
            finished: false,
        };

        match st
            .llm
            .run_turn_stream(
                ASSISTANT_CHAT_ID,
                None,
                &model_id,
                reasoning_effort.as_deref(),
                &extra_system,
                &history_snapshot,
                &text,
                &attachments_vec,
                Some(&ws),
                &perm,
                &mode,
                false,
                tx.clone(),
            )
            .await
        {
            Ok((reply, thinking, used_model, steps, _, metrics)) => {
                if ASSISTANT_TURN_GEN.load(Ordering::SeqCst) != turn_gen {
                    turn_guard.finished = true;
                    return;
                }
                if let Ok(latest) = st.db.get_assistant() {
                    if let Some(cm) = cur.as_object_mut() {
                        for key in [
                            "name",
                            "instructions",
                            "memories",
                            "mode",
                            "permissionLevel",
                            "maxSubAgents",
                            "compactSizeTokens",
                            "agentCharacter",
                            "modelId",
                            "reasoning",
                            "reasoningEffort",
                        ] {
                            if let Some(val) = latest.get(key).cloned() {
                                cm.insert(key.into(), val);
                            }
                        }
                    }
                    preserve_mid_turn_alerts(&mut messages, &latest);
                }
                let final_author = cur
                    .get("name")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(&asst_name)
                    .to_string();
                let saved = st.llm.finish_active_turn_with(
                    ASSISTANT_CHAT_ID,
                    |btw_entries, user_questions, sub_agents, pending_approvals| {
                        let mut ai_msg = json!({
                            "id": format!("msg-a-{}", uuid::Uuid::new_v4().simple()),
                            "role": "head-agent",
                            "author": final_author,
                            "text": reply,
                            "thoughtSummary": if thinking.trim().is_empty() { Value::Null } else { json!(thinking) },
                            "thinkingDurationMs": metrics.thinking_duration_ms,
                            "answerDurationMs": metrics.answer_duration_ms,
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
                        if !pending_approvals.is_empty() {
                            if let Some(am) = ai_msg.as_object_mut() {
                                am.insert("approvals".into(), json!(pending_approvals));
                            }
                        }
                        merge_sub_agents_into_messages(
                            &mut messages,
                            &mut ai_msg,
                            sub_agents,
                            &prior_sub_agent_ids,
                        );
                        messages.push(ai_msg);
                        if let Some(cm) = cur.as_object_mut() {
                            cm.insert("messages".into(), json!(messages));
                        }
                        st.db.save_assistant(&cur).unwrap_or_else(|_| cur.clone())
                    },
                );
                turn_guard.finished = true;
                hooks::spawn_on_stop(
                    st.db.clone(),
                    st.events_tx.clone(),
                    ASSISTANT_CHAT_ID.to_string(),
                    if metrics.interrupted { "error" } else { "completed" },
                    reply.clone(),
                    Some(ws.clone()),
                );
                if !metrics.interrupted {
                    let done = json!({ "chatId": ASSISTANT_CHAT_ID, "modelUsed": used_model, "output": reply });
                    workflows::dispatch_app_event(st.db.clone(), st.llm.clone(), st.events_tx.clone(), "chat_completed", done);
                }
                let mems = saved.get("memories").cloned().unwrap_or_else(|| json!([]));
                let _ = tx.send((
                    "done".to_string(),
                    json!({ "ok": true, "assistant": saved, "memories": mems, "modelUsed": used_model }),
                ));
                if !metrics.interrupted {
                    spawn_auto_memory_task(st.clone(), used_model, text, reply, ephemeral_input, None, true);
                }
            }
            Err(err_msg) => {
                if ASSISTANT_TURN_GEN.load(Ordering::SeqCst) != turn_gen {
                    turn_guard.finished = true;
                    return;
                }
                turn_guard.finished = true;
                st.llm.finish_active_turn_with(ASSISTANT_CHAT_ID, |_, _, _, _| {});
                hooks::spawn_on_stop(
                    st.db.clone(),
                    st.events_tx.clone(),
                    ASSISTANT_CHAT_ID.to_string(),
                    "error",
                    err_msg.clone(),
                    Some(ws.clone()),
                );
                let _ = tx.send(("error".to_string(), json!({ "error": err_msg })));
            }
        }
    });

    let abort_handle = join.abort_handle();
    register_assistant_turn_abort(turn_gen, abort_handle.clone());
    Ok(StartedAssistantTurn {
        turn_gen,
        client_run_id,
        rx,
        abort_handle,
    })
}

/// Non-SSE JSON endpoint for the Main Assistant: returns the complete reply in one shot
/// once finished, while broadcasting compact non-token phase/status events on `events_tx`.
pub(super) async fn send_assistant_message(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    crate::learn_mode::record_activity();
    let mut started = match start_assistant_turn(st.clone(), body) {
        Ok(s) => s,
        Err(resp) => return resp,
    };

    struct AbortOnDrop {
        turn_gen: u64,
        handle: tokio::task::AbortHandle,
        armed: bool,
    }
    impl Drop for AbortOnDrop {
        fn drop(&mut self) {
            if self.armed {
                self.handle.abort();
                clear_assistant_turn_abort(self.turn_gen);
            }
        }
    }
    let mut abort_guard = AbortOnDrop {
        turn_gen: started.turn_gen,
        handle: started.abort_handle.clone(),
        armed: true,
    };

    let mut last_phase = String::new();
    let mut last_label = String::new();
    let mut final_done: Option<Value> = None;
    let mut final_err: Option<String> = None;

    while let Some((ev_name, payload)) = started.rx.recv().await {
        if ASSISTANT_TURN_GEN.load(Ordering::SeqCst) != started.turn_gen {
            break;
        }
        match ev_name.as_str() {
            "activity" => {
                let clear = payload.get("clear").and_then(|v| v.as_bool()).unwrap_or(false);
                let kind = payload.get("kind").and_then(|v| v.as_str()).unwrap_or("");
                let label = payload.get("label").and_then(|v| v.as_str()).unwrap_or("").trim();
                if clear || label.is_empty() {
                    if last_phase != "typing" && (last_phase != "thinking" || !last_label.is_empty()) {
                        last_phase = "thinking".to_string();
                        last_label.clear();
                        emit_assistant_status(&st.events_tx, &started.client_run_id, "thinking", "thinking", "Working…");
                    }
                } else {
                    let phase = classify_assistant_phase(kind, label);
                    if last_phase != phase || last_label != label {
                        last_phase = phase.to_string();
                        last_label = label.to_string();
                        emit_assistant_status(&st.events_tx, &started.client_run_id, phase, kind, label);
                    }
                }
            }
            "thinking" => {
                let delta = payload.get("delta").and_then(|v| v.as_str()).unwrap_or("");
                if !delta.is_empty() && last_phase.is_empty() {
                    last_phase = "thinking".to_string();
                    last_label = "Thinking…".to_string();
                    emit_assistant_status(&st.events_tx, &started.client_run_id, "thinking", "thinking", "Thinking…");
                }
            }
            "token" => {
                let delta = payload.get("delta").and_then(|v| v.as_str()).unwrap_or("");
                if !delta.trim().is_empty() && last_phase != "typing" {
                    last_phase = "typing".to_string();
                    last_label = "Typing…".to_string();
                    emit_assistant_status(&st.events_tx, &started.client_run_id, "typing", "typing", "Typing…");
                }
            }
            "step" => {
                last_phase.clear();
                last_label.clear();
                let sync = payload.get("sync").cloned().unwrap_or(Value::Null);
                let chat_mode = payload.get("chatMode").cloned().unwrap_or(Value::Null);
                let btw_question = payload.get("btwQuestion").cloned().unwrap_or(Value::Null);
                if !sync.is_null() || !chat_mode.is_null() || !btw_question.is_null() {
                    let _ = st.events_tx.send(json!({
                        "type": "assistant_turn_event",
                        "clientRunId": started.client_run_id,
                        "event": "step",
                        "sync": sync,
                        "chatMode": chat_mode,
                        "btwQuestion": btw_question,
                    }));
                }
            }
            "sub_agent" | "question" | "question_resolved" | "questions_dismissed" | "approval" => {
                let _ = st.events_tx.send(json!({
                    "type": "assistant_turn_event",
                    "clientRunId": started.client_run_id,
                    "event": ev_name,
                    "data": payload,
                }));
            }
            "done" => {
                final_done = Some(payload);
                break;
            }
            "error" => {
                final_err = Some(
                    payload
                        .get("error")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Assistant turn failed")
                        .to_string(),
                );
                break;
            }
            _ => {}
        }
    }

    abort_guard.armed = false;
    clear_assistant_turn_abort(started.turn_gen);
    if ASSISTANT_TURN_GEN.load(Ordering::SeqCst) == started.turn_gen {
        emit_assistant_status(&st.events_tx, &started.client_run_id, "idle", "idle", "");
    }

    if let Some(done_payload) = final_done {
        ok_json(done_payload)
    } else if let Some(err_msg) = final_err {
        err_json(StatusCode::BAD_REQUEST, "ASSISTANT_ERROR", err_msg)
    } else {
        err_json(StatusCode::CONFLICT, "ABORTED", "Assistant turn was interrupted.")
    }
}

pub(super) async fn send_assistant_message_stream(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    crate::learn_mode::record_activity();
    let started = match start_assistant_turn(st, body) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let stream = UnboundedReceiverStream::new(started.rx).map(|(ev_name, payload)| {
        Ok::<Event, Infallible>(Event::default().event(ev_name).data(payload.to_string()))
    });
    Sse::new(stream).keep_alive(KeepAlive::default()).into_response()
}

pub(super) async fn enqueue_assistant_btw(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    enqueue_chat_btw(State(st), AxPath(ASSISTANT_CHAT_ID.to_string()), Json(body)).await
}

pub(super) async fn answer_assistant_question(
    State(st): State<AppState>,
    AxPath(question_id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    answer_chat_question(State(st), AxPath((ASSISTANT_CHAT_ID.to_string(), question_id)), Json(body)).await
}