use super::{err_json, ok_json, AppState, ASSISTANT_CHAT_ID};
use crate::workflows;
use axum::extract::{Path as AxPath, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};

// ── Assistant ────────────────────────────────────────────────────────────────
pub(super) async fn get_assistant(State(st): State<AppState>) -> Response {
    let assistant = st.db.get_assistant().unwrap_or_else(|_| json!({}));
    let memories = assistant.get("memories").cloned().unwrap_or_else(|| json!([]));
    let head_state = st.db.get_head_state().unwrap_or_else(|_| json!({ "northStar": "", "decisions": [], "checklist": [], "updatedAt": "" }));
    ok_json(json!({ "ok": true, "assistant": assistant, "memories": memories, "headState": head_state }))
}

pub(super) async fn get_assistant_state(State(st): State<AppState>) -> Response {
    match st.db.get_head_state() {
        Ok(head_state) => ok_json(json!({ "ok": true, "headState": head_state })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn clear_assistant_context(State(st): State<AppState>) -> Response {
    let _ = super::assistant_turn::abort_active_assistant_turn();
    st.llm.finish_active_turn_with(ASSISTANT_CHAT_ID, |_, _, _, _| {});
    let mut cur = st.db.get_assistant().unwrap_or_else(|_| json!({}));
    if let Some(cm) = cur.as_object_mut() {
        cm.insert("messages".into(), json!([]));
        cm.insert("compactSizeTokens".into(), json!(200_000));
    }
    let head_state = st
        .db
        .clear_head_state()
        .unwrap_or_else(|_| json!({ "northStar": "", "decisions": [], "checklist": [], "updatedAt": "" }));
    st.llm.clear_pending_wakes_for_chat(ASSISTANT_CHAT_ID);
    let _ = st.events_tx.send(json!({
        "type": "head_state_updated",
        "headState": head_state
    }));
    match st.db.save_assistant(&cur) {
        Ok(assistant) => {
            let memories = assistant.get("memories").cloned().unwrap_or_else(|| json!([]));
            ok_json(json!({ "ok": true, "assistant": assistant, "memories": memories, "headState": head_state }))
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn stop_assistant_sub_agent(
    State(st): State<AppState>,
    AxPath(agent_id): AxPath<String>,
) -> Response {
    let stopped = st.llm.stop_assistant_sub_agent(&agent_id);
    ok_json(json!({ "ok": true, "stopped": stopped, "agentId": agent_id }))
}

pub(super) async fn decide_assistant_approval(
    State(st): State<AppState>,
    AxPath(message_id): AxPath<String>,
    Json(body): Json<Value>,
) -> Response {
    let decision = body
        .get("decision")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_lowercase();
    if decision != "approved" && decision != "denied" {
        return err_json(
            StatusCode::BAD_REQUEST,
            "INVALID_DECISION",
            "Decision must be 'approved' or 'denied'.",
        );
    }
    let approval_id = body
        .get("approvalId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    static APPROVAL_LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    let _approval_guard = APPROVAL_LOCK
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await;

    let mut cur = match st.db.get_assistant() {
        Ok(a) => a,
        Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    };
    let Some(msgs) = cur.get_mut("messages").and_then(|v| v.as_array_mut()) else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Assistant message not found.");
    };
    let Some(msg_idx) = msgs
        .iter()
        .position(|m| m.get("id").and_then(|v| v.as_str()) == Some(message_id.as_str()))
    else {
        return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Assistant message not found.");
    };

    // Locate target approval either inside `approvals` array or legacy singular `approval`
    let (target_idx_opt, resolved_approval_id, kind, current_status, agent_req) = {
        let msg = &msgs[msg_idx];
        if let Some(arr) = msg.get("approvals").and_then(|v| v.as_array()) {
            let idx = if let Some(ref aid) = approval_id {
                arr.iter().position(|a| a.get("id").and_then(|v| v.as_str()) == Some(aid.as_str()))
            } else {
                arr.iter().position(|a| a.get("status").and_then(|v| v.as_str()) == Some("pending"))
            };
            let Some(i) = idx else {
                return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Approval request not found.");
            };
            let a = &arr[i];
            (
                Some(i),
                a.get("id").and_then(|v| v.as_str()).map(ToString::to_string),
                a.get("kind").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                a.get("status").and_then(|v| v.as_str()).unwrap_or("pending").to_string(),
                a.get("agentRequest").cloned(),
            )
        } else if let Some(a) = msg.get("approval").filter(|v| v.is_object()) {
            if let Some(ref aid) = approval_id {
                if a.get("id").and_then(|v| v.as_str()) != Some(aid.as_str()) {
                    return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "Approval request not found.");
                }
            }
            (
                None,
                a.get("id").and_then(|v| v.as_str()).map(ToString::to_string),
                a.get("kind").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                a.get("status").and_then(|v| v.as_str()).unwrap_or("pending").to_string(),
                a.get("agentRequest").cloned(),
            )
        } else {
            return err_json(StatusCode::NOT_FOUND, "NOT_FOUND", "No approval request on that message.");
        }
    };

    let remove_resolved_approval = |m: &mut Value, aid_opt: Option<&str>, fallback_idx: Option<usize>| {
        if let Some(mobj) = m.as_object_mut() {
            if fallback_idx.is_some() {
                if let Some(arr) = mobj.get_mut("approvals").and_then(|v| v.as_array_mut()) {
                    if let Some(aid) = aid_opt {
                        arr.retain(|a| a.get("id").and_then(|v| v.as_str()) != Some(aid));
                    } else if let Some(i) = fallback_idx {
                        if i < arr.len() {
                            arr.remove(i);
                        }
                    }
                    if arr.is_empty() {
                        mobj.remove("approvals");
                    }
                }
            } else {
                mobj.remove("approval");
            }
        }
    };

    if current_status == "spawning" {
        return err_json(
            StatusCode::CONFLICT,
            "APPROVAL_IN_PROGRESS",
            "This approval request is already being processed.",
        );
    }

    if current_status != "pending" {
        if let Some(m) = cur
            .get_mut("messages")
            .and_then(|v| v.as_array_mut())
            .and_then(|arr| arr.get_mut(msg_idx))
        {
            remove_resolved_approval(m, resolved_approval_id.as_deref(), target_idx_opt);
        }
        let assistant = st.db.save_assistant(&cur).unwrap_or(cur);
        return ok_json(json!({ "ok": true, "assistant": assistant, "subAgent": Value::Null }));
    }

    if decision == "approved" && kind == "spawn_sub_agent" {
        let Some(req) = agent_req else {
            return err_json(
                StatusCode::BAD_REQUEST,
                "INVALID_APPROVAL",
                "Missing agentRequest payload.",
            );
        };
        // Atomically claim the approval as "spawning" before spawning so concurrent clicks cannot double-spawn.
        let claimed_aid = resolved_approval_id.clone();
        if let Some(m) = cur
            .get_mut("messages")
            .and_then(|v| v.as_array_mut())
            .and_then(|arr| arr.get_mut(msg_idx))
        {
            if let Some(arr) = m.get_mut("approvals").and_then(|v| v.as_array_mut()) {
                if let Some(item) = arr.iter_mut().find(|a| {
                    claimed_aid
                        .as_deref()
                        .map(|id| a.get("id").and_then(|v| v.as_str()) == Some(id))
                        .unwrap_or(true)
                }) {
                    if let Some(ao) = item.as_object_mut() {
                        ao.insert("status".into(), json!("spawning"));
                    }
                }
            } else if let Some(ao) = m.get_mut("approval").and_then(|v| v.as_object_mut()) {
                ao.insert("status".into(), json!("spawning"));
            }
        }
        let _ = st.db.save_assistant(&cur);
        let mut saved_assistant: Option<Value> = None;
        let aid_ref = resolved_approval_id.clone();
        let spawn_res = st
            .llm
            .prepare_and_spawn_assistant_agent(&req, resolved_approval_id.as_deref(), |snap| {
            let mut latest = st.db.get_assistant()?;
            let lmsgs = latest
                .get_mut("messages")
                .and_then(|v| v.as_array_mut())
                .ok_or_else(|| "Assistant messages missing.".to_string())?;
            let m = lmsgs
                .iter_mut()
                .find(|m| m.get("id").and_then(|v| v.as_str()) == Some(message_id.as_str()))
                .ok_or_else(|| "Assistant message not found.".to_string())?;
            remove_resolved_approval(m, aid_ref.as_deref(), target_idx_opt);
            if let Some(mobj) = m.as_object_mut() {
                let mut subs = mobj
                    .get("subAgents")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                subs.push(snap.clone());
                mobj.insert("subAgents".into(), json!(subs));
            }
            let persisted = st.db.save_assistant(&latest)?;
            saved_assistant = Some(persisted);
            Ok(())
        });
        return match spawn_res {
            Ok(snap) => {
                let assistant = saved_assistant
                    .or_else(|| st.db.get_assistant().ok())
                    .unwrap_or(cur);
                ok_json(json!({ "ok": true, "assistant": assistant, "subAgent": snap }))
            }
            Err(e) => {
                if let Ok(mut rev) = st.db.get_assistant() {
                    if let Some(m) = rev
                        .get_mut("messages")
                        .and_then(|v| v.as_array_mut())
                        .and_then(|arr| arr.iter_mut().find(|m| m.get("id").and_then(|v| v.as_str()) == Some(message_id.as_str())))
                    {
                        if let Some(arr) = m.get_mut("approvals").and_then(|v| v.as_array_mut()) {
                            if let Some(item) = arr.iter_mut().find(|a| {
                                claimed_aid
                                    .as_deref()
                                    .map(|id| a.get("id").and_then(|v| v.as_str()) == Some(id))
                                    .unwrap_or(true)
                            }) {
                                if let Some(ao) = item.as_object_mut() {
                                    ao.insert("status".into(), json!("pending"));
                                }
                            }
                        } else if let Some(ao) = m.get_mut("approval").and_then(|v| v.as_object_mut()) {
                            ao.insert("status".into(), json!("pending"));
                        }
                    }
                    let _ = st.db.save_assistant(&rev);
                }
                err_json(StatusCode::BAD_REQUEST, "SPAWN_FAILED", e)
            }
        };
    }

    let _ = decision;
    if let Some(m) = cur
        .get_mut("messages")
        .and_then(|v| v.as_array_mut())
        .and_then(|arr| arr.get_mut(msg_idx))
    {
        remove_resolved_approval(m, resolved_approval_id.as_deref(), target_idx_opt);
    }
    match st.db.save_assistant(&cur) {
        Ok(assistant) => ok_json(json!({ "ok": true, "assistant": assistant, "subAgent": Value::Null })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn patch_assistant(State(st): State<AppState>, Json(patch): Json<Value>) -> Response {
    let mut cur = st.db.get_assistant().unwrap_or_else(|_| json!({}));
    if let (Some(cm), Some(pm)) = (cur.as_object_mut(), patch.as_object()) {
        for (k, v) in pm {
            if k != "id" && k != "memories" && k != "compactSizeTokens" {
                cm.insert(k.clone(), v.clone());
            }
        }
        cm.insert("compactSizeTokens".into(), json!(200_000));
        if cm.get("mode").and_then(|v| v.as_str()) == Some("compact") {
            cm.insert("mode".into(), json!("task"));
        }
        if let Some(r) = pm.get("reasoning").cloned() {
            cm.insert("reasoningEffort".into(), r);
        } else if let Some(r) = pm.get("reasoningEffort").cloned() {
            cm.insert("reasoning".into(), r);
        }
        cm.remove("maxSubAgents");
        cm.remove("webCrawlerModelId");
        cm.remove("webCrawlerReasoning");
    }
    match st.db.save_assistant(&cur) {
        Ok(assistant) => {
            let memories = assistant.get("memories").cloned().unwrap_or_else(|| json!([]));
            ok_json(json!({ "ok": true, "assistant": assistant, "memories": memories }))
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn add_assistant_memory(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let tier = body.get("tier").and_then(|v| v.as_str()).unwrap_or("preference");
    let title = body.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let content = body.get("content").and_then(|v| v.as_str()).unwrap_or("");
    let pinned = body.get("pinned").and_then(|v| v.as_bool());
    match st.db.add_assistant_memory_dedup(tier, title, content, pinned) {
        Ok((entry_opt, memories)) => {
            let assistant = st.db.get_assistant().unwrap_or_else(|_| json!({}));
            let memory = entry_opt.unwrap_or_else(|| memories.first().cloned().unwrap_or_else(|| json!({})));
            workflows::dispatch_app_event(
                st.db.clone(),
                st.llm.clone(),
                st.events_tx.clone(),
                "memory_saved",
                json!({ "scope": "assistant", "memory": memory, "output": content }),
            );
            ok_json(json!({ "ok": true, "memory": memory, "memories": memories, "assistant": assistant }))
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn delete_assistant_memory(State(st): State<AppState>, AxPath(mem_id): AxPath<String>) -> Response {
    match st.db.delete_assistant_memory_by_id(&mem_id) {
        Ok((deleted, memories)) => {
            let assistant = st.db.get_assistant().unwrap_or_else(|_| json!({}));
            ok_json(json!({ "ok": true, "deleted": deleted, "memories": memories, "assistant": assistant }))
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

pub(super) async fn edit_assistant_memory(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let tier = crate::db::ZetoDb::normalize_memory_tier(
        body.get("tier").and_then(|v| v.as_str()).unwrap_or("preference"),
    );
    let instruction = body
        .get("instruction")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if instruction.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY", "Instruction cannot be empty.");
    }
    let model_id = st
        .db
        .get_assistant()
        .ok()
        .and_then(|a| a.get("modelId").and_then(|v| v.as_str()).map(ToString::to_string))
        .unwrap_or_default();
    match st.llm.apply_memory_edit_instruction(&model_id, tier, instruction).await {
        Ok((summary, memories)) => {
            ok_json(json!({ "ok": true, "tier": tier, "summary": summary, "memories": memories }))
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "MEMORY_EDIT_ERROR", e),
    }
}

pub(super) async fn get_tts_status(State(st): State<AppState>) -> Response {
    let voice_id = st
        .db
        .get_assistant()
        .ok()
        .and_then(|a| a.get("voiceId").and_then(|v| v.as_str()).map(ToString::to_string));
    ok_json(crate::tts::status(&st.db.data_dir, voice_id.as_deref()))
}

pub(super) async fn install_tts(State(st): State<AppState>) -> Response {
    let data_dir = st.db.data_dir.clone();
    let events_tx = st.events_tx.clone();
    let voice_id = st
        .db
        .get_assistant()
        .ok()
        .and_then(|a| a.get("voiceId").and_then(|v| v.as_str()).map(ToString::to_string));
    if crate::tts::is_installed(&data_dir) {
        return ok_json(crate::tts::status(&data_dir, voice_id.as_deref()));
    }
    if crate::tts::begin_download(Some(&events_tx)) {
        tokio::spawn(async move {
            let _ = crate::tts::run_marked_install(data_dir, Some(events_tx)).await;
        });
    }
    ok_json(crate::tts::status(&st.db.data_dir, voice_id.as_deref()))
}

pub(super) async fn speak_tts(State(st): State<AppState>, Json(body): Json<Value>) -> Response {
    let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
    if text.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "EMPTY", "Text cannot be empty.");
    }
    let voice_id = body
        .get("voiceId")
        .and_then(|v| v.as_str())
        .map(ToString::to_string)
        .or_else(|| {
            st.db
                .get_assistant()
                .ok()
                .and_then(|a| a.get("voiceId").and_then(|v| v.as_str()).map(ToString::to_string))
        });
    let speed = body.get("speed").and_then(|v| v.as_f64()).map(|s| s as f32);
    match crate::tts::synthesize_wav(st.db.data_dir.clone(), voice_id.as_deref(), text, speed).await
    {
        Ok((wav, voice)) => {
            let mut resp = Response::new(axum::body::Body::from(wav));
            *resp.status_mut() = StatusCode::OK;
            let hdrs = resp.headers_mut();
            hdrs.insert(
                axum::http::header::CONTENT_TYPE,
                axum::http::HeaderValue::from_static("audio/wav"),
            );
            if let Ok(hv) = axum::http::HeaderValue::from_str(voice.id) {
                hdrs.insert("x-zeto-voice", hv);
            }
            resp
        }
        Err(e) if e == "TTS_NOT_INSTALLED" => err_json(
            StatusCode::CONFLICT,
            "TTS_NOT_INSTALLED",
            "Phonon 31M voices are not downloaded yet.",
        ),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "TTS_ERROR", e),
    }
}