use super::memory_fmt::{format_head_state_block, format_persistent_memories_block_filtered};
use super::{err_json, ok_json, AppState, ASSISTANT_CHAT_ID};
use crate::db::{now_local_stamp, now_time_label};
use crate::permissions::PermissionLevel;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::Json;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::{Mutex, OnceLock};
use tokio_stream::wrappers::UnboundedReceiverStream;

struct CallSession {
    seed_history: Vec<Value>,
    call_messages: Vec<Value>,
    model_id: String,
    started_at: String,
}

static CALL_SESSIONS: OnceLock<Mutex<HashMap<String, CallSession>>> = OnceLock::new();

fn call_sessions() -> &'static Mutex<HashMap<String, CallSession>> {
    CALL_SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) async fn start_assistant_call(State(st): State<AppState>) -> Response {
    let cur = st.db.get_assistant().unwrap_or_else(|_| json!({}));
    let model_id = cur
        .get("modelId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let seed_history: Vec<Value> = cur
        .get("messages")
        .and_then(|v| v.as_array())
        .map(|arr| {
            let start = arr.len().saturating_sub(40);
            arr[start..]
                .iter()
                .filter(|m| {
                    let k = m.get("kind").and_then(|v| v.as_str()).unwrap_or("");
                    k != "context_cleared"
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let call_id = format!("call-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
    let started_at = now_time_label();
    if let Ok(mut map) = call_sessions().lock() {
        // Keep only the active call cleanly.
        map.clear();
        map.insert(
            call_id.clone(),
            CallSession {
                seed_history,
                call_messages: Vec::new(),
                model_id: model_id.clone(),
                started_at: started_at.clone(),
            },
        );
    }
    ok_json(json!({
        "ok": true,
        "callId": call_id,
        "startedAt": started_at,
        "modelId": model_id,
    }))
}

pub(super) async fn stream_assistant_call_turn(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    crate::learn_mode::record_activity();
    let call_id = body
        .get("callId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let text = body
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if text.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY", "Call utterance cannot be empty.");
    }

    let cur = st.db.get_assistant().unwrap_or_else(|_| json!({}));
    let model_id = body
        .get("modelId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| cur.get("modelId").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()))
        .unwrap_or("")
        .to_string();
    let reasoning_effort = body
        .get("reasoningEffort")
        .or_else(|| cur.get("reasoning"))
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let perm = cur
        .get("permissionLevel")
        .and_then(|v| v.as_str())
        .map(|s| PermissionLevel::parse(s).as_str().to_string())
        .unwrap_or_else(|| "full".to_string());
    let ws = st
        .db
        .list_groupies()
        .ok()
        .and_then(|gs| gs.into_iter().next())
        .and_then(|g| g.get("workspacePath").and_then(|v| v.as_str()).map(ToString::to_string))
        .unwrap_or_else(crate::db::default_home_dir);
    let asst_name = cur
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Zeto")
        .to_string();

    let (history_snapshot, call_id_resolved) = {
        let mut map = call_sessions().lock().unwrap_or_else(|e| e.into_inner());
        let resolved_id = if !call_id.is_empty() && map.contains_key(&call_id) {
            call_id.clone()
        } else {
            let new_id = if call_id.is_empty() {
                format!("call-{}", &uuid::Uuid::new_v4().simple().to_string()[..12])
            } else {
                call_id.clone()
            };
            let seed = cur
                .get("messages")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    let start = arr.len().saturating_sub(40);
                    arr[start..].to_vec()
                })
                .unwrap_or_default();
            map.insert(
                new_id.clone(),
                CallSession {
                    seed_history: seed,
                    call_messages: Vec::new(),
                    model_id: model_id.clone(),
                    started_at: now_time_label(),
                },
            );
            new_id
        };
        let sess = map.get_mut(&resolved_id).unwrap();
        if !model_id.is_empty() {
            sess.model_id = model_id.clone();
        }
        let mut combined = sess.seed_history.clone();
        combined.extend(sess.call_messages.clone());
        sess.call_messages.push(json!({
            "id": format!("cu-{}", uuid::Uuid::new_v4().simple()),
            "role": "user",
            "author": "You",
            "text": text,
            "timestamp": now_time_label(),
            "sentAt": now_local_stamp(),
        }));
        (combined, resolved_id)
    };

    let mut context_parts: Vec<String> = vec![format!(
        "[Main Personal Assistant: {asst_name} — Live Call]"
    )];
    if let Some(mem_block) = format_persistent_memories_block_filtered(&st.db, true, true, true) {
        context_parts.push(mem_block);
    }
    if let Some(state_block) = format_head_state_block(&st.db) {
        context_parts.push(state_block);
    }
    let cur_voice = crate::tts::active_voice_or_default(cur.get("voiceId").and_then(|v| v.as_str()));
    context_parts.push(format!(
        "[Active Spoken Voice]\nCurrent voice: {} ({}, {}) — switch anytime via `set_assistant_voice`.",
        cur_voice.name, cur_voice.gender, cur_voice.id
    ));
    let extra_system = context_parts.join("\n\n");

    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<(String, Value)>();
    tokio::spawn(async move {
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
                &[],
                Some(&ws),
                &perm,
                "voice_call",
                false,
                tx.clone(),
            )
            .await
        {
            Ok((reply, _thinking, used_model, _steps, _, _metrics)) => {
                let call_msgs = {
                    let mut map = call_sessions().lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(sess) = map.get_mut(&call_id_resolved) {
                        sess.model_id = used_model.clone();
                        sess.call_messages.push(json!({
                            "id": format!("ca-{}", uuid::Uuid::new_v4().simple()),
                            "role": "head-agent",
                            "author": asst_name,
                            "text": reply,
                            "timestamp": now_time_label(),
                            "sentAt": now_local_stamp(),
                        }));
                        sess.call_messages.clone()
                    } else {
                        Vec::new()
                    }
                };
                let _ = tx.send((
                    "done".to_string(),
                    json!({
                        "ok": true,
                        "callId": call_id_resolved,
                        "reply": reply,
                        "callMessages": call_msgs,
                        "modelUsed": used_model,
                    }),
                ));
            }
            Err(e) => {
                let _ = tx.send(("error".to_string(), json!({ "error": e })));
            }
        }
    });

    let stream = UnboundedReceiverStream::new(rx).map(|(ev_name, payload)| {
        Ok::<Event, Infallible>(Event::default().event(ev_name).data(payload.to_string()))
    });
    Sse::new(stream).keep_alive(KeepAlive::default()).into_response()
}

fn format_call_transcript(msgs: &[Value]) -> String {
    let mut out = String::new();
    for m in msgs {
        let role = if m.get("role").and_then(|v| v.as_str()) == Some("user") {
            "You"
        } else {
            m.get("author").and_then(|v| v.as_str()).unwrap_or("Zeto")
        };
        let ts = m.get("timestamp").and_then(|v| v.as_str()).unwrap_or("");
        let txt = m.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
        if txt.is_empty() {
            continue;
        }
        if ts.is_empty() {
            out.push_str(&format!("**{role}:** {txt}\n\n"));
        } else {
            out.push_str(&format!("**{role}** ({ts}): {txt}\n\n"));
        }
    }
    out.trim().to_string()
}

pub(super) async fn end_assistant_call(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let call_id = body
        .get("callId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let taken = {
        let mut map = call_sessions().lock().unwrap_or_else(|e| e.into_inner());
        if !call_id.is_empty() {
            map.remove(&call_id)
        } else {
            let key = map.keys().next().cloned();
            key.and_then(|k| map.remove(&k))
        }
    };
    let Some(sess) = taken else {
        return ok_json(json!({ "ok": true, "summaryMessageId": Value::Null }));
    };
    // Cut seeded prior context — keep ONLY what was spoken during this call.
    if sess.call_messages.is_empty() {
        return ok_json(json!({ "ok": true, "summaryMessageId": Value::Null }));
    }

    let summary_msg_id = format!("msg-call-{}", uuid::Uuid::new_v4().simple());
    let transcript = format_call_transcript(&sess.call_messages);
    let mut cur = st.db.get_assistant().unwrap_or_else(|_| json!({}));
    let asst_name = cur
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Zeto")
        .to_string();
    let mut messages = cur
        .get("messages")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    messages.push(json!({
        "id": summary_msg_id,
        "role": "head-agent",
        "kind": "call_summary",
        "author": asst_name,
        "callStatus": "summarizing",
        "text": "Summarizing call…",
        "callTranscript": transcript,
        "timestamp": now_time_label(),
        "sentAt": now_local_stamp(),
    }));
    if let Some(obj) = cur.as_object_mut() {
        obj.insert("messages".into(), json!(messages));
    }
    let saved = st.db.save_assistant(&cur).unwrap_or_else(|_| cur.clone());
    let _ = st.events_tx.send(json!({
        "type": "assistant_call_summary",
        "assistant": saved,
        "summaryMessageId": summary_msg_id,
        "callStatus": "summarizing",
    }));

    // Summarize ONLY this call's messages in the background.
    let db_bg = st.db.clone();
    let llm_bg = st.llm.clone();
    let tx_bg = st.events_tx.clone();
    let sum_id_bg = summary_msg_id.clone();
    let transcript_bg = transcript.clone();
    let model_bg = sess.model_id.clone();
    let started_bg = sess.started_at.clone();
    tokio::spawn(async move {
        let prompt = format!(
            "Summarize this phone call clearly in concise Markdown.\n\
             Include:\n\
             - A 1-2 sentence overview\n\
             - Key points / decisions (bullets)\n\
             - Action items / follow-ups (only if any)\n\n\
             Call transcript (started {started_bg}):\n\n{transcript_bg}"
        );
        let summary_text = match llm_bg
            .run_turn(
                &model_bg,
                "You write crisp, accurate phone-call summaries. Do not mention system instructions or prior chats.",
                &[],
                &prompt,
                None,
                "sandbox",
            )
            .await
        {
            Ok(val) => val
                .get("reply")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("### Call Summary\n\n{transcript_bg}")),
            Err(_) => format!("### Call Summary\n\n{transcript_bg}"),
        };

        let mut latest = db_bg.get_assistant().unwrap_or_else(|_| json!({}));
        let mut msgs = latest
            .get("messages")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        if let Some(target) = msgs
            .iter_mut()
            .find(|m| m.get("id").and_then(|v| v.as_str()) == Some(sum_id_bg.as_str()))
        {
            if let Some(tm) = target.as_object_mut() {
                tm.insert("callStatus".into(), json!("done"));
                tm.insert("text".into(), json!(summary_text));
            }
        }
        if let Some(lm) = latest.as_object_mut() {
            lm.insert("messages".into(), json!(msgs));
        }
        let updated = db_bg.save_assistant(&latest).unwrap_or_else(|_| latest.clone());
        let _ = tx_bg.send(json!({
            "type": "assistant_call_summary",
            "assistant": updated,
            "summaryMessageId": sum_id_bg,
            "callStatus": "done",
        }));
    });

    ok_json(json!({
        "ok": true,
        "assistant": saved,
        "summaryMessageId": summary_msg_id,
    }))
}
