//! Support for the provider round loops in `turn_stream_providers`: tool waves,
//! retried sends, halting, and the notes added after a round of tools.

use super::output_limits::{add_cut_off_note, rejected_call, CutOff};
use super::project_instructions::ProjectInstructions;
use super::retry::{send_with_retry, ProviderReply, RetryPolicy, SendError};
use super::round_policy::{notice_step, Halt, ToolRounds, EMPTY_CLOSING_REPLY};
use super::turn_recovery::did_real_work;
use super::turn_stream_providers::{StreamTurnParams, StreamTurnState};
use super::*;

/// The parts of a running turn that the loop helpers report into.
pub(super) struct TurnReport<'a> {
    pub chat_id: &'a str,
    pub tx: &'a tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    pub executed_steps: &'a mut Vec<Value>,
}

fn is_voice_call_allowed_tool(name: &str) -> bool {
    matches!(
        name,
        "list_agents"
            | "ask_agent"
            | "get_sub_agent_status"
            | "spawn_sub_agent"
            | "list_available_models"
            | "set_assistant_voice"
            | "end_voice_call"
            | "list_memories"
            | "search_memories"
            | "save_memory"
    )
}

pub(super) fn filter_voice_call_spec(spec: Value, provider_kind: &str) -> Value {
    match provider_kind {
        "gemini" => {
            if let Some(arr) = spec.pointer("/0/functionDeclarations").and_then(|v| v.as_array()) {
                let kept: Vec<Value> = arr
                    .iter()
                    .filter(|f| f.get("name").and_then(|v| v.as_str()).map(is_voice_call_allowed_tool).unwrap_or(false))
                    .cloned()
                    .collect();
                json!([{ "functionDeclarations": kept }])
            } else {
                spec
            }
        }
        "anthropic" => {
            if let Some(arr) = spec.as_array() {
                let kept: Vec<Value> = arr
                    .iter()
                    .filter(|f| f.get("name").and_then(|v| v.as_str()).map(is_voice_call_allowed_tool).unwrap_or(false))
                    .cloned()
                    .collect();
                json!(kept)
            } else {
                spec
            }
        }
        _ => {
            if let Some(arr) = spec.as_array() {
                let kept: Vec<Value> = arr
                    .iter()
                    .filter(|f| f.pointer("/function/name").and_then(|v| v.as_str()).map(is_voice_call_allowed_tool).unwrap_or(false))
                    .cloned()
                    .collect();
                json!(kept)
            } else {
                spec
            }
        }
    }
}

impl LlmService {
    /// Runs the turn on the primary model and, when it failed before doing anything
    /// (retries included), once more on the fallback model. Returns the model used, and
    /// with a failure the model that was running when it happened.
    pub(super) async fn stream_with_fallback(
        &self,
        params: &StreamTurnParams<'_>,
        msgs: Vec<Value>,
        state: &mut StreamTurnState<'_>,
        fallback: impl FnOnce() -> Option<(Value, String)> + Send,
    ) -> Result<String, (String, String)> {
        let active_model = params.active_model;
        let Err(primary_err) = self.stream_provider_turn(params, msgs.clone(), state).await else {
            return Ok(active_model.to_string());
        };
        let can_fallback = !primary_err.starts_with(VISION_NOT_SUPPORTED_CODE)
            && !did_real_work(state.full_reply, state.executed_steps);
        let Some((fb_prov, fb_resolved)) = (if can_fallback { fallback() } else { None }) else {
            return Err((active_model.to_string(), primary_err));
        };
        let field = |key: &str| fb_prov.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let fb_kind = fb_prov.get("provider").and_then(|v| v.as_str()).unwrap_or("openai").to_string();
        let fb_endpoint = field("endpoint").trim_end_matches('/').to_string();
        let fb_key = field("apiKey").trim().to_string();
        let fb_step = json!({
            "id": format!("step-fb-{}", uuid::Uuid::new_v4().simple()),
            "kind": "tool",
            "label": format!("Switched to fallback model {fb_resolved}"),
            "detail": format!("Primary {active_model} failed: {}", primary_err.chars().take(160).collect::<String>()),
            "duration": "0ms"
        });
        let _ = params.tx.send(("step".to_string(), fb_step.clone()));
        state.full_thinking.clear();
        state.executed_steps.push(fb_step);
        let fb_params = StreamTurnParams {
            active_model: &fb_resolved,
            kind: &fb_kind,
            endpoint: &fb_endpoint,
            api_key: &fb_key,
            ..*params
        };
        match self.stream_provider_turn(&fb_params, msgs, state).await {
            Ok(()) => Ok(fb_resolved),
            Err(e) => Err((fb_resolved, e)),
        }
    }

    pub(super) fn emit_turn_step(&self, report: &mut TurnReport<'_>, step: Value) {
        self.record_active_step(report.chat_id, &step);
        let _ = report.tx.send(("step".to_string(), step.clone()));
        report.executed_steps.push(step);
    }

    /// Sends one provider request under the retry policy. `Ok(None)` means Stop or
    /// emergency pause ended a backoff wait and the turn must end quietly.
    pub(super) async fn send_turn_request(
        &self,
        report: &mut TurnReport<'_>,
        policy: &RetryPolicy,
        model: &str,
        full_reply: &mut String,
        request: impl Fn() -> reqwest::RequestBuilder + Send,
    ) -> Result<Option<ProviderReply>, String> {
        let tx = report.tx;
        let sent = send_with_retry(
            policy,
            request,
            || Halt::check(tx.is_closed()).is_some(),
            |line| self.emit_turn_step(report, notice_step(&line, model)),
        )
        .await;
        match sent {
            Ok(reply) => Ok(Some(reply)),
            Err(SendError::Failed(e)) => Err(e),
            Err(SendError::Cancelled(why)) => {
                let halt = Halt::check(tx.is_closed()).unwrap_or(Halt::Stopped);
                self.halt_turn(report, halt, &why, full_reply);
                Ok(None)
            }
        }
    }

    /// Ends a turn early on Stop or emergency pause, leaving a visible reason.
    pub(super) fn halt_turn(&self, report: &mut TurnReport<'_>, halt: Halt, detail: &str, full_reply: &mut String) {
        self.emit_turn_step(report, notice_step(halt.note(), detail));
        close_reply(report.tx, full_reply, halt.note());
        let dismissed = self.dismiss_unanswered_mid_questions(report.chat_id);
        if !dismissed.is_empty() {
            let _ = report.tx.send(("questions_dismissed".to_string(), json!({ "ids": dismissed })));
        }
    }

    /// Text to add after a round's tool results: newly relevant project
    /// instructions and any round-limit or repeated-call warning.
    pub(super) fn after_tool_round(
        &self,
        report: &mut TurnReport<'_>,
        rounds: &mut ToolRounds,
        instructions: &mut ProjectInstructions,
        round: usize,
        calls: &[(String, Value)],
        results: &[(Value, Value)],
    ) -> Option<String> {
        let results: Vec<Value> = results.iter().map(|(r, _)| r.clone()).collect();
        let (note, step) = round_note(rounds, instructions, round, calls, &results);
        if let Some(step) = step {
            self.emit_turn_step(report, step);
        }
        note
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn dispatch_main_tools_wave(
        &self,
        calls: &[(String, Value)],
        // Per call: why it must not run, or `None`.
        rejected: &[Option<&'static str>],
        chat_id: &str,
        groupie_id: Option<&str>,
        active_model: &str,
        workspace_path: Option<&str>,
        permission_level: &str,
        browser_enabled: bool,
        computer_enabled: bool,
        tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
        executed_steps: &mut Vec<Value>,
    ) -> Vec<(Value, Value)> {
        let mut results: Vec<(Value, Value)> = Vec::with_capacity(calls.len());
        let mut i = 0;
        while i < calls.len() {
            let refused = |i: usize| rejected.get(i).copied().flatten();
            if let Some(why) = refused(i) {
                let (result, step) = rejected_call(&calls[i].0, why);
                self.record_active_step(chat_id, &step);
                let _ = tx.send(("step".to_string(), step.clone()));
                executed_steps.push(step.clone());
                results.push((result, step));
                i += 1;
            } else if is_parallel_safe_tool(&calls[i].0, &calls[i].1) {
                let start = i;
                while i < calls.len() && refused(i).is_none() && is_parallel_safe_tool(&calls[i].0, &calls[i].1) {
                    i += 1;
                }
                let slice = &calls[start..i];
                let mut wave_act = activity_for_tool(&slice[0].0, &slice[0].1);
                if slice.len() > 1 {
                    if let Some(m) = wave_act.as_object_mut() {
                        let base = m.get("label").and_then(|v| v.as_str()).unwrap_or("Working…").trim_end_matches('…');
                        m.insert("label".into(), json!(format!("{base} (+{} more)…", slice.len() - 1)));
                    }
                }
                let _ = tx.send(("activity".to_string(), wave_act));
                let wave = if slice.len() == 1 {
                    let (tname, targs) = &slice[0];
                    vec![
                        self.dispatch_main_tool(
                            tname,
                            targs,
                            chat_id,
                            groupie_id,
                            active_model,
                            workspace_path,
                            permission_level,
                            browser_enabled,
                            computer_enabled,
                            tx,
                        )
                        .await,
                    ]
                } else {
                    futures_util::future::join_all(slice.iter().map(|(tname, targs)| {
                        self.dispatch_main_tool(
                            tname,
                            targs,
                            chat_id,
                            groupie_id,
                            active_model,
                            workspace_path,
                            permission_level,
                            browser_enabled,
                            computer_enabled,
                            tx,
                        )
                    }))
                    .await
                };
                let _ = tx.send(("activity".to_string(), json!({ "clear": true })));
                for (tool_res, step_json) in wave {
                    self.record_active_step(chat_id, &step_json);
                    let _ = tx.send(("step".to_string(), step_json.clone()));
                    executed_steps.push(step_json.clone());
                    results.push((tool_res, step_json));
                }
            } else {
                let (tname, targs) = &calls[i];
                if let Some(halt) = Halt::check(tx.is_closed()) {
                    results.push((json!({ "ok": false, "skipped": true, "error": halt.note() }), Value::Null));
                    i += 1;
                    continue;
                }
                let _ = tx.send(("activity".to_string(), activity_for_tool(tname, targs)));
                let (tool_res, step_json) = self
                    .dispatch_main_tool(
                        tname,
                        targs,
                        chat_id,
                        groupie_id,
                        active_model,
                        workspace_path,
                        permission_level,
                        browser_enabled,
                        computer_enabled,
                        tx,
                    )
                    .await;
                let _ = tx.send(("activity".to_string(), json!({ "clear": true })));
                self.record_active_step(chat_id, &step_json);
                let _ = tx.send(("step".to_string(), step_json.clone()));
                executed_steps.push(step_json.clone());
                results.push((tool_res, step_json));
                i += 1;
            }
        }
        results
    }
}

/// The note to append after a round's tool results, plus the visible step for a warning.
pub(super) fn round_note(
    rounds: &mut ToolRounds,
    instructions: &mut ProjectInstructions,
    round: usize,
    calls: &[(String, Value)],
    results: &[Value],
) -> (Option<String>, Option<Value>) {
    let mut notes: Vec<String> = instructions.nested_block(calls).into_iter().collect();
    let notice = rounds.after_tools(round, calls, results);
    let step = notice.map(|n| {
        notes.push(n.note);
        n.step
    });
    ((!notes.is_empty()).then(|| notes.join("\n\n")), step)
}

/// Guarantees the user sees a closing line when the model produced none.
pub(super) fn close_reply(
    tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    full_reply: &mut String,
    fallback: &str,
) {
    if full_reply.trim().is_empty() {
        full_reply.push_str(fallback);
        let _ = tx.send(("token".to_string(), json!({ "delta": fallback })));
    }
}

/// Says so under an answer that hit a limit, instead of presenting it as complete.
pub(super) fn note_cut_off(
    tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    full_reply: &mut String,
    cut: Option<CutOff>,
) {
    if let Some(added) = add_cut_off_note(full_reply, cut) {
        let _ = tx.send(("token".to_string(), json!({ "delta": added })));
    }
}

pub(super) fn close_without_tools(
    tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    full_reply: &mut String,
) {
    close_reply(tx, full_reply, EMPTY_CLOSING_REPLY);
}
