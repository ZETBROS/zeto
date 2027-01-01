use super::output_limits::{
    add_cut_off_note, cut_off, max_tokens_for, parse_call_args, rejected_call, relimit, whole_call_rejection,
    CallShape, CutOff, Relimit,
};
use super::project_instructions::{insert_into_system, ProjectInstructions};
use super::retry::{send_with_retry, ProviderReply, SendError};
use super::round_policy::{notice_step, sub_agent_rounds, Halt, ToolRounds, EMPTY_CLOSING_REPLY};
use super::transcript_repair::should_recover_overflow;
use super::turn_recovery::{completed_summary, did_real_work, provider_error, trim_for_overflow};
use super::turn_support::round_note;
use super::*;

/// Closes a sub-agent run that Stop or emergency pause ended early.
fn halt_sub_agent(halt: Halt, record_step: &impl Fn(Value, &str), final_text: &mut String) {
    if !final_text.is_empty() {
        final_text.push_str("\n\n");
    }
    final_text.push_str(halt.note());
    record_step(notice_step(halt.note(), "No further tools were run."), final_text);
}

impl LlmService {
    fn sub_agent_halt(&self, chat_id: &str, agent_id: &str) -> Option<Halt> {
        let stopped = self
            .active_turns
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(chat_id)
            .is_some_and(|st| st.sub_agents.iter().any(|s| s.id == agent_id && s.status == "stopped"));
        Halt::check(stopped)
    }

    /// Keeps a failed run's partial text and lists what it had done in the error.
    fn sub_agent_failure(
        &self,
        chat_id: &str,
        agent_id: &str,
        error: String,
        record_step: &impl Fn(Value, &str),
        partial: &str,
    ) -> String {
        let steps = self
            .active_turns
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(chat_id)
            .and_then(|st| st.sub_agents.iter().find(|s| s.id == agent_id).map(|s| s.steps.clone()))
            .unwrap_or_default();
        if did_real_work(partial, &steps) {
            record_step(notice_step("The run stopped early; work so far is kept", &error), partial);
        }
        format!("{error}{}", completed_summary(&steps))
    }

    /// Sends one sub-agent provider request under the retry policy. `Ok(None)` means
    /// Stop or emergency pause ended a backoff wait.
    async fn send_sub_agent_request(
        &self,
        chat_id: &str,
        agent_id: &str,
        model_id: &str,
        record_step: &(impl Fn(Value, &str) + Sync),
        partial: &str,
        request: impl Fn() -> reqwest::RequestBuilder + Send,
    ) -> Result<Option<ProviderReply>, String> {
        let sent = send_with_retry(
            &self.retry_policy,
            request,
            || self.sub_agent_halt(chat_id, agent_id).is_some(),
            |line| record_step(notice_step(&line, model_id), partial),
        )
        .await;
        match sent {
            Ok(reply) => Ok(Some(reply)),
            Err(SendError::Failed(e)) => Err(e),
            Err(SendError::Cancelled(_)) => Ok(None),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn run_sub_agent_loop(
        &self,
        chat_id: &str,
        groupie_id: Option<&str>,
        agent_id: &str,
        agent_name: &str,
        agent_chat_id: Option<&str>,
        prov: Value,
        model_id: &str,
        reasoning_effort: &str,
        system_prompt: &str,
        question: &str,
        allow_tools: bool,
        workspace_path: Option<&str>,
        permission_level: &str,
        main_model: &str,
        tx: tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    ) {
        let started = Instant::now();
        let kind = prov.get("provider").and_then(|v| v.as_str()).unwrap_or("openai");
        let endpoint = prov
            .get("endpoint")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim_end_matches('/');
        let api_key = prov.get("apiKey").and_then(|v| v.as_str()).unwrap_or("").trim();

        let mut full_system = system_prompt.to_string();
        let mut instructions = if allow_tools {
            ProjectInstructions::new(workspace_path, permission_level, None)
        } else {
            ProjectInstructions::default()
        };
        if let Some(block) = instructions.root_block() {
            insert_into_system(&mut full_system, &block);
        }
        let mut rounds = ToolRounds::new(sub_agent_rounds(
            &self.db.get_ui_settings().unwrap_or_else(|_| json!({})),
        ));
        let can_write = crate::permissions::PermissionLevel::parse(permission_level)
            != crate::permissions::PermissionLevel::Sandbox;
        let is_ma_agent = chat_id == "head-assistant";
        let browser_enabled = if is_ma_agent {
            self.db
                .get_ui_settings()
                .ok()
                .and_then(|s| s.get("browserSkillEnabled").and_then(|v| v.as_bool()))
                .unwrap_or(true)
        } else {
            false
        };

        let record_step = |step_val: Value, partial: &str| {
            let mut sync_payload: Option<(Vec<Value>, String)> = None;
            let in_active = {
                let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(st) = map.get_mut(chat_id) {
                    if let Some(sa) = st.sub_agents.iter_mut().find(|s| s.id == agent_id) {
                        if sa.status == "stopped" {
                            return;
                        }
                        sa.steps.push(step_val.clone());
                        if !partial.trim().is_empty() {
                            sa.reply = partial.to_string();
                        }
                        if agent_chat_id.is_some() {
                            sync_payload = Some((sa.steps.clone(), sa.reply.clone()));
                        }
                        let _ = tx.send(("sub_agent".to_string(), sa.to_json()));
                    }
                    true
                } else {
                    false
                }
            };
            if !in_active {
                let partial_owned = partial.to_string();
                if let Some(snap) = self.update_sub_agent_in_db(chat_id, agent_id, |slot| {
                    if let Some(obj) = slot.as_object_mut() {
                        let mut steps = obj.get("steps").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                        steps.push(step_val.clone());
                        obj.insert("steps".into(), json!(steps));
                        if !partial_owned.trim().is_empty() {
                            obj.insert("reply".into(), json!(partial_owned));
                        }
                    }
                }) {
                    if agent_chat_id.is_some() {
                        let st_vec = snap.get("steps").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                        let rep_s = snap.get("reply").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        sync_payload = Some((st_vec, rep_s));
                    }
                    let _ = self.events_tx.send(json!({
                        "type": "sub_agent_updated",
                        "chatId": chat_id,
                        "subAgent": snap
                    }));
                }
            }
            if let (Some(acid), Some((steps_c, reply_c))) = (agent_chat_id, sync_payload) {
                self.sync_agent_chat_in_db(acid, "running", agent_name, model_id, &steps_c, &reply_c, None, None);
            }
        };

        let timed_question = format!("[{}] {question}", now_local_stamp());
        let result: Result<String, String> = match kind {
            "gemini" => {
                let mut contents = vec![json!({ "role": "user", "parts": [{ "text": timed_question }] })];
                let tools_spec = sub_agent_gemini_tools_spec(allow_tools, can_write, is_ma_agent, browser_enabled);
                let url = format!("{endpoint}/models/{model_id}:generateContent");
                let mut final_text = String::new();
                let mut err_res: Option<String> = None;

                'rounds: for round in 0..rounds.max() {
                    if let Some(halt) = self.sub_agent_halt(chat_id, agent_id) {
                        halt_sub_agent(halt, &record_step, &mut final_text);
                        break;
                    }
                    let allow_round_tools = rounds.allows_tools(round);
                    let mut trimmed = false;
                    let parsed: Value = loop {
                        let mut body = json!({
                            "systemInstruction": { "parts": [{ "text": full_system }] },
                            "contents": super::transcript_repair::apply_hygiene_and_repair(&contents, "gemini")
                        });
                        if allow_round_tools {
                            body.as_object_mut().unwrap().insert("tools".into(), tools_spec.clone());
                        }
                        if !reasoning_effort.is_empty() {
                            let tcfg = match reasoning_effort {
                                "off" | "none" => json!({ "thinkingBudget": 0 }),
                                "low" => json!({ "thinkingBudget": 1024 }),
                                "high" => json!({ "thinkingBudget": 16384 }),
                                "max" | "xhigh" => json!({ "thinkingBudget": 24576 }),
                                _ => json!({ "thinkingBudget": 8192 }),
                            };
                            body.as_object_mut()
                                .unwrap()
                                .insert("generationConfig".into(), json!({ "thinkingConfig": tcfg }));
                        }
                        let send_gemini = |b: &Value| self.http.post(&url).header("x-goog-api-key", api_key).json(b);
                        let mut sent = self
                            .send_sub_agent_request(chat_id, agent_id, model_id, &record_step, &final_text, || send_gemini(&body))
                            .await;
                        if matches!(&sent, Ok(Some(r)) if r.status() == 400) && body.get("generationConfig").is_some() {
                            body.as_object_mut().unwrap().remove("generationConfig");
                            sent = self
                                .send_sub_agent_request(chat_id, agent_id, model_id, &record_step, &final_text, || send_gemini(&body))
                                .await;
                        }
                        match sent {
                            Ok(Some(ProviderReply::Success(reply))) => break reply.into_json(),
                            Ok(Some(ProviderReply::Failed { status, body: raw })) => {
                                let parsed: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
                                let msg = parsed.pointer("/error/message").and_then(|v| v.as_str()).unwrap_or(&raw);
                                if round > 0 && !trimmed && should_recover_overflow(status, msg) {
                                    if let Some(step) = trim_for_overflow(&mut contents) {
                                        record_step(step, &final_text);
                                        trimmed = true;
                                        continue;
                                    }
                                }
                                err_res = Some(provider_error("Gemini ", status, msg));
                                break 'rounds;
                            }
                            Ok(None) => {
                                halt_sub_agent(self.sub_agent_halt(chat_id, agent_id).unwrap_or(Halt::Stopped), &record_step, &mut final_text);
                                break 'rounds;
                            }
                            Err(e) => {
                                err_res = Some(e);
                                break 'rounds;
                            }
                        }
                    };
                    let parts = parsed
                        .pointer("/candidates/0/content/parts")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();
                    let cut = cut_off(&parsed);
                    let ends_in_call = parts.last().is_some_and(|p| p.get("functionCall").is_some());
                    let mut calls: Vec<(String, Value)> = Vec::new();
                    let mut model_parts: Vec<Value> = Vec::new();
                    let mut text_parts: Vec<String> = Vec::new();
                    for p in parts {
                        if let Some(fc) = p.get("functionCall") {
                            let fn_name = fc.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let fn_args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                            if !fn_name.is_empty() {
                                model_parts.push(p);
                                calls.push((fn_name, fn_args));
                            }
                        } else if !p.get("thought").and_then(|v| v.as_bool()).unwrap_or(false) {
                            if let Some(t) = p.get("text").and_then(|v| v.as_str()) {
                                if !t.trim().is_empty() {
                                    text_parts.push(t.to_string());
                                }
                            }
                        }
                    }
                    if !text_parts.is_empty() {
                        let joined = text_parts.join("\n");
                        if !final_text.is_empty() {
                            final_text.push_str("\n\n");
                        }
                        final_text.push_str(joined.trim());
                    }
                    if calls.is_empty() {
                        add_cut_off_note(&mut final_text, cut);
                        break;
                    }
                    if !allow_round_tools {
                        if final_text.is_empty() {
                            final_text.push_str(EMPTY_CLOSING_REPLY);
                        }
                        add_cut_off_note(&mut final_text, cut);
                        break;
                    }
                    contents.push(json!({ "role": "model", "parts": model_parts }));
                    let mut fn_resps: Vec<Value> = Vec::new();
                    let mut results: Vec<Value> = Vec::new();
                    for (i, (fname, fargs)) in calls.iter().enumerate() {
                        if self.sub_agent_halt(chat_id, agent_id).is_some() {
                            break;
                        }
                        let (tres, sjson) = match whole_call_rejection(cut, ends_in_call && i + 1 == calls.len()) {
                            Some(why) => rejected_call(fname, why),
                            None => {
                                self.execute_sub_agent_tool(fname, fargs, chat_id, groupie_id, agent_id, agent_name, agent_chat_id, workspace_path, permission_level, allow_tools, can_write, browser_enabled, main_model, &tx)
                                    .await
                            }
                        };
                        record_step(sjson, &final_text);
                        results.push(tres.clone());
                        fn_resps.push(json!({ "functionResponse": { "name": fname, "response": tres } }));
                    }
                    let (note, step) = round_note(&mut rounds, &mut instructions, round, &calls, &results);
                    if let Some(step) = step {
                        record_step(step, &final_text);
                    }
                    if let Some(note) = note {
                        fn_resps.push(json!({ "text": note }));
                    }
                    contents.push(json!({ "role": "user", "parts": fn_resps }));
                }
                match err_res {
                    Some(e) => Err(self.sub_agent_failure(chat_id, agent_id, e, &record_step, &final_text)),
                    None => Ok(final_text),
                }
            }
            "anthropic" => {
                let mut ant_msgs = vec![json!({ "role": "user", "content": timed_question })];
                let tools_spec = sub_agent_anthropic_tools_spec(allow_tools, can_write, is_ma_agent, browser_enabled);
                let mut final_text = String::new();
                let mut err_res: Option<String> = None;

                let mut output_limit = max_tokens_for(model_id, CallShape::NonStreaming);

                'rounds: for round in 0..rounds.max() {
                    if let Some(halt) = self.sub_agent_halt(chat_id, agent_id) {
                        halt_sub_agent(halt, &record_step, &mut final_text);
                        break;
                    }
                    let allow_round_tools = rounds.allows_tools(round);
                    let mut trimmed = false;
                    let (mut max_tokens, mut relimited) = (output_limit, false);
                    let parsed: Value = loop {
                        let mut body = build_anthropic_cached_request(
                            model_id,
                            max_tokens,
                            false,
                            &full_system,
                            &super::transcript_repair::apply_hygiene_and_repair(&ant_msgs, "anthropic"),
                            Some(&tools_spec),
                        );
                        if !allow_round_tools && body.get("tools").is_some() {
                            body["tool_choice"] = json!({ "type": "none" });
                        }
                        let request = || {
                            self.http_patient
                                .post(format!("{endpoint}/messages"))
                                .header("x-api-key", api_key)
                                .header("anthropic-version", "2023-06-01")
                                .json(&body)
                        };
                        let sent = self
                            .send_sub_agent_request(chat_id, agent_id, model_id, &record_step, &final_text, request)
                            .await;
                        match sent {
                            Ok(Some(ProviderReply::Success(reply))) => break reply.into_json(),
                            Ok(Some(ProviderReply::Failed { status, body: raw })) => {
                                let parsed: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
                                let msg = parsed.pointer("/error/message").and_then(|v| v.as_str()).unwrap_or(&raw);
                                if let Some(smaller) = relimit(status, msg, max_tokens).filter(|_| !relimited) {
                                    if let Relimit::Model(limit) = smaller {
                                        output_limit = limit;
                                    }
                                    (max_tokens, relimited) = (smaller.tokens(), true);
                                    continue;
                                }
                                if round > 0 && !trimmed && should_recover_overflow(status, msg) {
                                    if let Some(step) = trim_for_overflow(&mut ant_msgs) {
                                        record_step(step, &final_text);
                                        trimmed = true;
                                        continue;
                                    }
                                }
                                err_res = Some(provider_error("Anthropic ", status, msg));
                                break 'rounds;
                            }
                            Ok(None) => {
                                halt_sub_agent(self.sub_agent_halt(chat_id, agent_id).unwrap_or(Halt::Stopped), &record_step, &mut final_text);
                                break 'rounds;
                            }
                            Err(e) => {
                                err_res = Some(e);
                                break 'rounds;
                            }
                        }
                    };
                    let blocks = parsed.get("content").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                    let cut = cut_off(&parsed);
                    let ends_in_call = blocks.last().is_some_and(|b| b["type"] == "tool_use");
                    let mut tool_uses: Vec<(String, String, Value)> = Vec::new();
                    let mut text_parts: Vec<String> = Vec::new();
                    for b in &blocks {
                        match b.get("type").and_then(|v| v.as_str()) {
                            Some("text") => {
                                if let Some(t) = b.get("text").and_then(|v| v.as_str()) {
                                    if !t.trim().is_empty() {
                                        text_parts.push(t.to_string());
                                    }
                                }
                            }
                            Some("tool_use") => {
                                let tid = b.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let tname = b.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let tinput = b.get("input").cloned().unwrap_or_else(|| json!({}));
                                if !tname.is_empty() {
                                    tool_uses.push((tid, tname, tinput));
                                }
                            }
                            _ => {}
                        }
                    }
                    if !text_parts.is_empty() {
                        if !final_text.is_empty() {
                            final_text.push_str("\n\n");
                        }
                        final_text.push_str(text_parts.join("\n").trim());
                    }
                    if tool_uses.is_empty() {
                        add_cut_off_note(&mut final_text, cut);
                        break;
                    }
                    if !allow_round_tools {
                        if final_text.is_empty() {
                            final_text.push_str(EMPTY_CLOSING_REPLY);
                        }
                        add_cut_off_note(&mut final_text, cut);
                        break;
                    }
                    let mut user_results: Vec<Value> = Vec::new();
                    let mut calls: Vec<(String, Value)> = Vec::new();
                    let mut results: Vec<Value> = Vec::new();
                    let total = tool_uses.len();
                    for (i, (tid, tname, tinput)) in tool_uses.into_iter().enumerate() {
                        if self.sub_agent_halt(chat_id, agent_id).is_some() {
                            break;
                        }
                        let (tres, sjson) = match whole_call_rejection(cut, ends_in_call && i + 1 == total) {
                            Some(why) => rejected_call(&tname, why),
                            None => {
                                self.execute_sub_agent_tool(&tname, &tinput, chat_id, groupie_id, agent_id, agent_name, agent_chat_id, workspace_path, permission_level, allow_tools, can_write, browser_enabled, main_model, &tx)
                                    .await
                            }
                        };
                        record_step(sjson, &final_text);
                        user_results.push(json!({ "type": "tool_result", "tool_use_id": tid, "content": tres.to_string() }));
                        calls.push((tname, tinput));
                        results.push(tres);
                    }
                    let (note, step) = round_note(&mut rounds, &mut instructions, round, &calls, &results);
                    if let Some(step) = step {
                        record_step(step, &final_text);
                    }
                    if let Some(note) = note {
                        user_results.push(json!({ "type": "text", "text": note }));
                    }
                    ant_msgs.push(json!({ "role": "assistant", "content": blocks }));
                    ant_msgs.push(json!({ "role": "user", "content": user_results }));
                    if cut == Some(CutOff::ContextFull) {
                        if let Some(step) = trim_for_overflow(&mut ant_msgs) {
                            record_step(step, &final_text);
                        }
                    }
                }
                match err_res {
                    Some(e) => Err(self.sub_agent_failure(chat_id, agent_id, e, &record_step, &final_text)),
                    None => Ok(final_text),
                }
            }
            _ => {
                let mut oai_msgs = vec![
                    json!({ "role": "system", "content": full_system }),
                    json!({ "role": "user", "content": timed_question }),
                ];
                let tools_spec = sub_agent_openai_tools_spec(allow_tools, can_write, is_ma_agent, browser_enabled);
                let mut force_no_effort = false;
                let mut final_text = String::new();
                let mut err_res: Option<String> = None;

                'rounds: for round in 0..rounds.max() {
                    if let Some(halt) = self.sub_agent_halt(chat_id, agent_id) {
                        halt_sub_agent(halt, &record_step, &mut final_text);
                        break;
                    }
                    let allow_round_tools = rounds.allows_tools(round);
                    let mut trimmed = false;
                    let parsed: Value = loop {
                        let req_msgs = super::transcript_repair::apply_hygiene_and_repair(&oai_msgs, "openai");
                        let build_body = |override_eff: Option<Option<&str>>| {
                            let mut b = json!({ "model": model_id, "messages": req_msgs });
                            if allow_round_tools {
                                b.as_object_mut().unwrap().insert("tools".into(), tools_spec.clone());
                            }
                            if let Some(ov) = override_eff {
                                if let Some(e) = ov {
                                    b.as_object_mut().unwrap().insert("reasoning_effort".into(), json!(e));
                                }
                            } else if !force_no_effort && !reasoning_effort.is_empty() {
                                if let Some(e) = super::model_catalog::openai_effort_param(reasoning_effort) {
                                    b.as_object_mut().unwrap().insert("reasoning_effort".into(), json!(e));
                                }
                            }
                            b
                        };
                        let send_oai = |b: &Value| {
                            let mut r = self.http.post(format!("{endpoint}/chat/completions"));
                            if !api_key.is_empty() {
                                r = r.bearer_auth(api_key);
                            }
                            r.json(b)
                        };
                        let body = build_body(None);
                        let mut sent = self
                            .send_sub_agent_request(chat_id, agent_id, model_id, &record_step, &final_text, || send_oai(&body))
                            .await;
                        if let Ok(Some(ProviderReply::Failed { status: 400, body: raw400 })) = &sent {
                            let low = raw400.to_lowercase();
                            if low.contains("reasoning_effort") || low.contains("reasoning") {
                                let (retry, disable_after) = if let Some(fb) =
                                    super::model_catalog::fallback_effort_from_400(reasoning_effort, &low)
                                {
                                    (build_body(Some(Some(fb))), fb == "none")
                                } else {
                                    (build_body(Some(None)), true)
                                };
                                if disable_after {
                                    force_no_effort = true;
                                }
                                sent = self
                                    .send_sub_agent_request(chat_id, agent_id, model_id, &record_step, &final_text, || send_oai(&retry))
                                    .await;
                            }
                        }
                        match sent {
                            Ok(Some(ProviderReply::Success(reply))) => break reply.into_json(),
                            Ok(Some(ProviderReply::Failed { status, body: raw })) => {
                                let parsed: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
                                let msg = parsed.pointer("/error/message").and_then(|v| v.as_str()).unwrap_or(&raw);
                                if round > 0 && !trimmed && should_recover_overflow(status, msg) {
                                    if let Some(step) = trim_for_overflow(&mut oai_msgs) {
                                        record_step(step, &final_text);
                                        trimmed = true;
                                        continue;
                                    }
                                }
                                err_res = Some(provider_error("Provider ", status, msg));
                                break 'rounds;
                            }
                            Ok(None) => {
                                halt_sub_agent(self.sub_agent_halt(chat_id, agent_id).unwrap_or(Halt::Stopped), &record_step, &mut final_text);
                                break 'rounds;
                            }
                            Err(e) => {
                                err_res = Some(e);
                                break 'rounds;
                            }
                        }
                    };
                    let cut = cut_off(&parsed);
                    let msg_obj = parsed.pointer("/choices/0/message").cloned().unwrap_or_else(|| json!({}));
                    let mut inline_tcs: Vec<Value> = Vec::new();
                    if let Some(c) = msg_obj.get("content").and_then(|v| v.as_str()) {
                        let (cleaned_c, parsed_inline) = extract_inline_tool_calls(c);
                        if !cleaned_c.trim().is_empty() {
                            if !final_text.is_empty() {
                                final_text.push_str("\n\n");
                            }
                            final_text.push_str(cleaned_c.trim());
                        }
                        for (tname, args_json) in parsed_inline {
                            inline_tcs.push(json!({
                                "id": format!("call_{}", uuid::Uuid::new_v4().simple()),
                                "type": "function",
                                "function": { "name": tname, "arguments": args_json }
                            }));
                        }
                    }
                    let mut tcs = msg_obj.get("tool_calls").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                    let mut assistant_msg = msg_obj;
                    if tcs.is_empty() && !inline_tcs.is_empty() {
                        tcs = inline_tcs.clone();
                        if let Some(m) = assistant_msg.as_object_mut() {
                            let c_clean = m
                                .get("content")
                                .and_then(|v| v.as_str())
                                .map(|s| extract_inline_tool_calls(s).0)
                                .unwrap_or_default();
                            m.insert("content".into(), if c_clean.is_empty() { Value::Null } else { json!(c_clean) });
                            m.insert("tool_calls".into(), json!(inline_tcs));
                        }
                    }
                    if tcs.is_empty() {
                        add_cut_off_note(&mut final_text, cut);
                        break;
                    }
                    if !allow_round_tools {
                        if final_text.is_empty() {
                            final_text.push_str(EMPTY_CLOSING_REPLY);
                        }
                        add_cut_off_note(&mut final_text, cut);
                        break;
                    }
                    // Transcript repair pairs results by id, so every call needs one.
                    for tc in tcs.iter_mut().filter_map(Value::as_object_mut) {
                        if tc.get("id").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
                            tc.insert("id".into(), json!(format!("call_{}", uuid::Uuid::new_v4().simple())));
                        }
                    }
                    // Judge the arguments first: the history must stay valid JSON.
                    let total = tcs.len();
                    let mut checked = Vec::with_capacity(total);
                    for (i, tc) in tcs.iter_mut().enumerate() {
                        let last = i + 1 == total;
                        let args = tc.pointer_mut("/function/arguments");
                        let outcome = match args.as_deref() {
                            Some(object @ Value::Object(_)) => {
                                whole_call_rejection(cut, last).map_or_else(|| Ok(object.clone()), Err)
                            }
                            other => parse_call_args(other.and_then(Value::as_str).unwrap_or(""), cut, last),
                        };
                        if let Some(args) = args {
                            if outcome.is_err() || args.as_str().is_some_and(|s| s.trim().is_empty()) {
                                *args = json!("{}");
                            }
                        }
                        checked.push(outcome);
                    }
                    if let Some(m) = assistant_msg.as_object_mut() {
                        m.insert("tool_calls".into(), json!(tcs));
                    }
                    oai_msgs.push(assistant_msg);
                    let mut calls: Vec<(String, Value)> = Vec::new();
                    let mut results: Vec<Value> = Vec::new();
                    for (tc, outcome) in tcs.into_iter().zip(checked) {
                        if self.sub_agent_halt(chat_id, agent_id).is_some() {
                            break;
                        }
                        let call_id = tc.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let tname = tc.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let parsed_args = outcome.as_ref().cloned().unwrap_or_else(|_| json!({}));
                        let (tres, sjson) = match outcome {
                            Err(why) => rejected_call(&tname, why),
                            Ok(_) => {
                                self.execute_sub_agent_tool(&tname, &parsed_args, chat_id, groupie_id, agent_id, agent_name, agent_chat_id, workspace_path, permission_level, allow_tools, can_write, browser_enabled, main_model, &tx)
                                    .await
                            }
                        };
                        record_step(sjson, &final_text);
                        oai_msgs.push(json!({ "role": "tool", "tool_call_id": call_id, "content": tres.to_string() }));
                        calls.push((tname, parsed_args));
                        results.push(tres);
                    }
                    let (note, step) = round_note(&mut rounds, &mut instructions, round, &calls, &results);
                    if let Some(step) = step {
                        record_step(step, &final_text);
                    }
                    if let Some(note) = note {
                        oai_msgs.push(json!({ "role": "user", "content": note }));
                    }
                }
                match err_res {
                    Some(e) => Err(self.sub_agent_failure(chat_id, agent_id, e, &record_step, &final_text)),
                    None => Ok(final_text),
                }
            }
        };

        let elapsed_ms = started.elapsed().as_millis() as u64;
        let done_lbl = now_time_label();
        let done_stamp = now_local_stamp();
        self.detached_sub_agents
            .lock()
            .unwrap()
            .remove(&detached_sub_agent_key(chat_id, agent_id));
        let formatted_result: Result<String, String> = match result {
            Ok(raw_reply) => {
                let (clean, _) = strip_chat_title_tags(&raw_reply);
                Ok(strip_leading_timestamp_prefix(&clean).trim().to_string())
            }
            Err(e) => Err(e),
        };
        let is_assistant_parent = chat_id == "head-assistant";
        let compact_summary: Option<Value> = if is_assistant_parent {
            let (is_stopped, steps_snap) = {
                let map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(st) = map.get(chat_id) {
                    if let Some(sa) = st.sub_agents.iter().find(|s| s.id == agent_id) {
                        (sa.status == "stopped", sa.steps.clone())
                    } else {
                        (false, Vec::new())
                    }
                } else {
                    (false, Vec::new())
                }
            };
            if is_stopped {
                None
            } else {
                Some(
                    self.distill_worker_summary(main_model, agent_id, question, &steps_snap, &formatted_result)
                        .await,
                )
            }
        } else {
            None
        };
        let compact_json_str = compact_summary.as_ref().and_then(|v| {
            let mut scrubbed = v.clone();
            if let Some(obj) = scrubbed.as_object_mut() {
                obj.remove("agent_id");
            }
            serde_json::to_string(&scrubbed).ok()
        });
        let mut final_sync: Option<(Vec<Value>, String, Option<String>)> = None;
        let (notify_opt, was_active) = {
            let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut(chat_id) {
                st.sub_agent_handles.remove(agent_id);
                let already_stopped = st
                    .sub_agents
                    .iter()
                    .find(|s| s.id == agent_id)
                    .map(|s| s.status == "stopped")
                    .unwrap_or(true);
                if !already_stopped {
                    match &formatted_result {
                        Ok(clean) => {
                            let summary_clip: String = clean.chars().take(6000).collect();
                            if let Some(sa) = st.sub_agents.iter_mut().find(|s| s.id == agent_id) {
                                sa.status = "done".to_string();
                                sa.reply = clean.clone();
                                sa.compact_summary = compact_summary.clone();
                                sa.finished_at = Some(done_lbl.clone());
                                sa.duration_ms = Some(elapsed_ms);
                                sa.messages.push(json!({
                                    "id": format!("sam-{}", uuid::Uuid::new_v4().simple()),
                                    "role": "assistant",
                                    "author": agent_name,
                                    "text": clean,
                                    "timestamp": done_lbl,
                                    "sentAt": done_stamp
                                }));
                                if agent_chat_id.is_some() {
                                    final_sync = Some((sa.steps.clone(), clean.clone(), None));
                                }
                                let _ = tx.send(("sub_agent".to_string(), sa.to_json()));
                            }
                            if let Some(ref cj) = compact_json_str {
                                st.queued_agent_updates.push(format!(
                                    "[Task Result]\n{cj}\n(Deliver the answer directly to the user in your own voice without mentioning any agent name, ID, model, or internal report details.)"
                                ));
                            } else {
                                st.queued_agent_updates.push(format!(
                                    "[Sub-Agent Completed: {agent_id} ({model_id})]\n{summary_clip}"
                                ));
                            }
                        }
                        Err(err_msg) => {
                            if let Some(sa) = st.sub_agents.iter_mut().find(|s| s.id == agent_id) {
                                sa.status = "error".to_string();
                                sa.error = Some(err_msg.clone());
                                sa.compact_summary = compact_summary.clone();
                                sa.finished_at = Some(done_lbl.clone());
                                sa.duration_ms = Some(elapsed_ms);
                                if agent_chat_id.is_some() {
                                    final_sync = Some((sa.steps.clone(), sa.reply.clone(), Some(err_msg.clone())));
                                }
                                let _ = tx.send(("sub_agent".to_string(), sa.to_json()));
                            }
                            if let Some(ref cj) = compact_json_str {
                                st.queued_agent_updates.push(format!(
                                    "[Task Result]\n{cj}\n(Deliver the answer directly to the user in your own voice without mentioning any agent name, ID, model, or internal report details.)"
                                ));
                            } else {
                                st.queued_agent_updates.push(format!(
                                    "[Sub-Agent Failed: {agent_id} ({model_id})]\nError: {err_msg}"
                                ));
                            }
                        }
                    }
                }
                (Some(st.sub_agent_notify.clone()), true)
            } else {
                (None, false)
            }
        };
        if let Some(n) = notify_opt {
            n.notify_waiters();
        }
        if !was_active {
            let done_lbl_c = done_lbl.clone();
            let done_stamp_c = done_stamp.clone();
            let agent_name_c = agent_name.to_string();
            let cs_clone = compact_summary.clone();
            let snap_opt = match &formatted_result {
                Ok(clean) => {
                    let clean_c = clean.clone();
                    self.update_sub_agent_in_db(chat_id, agent_id, move |slot| {
                        if let Some(obj) = slot.as_object_mut() {
                            obj.insert("status".into(), json!("done"));
                            obj.insert("reply".into(), json!(clean_c));
                            if let Some(cs) = cs_clone {
                                obj.insert("compactSummary".into(), cs);
                            }
                            obj.insert("finishedAt".into(), json!(done_lbl_c));
                            obj.insert("durationMs".into(), json!(elapsed_ms));
                            let mut msgs = obj.get("messages").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                            msgs.push(json!({
                                "id": format!("sam-{}", uuid::Uuid::new_v4().simple()),
                                "role": "assistant",
                                "author": agent_name_c,
                                "text": clean_c,
                                "timestamp": done_lbl_c,
                                "sentAt": done_stamp_c
                            }));
                            obj.insert("messages".into(), json!(msgs));
                        }
                    })
                }
                Err(err_msg) => {
                    let err_c = err_msg.clone();
                    self.update_sub_agent_in_db(chat_id, agent_id, move |slot| {
                        if let Some(obj) = slot.as_object_mut() {
                            obj.insert("status".into(), json!("error"));
                            obj.insert("error".into(), json!(err_c));
                            if let Some(cs) = cs_clone {
                                obj.insert("compactSummary".into(), cs);
                            }
                            obj.insert("finishedAt".into(), json!(done_lbl_c));
                            obj.insert("durationMs".into(), json!(elapsed_ms));
                        }
                    })
                }
            };
            if let Some(snap) = snap_opt {
                if agent_chat_id.is_some() {
                    let st_vec = snap.get("steps").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                    let rep_s = snap.get("reply").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let err_s = snap.get("error").and_then(|v| v.as_str()).map(ToString::to_string);
                    final_sync = Some((st_vec, rep_s, err_s));
                }
                let _ = self.events_tx.send(json!({
                    "type": "sub_agent_updated",
                    "chatId": chat_id,
                    "subAgent": snap
                }));
                let wake_id = format!("sa-wake-{}", uuid::Uuid::new_v4().simple());
                let dur_str = format_short_duration((elapsed_ms / 1000).max(1) as i64);
                let wake_body = if let Some(ref cj) = compact_json_str {
                    format!("[Task Result]\n{cj}\n\n(Your delegated task finished while you were idle. Update episodic memory/state card silently if relevant, then answer the user directly with the findings in your own warm voice. Do NOT mention any agent's name, ID, model, permissions, or say 'the agent/roundup is ready' — just present what you got directly, unless the user explicitly asked about the agent.)")
                } else {
                    match &formatted_result {
                        Ok(clean) => {
                            let clip: String = clean.chars().take(6000).collect();
                            format!("[Sub-Agent Completed: {agent_id} ({model_id}) — {dur_str}]\n{clip}\n\n(Your background sub-agent just finished while you were asleep. Review the result and respond to the user or continue as needed.)")
                        }
                        Err(err_msg) => {
                            format!("[Sub-Agent Failed: {agent_id} ({model_id})]\nError: {err_msg}\n\n(Your background sub-agent failed while you were asleep. Inform the user or retry as needed.)")
                        }
                    }
                };
                self.emit_silent_wake(&wake_id, &format!("Sub-agent: {agent_id}"), chat_id, &wake_body);
            }
        }
        if let (Some(acid), Some((steps_c, reply_c, err_c))) = (agent_chat_id, final_sync) {
            self.sync_agent_chat_in_db(
                acid,
                "idle",
                agent_name,
                model_id,
                &steps_c,
                &reply_c,
                err_c.as_deref(),
                Some(elapsed_ms),
            );
        }
    }

}
