use super::project_instructions::ProjectInstructions;
use super::output_limits::{
    cut_off, max_tokens_for, parse_call_args, relimit, whole_call_rejection, CallShape, CutOff, Relimit,
};
use super::retry::ProviderReply;
use super::transcript_repair::should_recover_overflow;
use super::turn_recovery::{provider_error, trim_for_overflow};
use super::round_policy::{Halt, ToolRounds};
use super::turn_support::{close_without_tools, note_cut_off, filter_voice_call_spec, TurnReport};
use super::*;

/// Voice calls give up on a rate limit quickly instead of leaving dead air.
const VOICE_RETRY_WAIT_MS: u64 = 5_000;

#[derive(Clone, Copy)]
pub(super) struct StreamTurnParams<'a> {
    pub chat_id: &'a str,
    pub groupie_id: Option<&'a str>,
    pub reasoning_effort: Option<&'a str>,
    pub workspace_path: Option<&'a str>,
    pub permission_level: &'a str,
    pub tx: &'a tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    pub active_model: &'a str,
    pub kind: &'a str,
    pub endpoint: &'a str,
    pub api_key: &'a str,
    pub browser_enabled: bool,
    pub computer_enabled: bool,
    pub is_assistant: bool,
    pub voice_call: bool,
    pub allow_memory: bool,
    pub allow_episodic: bool,
    pub include_sub_agents: bool,
    pub full_system: &'a str,
    pub attached_images: &'a [(String, String)],
    /// Model rounds for this turn, the last of which gets no tools.
    pub max_rounds: usize,
    pub instructions: &'a ProjectInstructions,
}

pub(super) struct StreamTurnState<'a> {
    pub executed_steps: &'a mut Vec<Value>,
    pub full_reply: &'a mut String,
    pub full_thinking: &'a mut String,
    pub title_filter: &'a mut TitleStreamFilter,
    pub first_answer_at: &'a mut Option<Instant>,
    pub api_think_tokens: &'a mut Option<u64>,
    pub api_answer_tokens: &'a mut Option<u64>,
}

impl LlmService {
    pub(super) async fn stream_provider_turn(
        &self,
        params: &StreamTurnParams<'_>,
        msgs: Vec<Value>,
        state: &mut StreamTurnState<'_>,
    ) -> Result<(), String> {
        let chat_id = params.chat_id;
        let groupie_id = params.groupie_id;
        let reasoning_effort = params.reasoning_effort;
        let workspace_path = params.workspace_path;
        let permission_level = params.permission_level;
        let tx = params.tx;
        let active_model = params.active_model;
        let kind = params.kind;
        let endpoint = params.endpoint;
        let api_key = params.api_key;
        let browser_enabled = params.browser_enabled;
        let computer_enabled = params.computer_enabled;
        let is_assistant = params.is_assistant;
        let allow_memory = params.allow_memory;
        let allow_episodic = params.allow_episodic;
        let include_sub_agents = params.include_sub_agents;
        let full_system = params.full_system;
        let attached_images = params.attached_images;
        let mut has_vision_input = !attached_images.is_empty();
        let msgs = super::transcript_repair::prepare_initial_msgs(&msgs, kind, !attached_images.is_empty());
        let executed_steps = &mut *state.executed_steps;
        let full_reply = &mut *state.full_reply;
        let full_thinking = &mut *state.full_thinking;
        let title_filter = &mut *state.title_filter;
        let first_answer_at = &mut *state.first_answer_at;
        let api_think_tokens = &mut *state.api_think_tokens;
        let api_answer_tokens = &mut *state.api_answer_tokens;
        let mut rounds = ToolRounds::new(params.max_rounds);
        let mut instructions = params.instructions.clone();
        let mut retry = self.retry_policy;
        if params.voice_call {
            retry.max_total_wait_ms = retry.max_total_wait_ms.min(VOICE_RETRY_WAIT_MS);
        }

        match kind {
            "gemini" => {
                let mut contents: Vec<Value> = msgs
                    .iter()
                    .enumerate()
                    .map(|(idx, m)| {
                        let r = if m.get("role").and_then(|v| v.as_str()) == Some("assistant") {
                            "model"
                        } else {
                            "user"
                        };
                        let mut parts = vec![json!({ "text": m.get("content").and_then(|v| v.as_str()).unwrap_or("") })];
                        if idx + 1 == msgs.len() && r == "user" {
                            for (mime, b64) in attached_images {
                                parts.push(json!({ "inlineData": { "mimeType": mime, "data": b64 } }));
                            }
                        }
                        json!({
                            "role": r,
                            "parts": parts
                        })
                    })
                    .collect();

                let url = format!("{endpoint}/models/{active_model}:streamGenerateContent?alt=sse");
                // Frozen top-level tool schema for maximum prefix-cache hits; nested tools run via toolbox + call_tool.
                let tools_spec = gemini_tools_spec(
                    browser_enabled,
                    computer_enabled,
                    include_sub_agents,
                    is_assistant,
                    allow_memory,
                    allow_episodic,
                    false,
                );
                let tools_spec = if params.voice_call {
                    filter_voice_call_spec(tools_spec, "gemini")
                } else {
                    tools_spec
                };

                let effort = reasoning_effort.unwrap_or("medium").to_lowercase();
                let thinking_cfg = match effort.as_str() {
                    "off" | "none" => json!({ "thinkingBudget": 0 }),
                    "minimal" => json!({ "includeThoughts": true, "thinkingBudget": 512 }),
                    "low" => json!({ "includeThoughts": true, "thinkingBudget": 1024 }),
                    "high" => json!({ "includeThoughts": true, "thinkingBudget": 16384 }),
                    "max" | "xhigh" => json!({ "includeThoughts": true, "thinkingBudget": 24576 }),
                    _ => json!({ "includeThoughts": true, "thinkingBudget": 8192 }),
                };

                'rounds: for round in 0..rounds.max() {
                    let mut report = TurnReport { chat_id, tx, executed_steps: &mut *executed_steps };
                    if let Some(halt) = Halt::check(tx.is_closed()).filter(|_| round > 0) {
                        self.halt_turn(&mut report, halt, "No further rounds were started.", full_reply);
                        break;
                    }
                    let allow_tools = rounds.allows_tools(round);
                    let mut trimmed = false;
                    let mut stream = loop {
                        let req_contents = super::transcript_repair::apply_hygiene_and_repair(&contents, "gemini");
                        let build_gemini = |thinking: Option<Value>| {
                            let mut p = json!({
                                "systemInstruction": { "parts": [{ "text": full_system }] },
                                "contents": req_contents
                            });
                            if let Some(obj) = p.as_object_mut() {
                                if let Some(tc) = thinking { obj.insert("generationConfig".into(), json!({ "thinkingConfig": tc })); }
                                if allow_tools { obj.insert("tools".into(), tools_spec.clone()); }
                            }
                            p
                        };
                        let send_gemini = |body: &Value| {
                            self.http.post(&url).header("x-goog-api-key", api_key).header("accept-encoding", "identity").json(body)
                        };
                        let payload_with_thinking = build_gemini(Some(thinking_cfg.clone()));
                        let Some(mut reply) = self
                            .send_turn_request(&mut report, &retry, active_model, full_reply, || send_gemini(&payload_with_thinking))
                            .await?
                        else {
                            break 'rounds;
                        };
                        if reply.status() == 400 && effort != "off" {
                            let body = build_gemini(Some(json!({ "includeThoughts": true })));
                            let Some(next) = self
                                .send_turn_request(&mut report, &retry, active_model, full_reply, || send_gemini(&body))
                                .await?
                            else {
                                break 'rounds;
                            };
                            reply = next;
                        }
                        if reply.status() == 400 {
                            let body = build_gemini(None);
                            let Some(next) = self
                                .send_turn_request(&mut report, &retry, active_model, full_reply, || send_gemini(&body))
                                .await?
                            else {
                                break 'rounds;
                            };
                            reply = next;
                        }

                        match reply {
                            ProviderReply::Success(stream) => break stream,
                            ProviderReply::Failed { status, body: raw } => {
                                let body: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
                                let msg = body.pointer("/error/message").and_then(|v| v.as_str()).unwrap_or(&raw);
                                if let Some(ve) = classify_vision_error(active_model, status, msg, has_vision_input) {
                                    return Err(ve);
                                }
                                if round > 0 && !trimmed && should_recover_overflow(status, msg) {
                                    if let Some(step) = trim_for_overflow(&mut contents) {
                                        self.emit_turn_step(&mut report, step);
                                        trimmed = true;
                                        continue;
                                    }
                                }
                                return Err(provider_error("Gemini ", status, msg));
                            }
                        }
                    };

                    let mut round_model_parts: Vec<Value> = Vec::new();
                    let mut round_calls: Vec<(String, Value)> = Vec::new();
                    let mut round_text = String::new(); let mut round_thinking = String::new();
                    let (mut cut, mut ends_in_call) = (None, false);

                    while let Some(ev) = stream.next_event().await? {
                        cut = cut.or(cut_off(&ev));
                        if let Some(tt) = ev.pointer("/usageMetadata/thoughtsTokenCount").and_then(|v| v.as_u64()) {
                            *api_think_tokens = Some(tt);
                        }
                        if let Some(at) = ev.pointer("/usageMetadata/candidatesTokenCount").and_then(|v| v.as_u64()) {
                            *api_answer_tokens = Some(at);
                        }
                        if let Some(parts) = ev.pointer("/candidates/0/content/parts").and_then(|v| v.as_array()) {
                            for p in parts {
                                if let Some(fc) = p.get("functionCall") {
                                    let fname = fc.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                    let fargs = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                                    if !fname.is_empty() {
                                        round_model_parts.push(p.clone());
                                        round_calls.push((fname, fargs));
                                        ends_in_call = true;
                                    }
                                    continue;
                                }
                                let txt = p.get("text").and_then(|v| v.as_str()).unwrap_or("");
                                if txt.is_empty() {
                                    continue;
                                }
                                ends_in_call = false;
                                let is_thought = p.get("thought").and_then(|v| v.as_bool()).unwrap_or(false);
                                if is_thought {
                                    full_thinking.push_str(txt); round_thinking.push_str(txt);
                                    crate::desktop_overlay::update_thought(&round_thinking);
                                    emit_smooth_stream(&tx, "thinking", txt).await;
                                } else if let Some(vis) = title_filter.push(txt, &tx, &mut *full_reply) {
                                    round_text.push_str(&vis);
                                    self.update_active_reply_tail(chat_id, &vis);
                                    if first_answer_at.is_none() && !full_reply.is_empty() {
                                        *first_answer_at = Some(Instant::now());
                                    }
                                    emit_smooth_stream(&tx, "token", &vis).await;
                                }
                            }
                        }
                    }

                    if round_calls.is_empty() {
                        let mut injected = self.collect_pending_injections(chat_id, &tx, &mut *executed_steps);
                        if injected.is_none() && allow_tools && self.has_running_sub_agents(chat_id, None).is_some() {
                            let _ = tx.send(("activity".to_string(), json!({ "kind": "subagent", "label": "Waiting for sub-agent(s) to finish…" })));
                            self.wait_for_sub_agents(chat_id, None, 120).await;
                            let _ = tx.send(("activity".to_string(), json!({ "clear": true })));
                            injected = self.collect_pending_injections(chat_id, &tx, &mut *executed_steps);
                        }
                        if let Some(preamble) = injected {
                            if allow_tools {
                                push_round_thinking_step(&mut round_thinking, executed_steps);
                                if !round_text.is_empty() {
                                    contents.push(json!({ "role": "model", "parts": [{ "text": round_text }] }));
                                    self.emit_round_note_step(chat_id, tx, &round_text, executed_steps);
                                    full_reply.clear();
                                }
                                contents.push(json!({
                                    "role": "user",
                                    "parts": [{ "text": preamble }]
                                }));
                                continue;
                            }
                        }
                        let dismissed = self.dismiss_unanswered_mid_questions(chat_id);
                        if !dismissed.is_empty() {
                            let _ = tx.send(("questions_dismissed".to_string(), json!({ "ids": dismissed })));
                        }
                        push_round_thinking_step(&mut round_thinking, executed_steps);
                        if !allow_tools {
                            close_without_tools(tx, full_reply);
                        }
                        note_cut_off(tx, full_reply, cut);
                        break;
                    }

                    let mut report = TurnReport { chat_id, tx, executed_steps: &mut *executed_steps };
                    if let Some(halt) = Halt::check(tx.is_closed()) {
                        self.halt_turn(&mut report, halt, "The requested tools were not run.", full_reply);
                        break;
                    }
                    if !allow_tools {
                        // A closing round never runs tools, even if the model asks.
                        push_round_thinking_step(&mut round_thinking, executed_steps);
                        close_without_tools(tx, full_reply);
                        note_cut_off(tx, full_reply, cut);
                        break;
                    }

                    push_round_thinking_step(&mut round_thinking, executed_steps);
                    if !round_text.is_empty() {
                        round_model_parts.insert(0, json!({ "text": round_text }));
                        self.emit_round_note_step(chat_id, tx, &round_text, executed_steps);
                        full_reply.clear();
                    }
                    contents.push(json!({ "role": "model", "parts": round_model_parts }));
                    let mut fn_response_parts: Vec<Value> = Vec::new();
                    let mut vision_parts: Vec<Value> = Vec::new();
                    let total = round_calls.len();
                    let rejected: Vec<_> = (0..total).map(|i| whole_call_rejection(cut, ends_in_call && i + 1 == total)).collect();
                    let dispatched = self
                        .dispatch_main_tools_wave(
                            &round_calls,
                            &rejected,
                            chat_id,
                            groupie_id,
                            active_model,
                            workspace_path,
                            permission_level,
                            browser_enabled,
                            computer_enabled,
                            tx,
                            executed_steps,
                        )
                        .await;
                    let mut report = TurnReport { chat_id, tx, executed_steps: &mut *executed_steps };
                    let note = self.after_tool_round(&mut report, &mut rounds, &mut instructions, round, &round_calls, &dispatched);
                    for ((fname, _), (tool_res, _)) in round_calls.into_iter().zip(dispatched.into_iter()) {
                        if let Some(b64) = read_tool_screenshot_b64(&fname, &tool_res) {
                            has_vision_input = true;
                            vision_parts.push(json!({
                                "inlineData": { "mimeType": "image/png", "data": b64 }
                            }));
                        }
                        fn_response_parts.push(json!({
                            "functionResponse": {
                                "name": fname,
                                "response": tool_res
                            }
                        }));
                    }
                    if let Some(preamble) = self.collect_pending_injections(chat_id, &tx, &mut *executed_steps) {
                        inject_question_reply_into_gemini_parts(&mut fn_response_parts, &preamble);
                    }
                    if let Some(note) = note {
                        fn_response_parts.push(json!({ "text": note }));
                    }
                    fn_response_parts.extend(vision_parts);
                    contents.push(json!({ "role": "user", "parts": fn_response_parts }));
                }
            }
            "anthropic" => {
                let mut ant_msgs: Vec<Value> = msgs;
                if !attached_images.is_empty() {
                    if let Some(last) = ant_msgs.last_mut() {
                        let txt = last.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let mut blocks = vec![json!({ "type": "text", "text": txt })];
                        for (mime, b64) in attached_images {
                            blocks.push(json!({
                                "type": "image",
                                "source": { "type": "base64", "media_type": mime, "data": b64 }
                            }));
                        }
                        if let Some(m) = last.as_object_mut() {
                            m.insert("content".into(), json!(blocks));
                        }
                    }
                }
                let tools_spec = anthropic_tools_spec(
                    browser_enabled,
                    computer_enabled,
                    include_sub_agents,
                    is_assistant,
                    allow_memory,
                    allow_episodic,
                    false,
                );
                let tools_spec = if params.voice_call {
                    filter_voice_call_spec(tools_spec, "anthropic")
                } else {
                    tools_spec
                };

                let shape = if params.voice_call { CallShape::Voice } else { CallShape::Streaming };
                let mut output_limit = max_tokens_for(active_model, shape);

                'rounds: for round in 0..rounds.max() {
                    let mut report = TurnReport { chat_id, tx, executed_steps: &mut *executed_steps };
                    if let Some(halt) = Halt::check(tx.is_closed()).filter(|_| round > 0) {
                        self.halt_turn(&mut report, halt, "No further rounds were started.", full_reply);
                        break;
                    }
                    let allow_tools = rounds.allows_tools(round);
                    let mut trimmed = false;
                    let (mut max_tokens, mut relimited) = (output_limit, false);
                    let mut stream = loop {
                        let req_ant = super::transcript_repair::apply_hygiene_and_repair(&ant_msgs, "anthropic");
                        let mut req_body = build_anthropic_cached_request(
                            active_model,
                            max_tokens,
                            true,
                            full_system,
                            &req_ant,
                            Some(&tools_spec),
                        );
                        // Anthropic rejects tool history without tool definitions, so the
                        // closing round keeps them and forbids their use instead.
                        if !allow_tools && req_body.get("tools").is_some() {
                            req_body["tool_choice"] = json!({ "type": "none" });
                        }
                        let request = || {
                            self.http
                                .post(format!("{endpoint}/messages"))
                                .header("x-api-key", api_key)
                                .header("anthropic-version", "2023-06-01")
                                .header("accept-encoding", "identity")
                                .json(&req_body)
                        };
                        let Some(reply) = self
                            .send_turn_request(&mut report, &retry, active_model, full_reply, request)
                            .await?
                        else {
                            break 'rounds;
                        };

                        match reply {
                            ProviderReply::Success(stream) => break stream,
                            ProviderReply::Failed { status, body: raw } => {
                                if let Some(ve) = classify_vision_error(active_model, status, &raw, has_vision_input) {
                                    return Err(ve);
                                }
                                if let Some(smaller) = relimit(status, &raw, max_tokens).filter(|_| !relimited) {
                                    if let Relimit::Model(limit) = smaller {
                                        output_limit = limit;
                                    }
                                    (max_tokens, relimited) = (smaller.tokens(), true);
                                    continue;
                                }
                                if round > 0 && !trimmed && should_recover_overflow(status, &raw) {
                                    if let Some(step) = trim_for_overflow(&mut ant_msgs) {
                                        self.emit_turn_step(&mut report, step);
                                        trimmed = true;
                                        continue;
                                    }
                                }
                                return Err(provider_error("Anthropic ", status, &raw));
                            }
                        }
                    };

                    let mut tool_blocks: Vec<(String, String, String)> = Vec::new();
                    let mut cur_tool_idx: Option<usize> = None;
                    let mut round_text = String::new(); let mut round_thinking = String::new();
                    let (mut cut, mut ends_in_call) = (None, false);

                    while let Some(ev) = stream.next_event().await? {
                        cut = cut.or(cut_off(&ev));
                        match ev.get("type").and_then(|v| v.as_str()) {
                            Some("content_block_start") => {
                                ends_in_call = ev.pointer("/content_block/type").and_then(|v| v.as_str()) == Some("tool_use");
                                if ends_in_call {
                                    let id = ev.pointer("/content_block/id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                    let name = ev.pointer("/content_block/name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                    tool_blocks.push((id, name, String::new()));
                                    cur_tool_idx = Some(tool_blocks.len() - 1);
                                } else {
                                    cur_tool_idx = None;
                                }
                            }
                            Some("content_block_delta") => {
                                if let Some(t) = ev.pointer("/delta/thinking").and_then(|v| v.as_str()) {
                                    full_thinking.push_str(t); round_thinking.push_str(t);
                                    emit_smooth_stream(&tx, "thinking", t).await;
                                } else if let Some(t) = ev.pointer("/delta/text").and_then(|v| v.as_str()) {
                                    if let Some(vis) = title_filter.push(t, &tx, &mut *full_reply) {
                                        round_text.push_str(&vis);
                                        self.update_active_reply_tail(chat_id, &vis);
                                        if first_answer_at.is_none() && !full_reply.is_empty() {
                                            *first_answer_at = Some(Instant::now());
                                        }
                                        emit_smooth_stream(&tx, "token", &vis).await;
                                    }
                                } else if let Some(pj) = ev.pointer("/delta/partial_json").and_then(|v| v.as_str()) {
                                    if let Some(idx) = cur_tool_idx {
                                        tool_blocks[idx].2.push_str(pj);
                                    }
                                }
                            }
                            Some("content_block_stop") => {
                                cur_tool_idx = None;
                            }
                            _ => {}
                        }
                    }

                    if tool_blocks.is_empty() {
                        let mut injected = self.collect_pending_injections(chat_id, &tx, &mut *executed_steps);
                        if injected.is_none() && allow_tools && self.has_running_sub_agents(chat_id, None).is_some() {
                            let _ = tx.send(("activity".to_string(), json!({ "kind": "subagent", "label": "Waiting for sub-agent(s) to finish…" })));
                            self.wait_for_sub_agents(chat_id, None, 120).await;
                            let _ = tx.send(("activity".to_string(), json!({ "clear": true })));
                            injected = self.collect_pending_injections(chat_id, &tx, &mut *executed_steps);
                        }
                        if let Some(preamble) = injected {
                            if allow_tools {
                                push_round_thinking_step(&mut round_thinking, executed_steps);
                                if !round_text.is_empty() {
                                    ant_msgs.push(json!({ "role": "assistant", "content": [{ "type": "text", "text": round_text }] }));
                                    self.emit_round_note_step(chat_id, tx, &round_text, executed_steps);
                                    full_reply.clear();
                                }
                                ant_msgs.push(json!({
                                    "role": "user",
                                    "content": preamble
                                }));
                                continue;
                            }
                        }
                        let dismissed = self.dismiss_unanswered_mid_questions(chat_id);
                        if !dismissed.is_empty() {
                            let _ = tx.send(("questions_dismissed".to_string(), json!({ "ids": dismissed })));
                        }
                        push_round_thinking_step(&mut round_thinking, executed_steps);
                        if !allow_tools {
                            close_without_tools(tx, full_reply);
                        }
                        note_cut_off(tx, full_reply, cut);
                        break;
                    }

                    let mut report = TurnReport { chat_id, tx, executed_steps: &mut *executed_steps };
                    if let Some(halt) = Halt::check(tx.is_closed()) {
                        self.halt_turn(&mut report, halt, "The requested tools were not run.", full_reply);
                        break;
                    }
                    if !allow_tools {
                        // A closing round never runs tools, even if the model asks.
                        push_round_thinking_step(&mut round_thinking, executed_steps);
                        close_without_tools(tx, full_reply);
                        note_cut_off(tx, full_reply, cut);
                        break;
                    }

                    let mut assistant_blocks: Vec<Value> = Vec::new();
                    push_round_thinking_step(&mut round_thinking, executed_steps);
                    if !round_text.is_empty() {
                        assistant_blocks.push(json!({ "type": "text", "text": round_text }));
                        self.emit_round_note_step(chat_id, tx, &round_text, executed_steps);
                        full_reply.clear();
                    }
                    let mut user_results: Vec<Value> = Vec::new();
                    let mut ant_ids: Vec<String> = Vec::with_capacity(tool_blocks.len());
                    let mut ant_calls: Vec<(String, Value)> = Vec::with_capacity(tool_blocks.len());
                    let total = tool_blocks.len();
                    let mut rejected = Vec::with_capacity(total);
                    for (i, (tid, tname, raw_args)) in tool_blocks.into_iter().enumerate() {
                        let checked = parse_call_args(&raw_args, cut, ends_in_call && i + 1 == total);
                        rejected.push(checked.as_ref().err().copied());
                        let parsed_args = checked.unwrap_or_else(|_| json!({}));
                        assistant_blocks.push(json!({
                            "type": "tool_use",
                            "id": tid,
                            "name": tname,
                            "input": parsed_args
                        }));
                        ant_ids.push(tid);
                        ant_calls.push((tname, parsed_args));
                    }
                    let dispatched = self
                        .dispatch_main_tools_wave(
                            &ant_calls,
                            &rejected,
                            chat_id,
                            groupie_id,
                            active_model,
                            workspace_path,
                            permission_level,
                            browser_enabled,
                            computer_enabled,
                            tx,
                            executed_steps,
                        )
                        .await;
                    let mut report = TurnReport { chat_id, tx, executed_steps: &mut *executed_steps };
                    let note = self.after_tool_round(&mut report, &mut rounds, &mut instructions, round, &ant_calls, &dispatched);
                    for ((tid, (tname, _)), (tool_res, _)) in ant_ids
                        .into_iter()
                        .zip(ant_calls.into_iter())
                        .zip(dispatched.into_iter())
                    {
                        if let Some(b64) = read_tool_screenshot_b64(&tname, &tool_res) {
                            has_vision_input = true;
                            user_results.push(json!({
                                "type": "tool_result",
                                "tool_use_id": tid,
                                "content": [
                                    { "type": "text", "text": tool_res.to_string() },
                                    { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": b64 } }
                                ]
                            }));
                        } else {
                            user_results.push(json!({
                                "type": "tool_result",
                                "tool_use_id": tid,
                                "content": tool_res.to_string()
                            }));
                        }
                    }
                    if let Some(preamble) = self.collect_pending_injections(chat_id, &tx, &mut *executed_steps) {
                        inject_question_reply_into_anthropic_results(&mut user_results, &preamble);
                    }
                    if let Some(note) = note {
                        user_results.push(json!({ "type": "text", "text": note }));
                    }
                    ant_msgs.push(json!({ "role": "assistant", "content": assistant_blocks }));
                    ant_msgs.push(json!({ "role": "user", "content": user_results }));
                    if cut == Some(CutOff::ContextFull) {
                        if let Some(step) = trim_for_overflow(&mut ant_msgs) {
                            self.emit_turn_step(&mut TurnReport { chat_id, tx, executed_steps: &mut *executed_steps }, step);
                        }
                    }
                }
            }
            _ => {
                let mut oai_msgs = vec![json!({ "role": "system", "content": full_system })];
                oai_msgs.extend(msgs);
                if !attached_images.is_empty() {
                    if let Some(last) = oai_msgs.last_mut() {
                        let txt = last.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let mut blocks = vec![json!({ "type": "text", "text": txt })];
                        for (mime, b64) in attached_images {
                            blocks.push(json!({
                                "type": "image_url",
                                "image_url": { "url": format!("data:{mime};base64,{b64}") }
                            }));
                        }
                        if let Some(m) = last.as_object_mut() {
                            m.insert("content".into(), json!(blocks));
                        }
                    }
                }
                let tools_spec = openai_tools_spec(
                    browser_enabled,
                    computer_enabled,
                    include_sub_agents,
                    is_assistant,
                    allow_memory,
                    allow_episodic,
                    false,
                );
                let tools_spec = if params.voice_call {
                    filter_voice_call_spec(tools_spec, "openai")
                } else {
                    tools_spec
                };
                let mut force_reasoning_none = false;

                'rounds: for round in 0..rounds.max() {
                    let mut report = TurnReport { chat_id, tx, executed_steps: &mut *executed_steps };
                    if let Some(halt) = Halt::check(tx.is_closed()).filter(|_| round > 0) {
                        self.halt_turn(&mut report, halt, "No further rounds were started.", full_reply);
                        break;
                    }
                    let allow_tools = rounds.allows_tools(round);
                    let mut trimmed = false;
                    let mut stream = loop {
                        let req_oai = super::transcript_repair::apply_hygiene_and_repair(&oai_msgs, "openai");
                        let build_body = |override_effort: Option<&str>| {
                            let mut b = json!({
                                "model": active_model,
                                "stream": true,
                                "messages": req_oai
                            });
                            if let Some(obj) = b.as_object_mut() {
                                if allow_tools {
                                    obj.insert("tools".into(), tools_spec.clone());
                                }
                                if let Some(eff) = override_effort {
                                    obj.insert("reasoning_effort".into(), json!(eff));
                                } else if let Some(eff) = reasoning_effort {
                                    if let Some(mapped) = super::model_catalog::openai_effort_param(eff) {
                                        obj.insert("reasoning_effort".into(), json!(mapped));
                                    }
                                }
                            }
                            b
                        };

                        let send_oai = |body_val: &Value| {
                            let mut req = self
                                .http
                                .post(format!("{endpoint}/chat/completions"))
                                .header("accept-encoding", "identity");
                            if !api_key.is_empty() {
                                req = req.bearer_auth(api_key);
                            }
                            req.json(body_val)
                        };

                        let initial_effort = if force_reasoning_none { Some("none") } else { None };
                        let body = build_body(initial_effort);
                        let Some(mut reply) = self
                            .send_turn_request(&mut report, &retry, active_model, full_reply, || send_oai(&body))
                            .await?
                        else {
                            break 'rounds;
                        };

                        if let ProviderReply::Failed { status: 400, body: raw400 } = &reply {
                            let lower400 = raw400.to_lowercase();
                            if lower400.contains("reasoning_effort") || lower400.contains("reasoning") {
                                let req_eff = reasoning_effort.unwrap_or("medium");
                                let retry_body = if let Some(fallback_eff) =
                                    super::model_catalog::fallback_effort_from_400(req_eff, &lower400)
                                {
                                    if fallback_eff == "none" {
                                        force_reasoning_none = true;
                                    }
                                    build_body(Some(fallback_eff))
                                } else {
                                    force_reasoning_none = true;
                                    let mut b = build_body(None);
                                    if let Some(obj) = b.as_object_mut() {
                                        obj.remove("reasoning_effort");
                                    }
                                    b
                                };
                                let Some(next) = self
                                    .send_turn_request(&mut report, &retry, active_model, full_reply, || send_oai(&retry_body))
                                    .await?
                                else {
                                    break 'rounds;
                                };
                                reply = next;
                            }
                        }

                        match reply {
                            ProviderReply::Success(stream) => break stream,
                            ProviderReply::Failed { status, body: raw } => {
                                let parsed: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
                                let msg = parsed
                                    .pointer("/error/message")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(&raw);
                                if let Some(ve) = classify_vision_error(active_model, status, msg, has_vision_input) {
                                    return Err(ve);
                                }
                                if round > 0 && !trimmed && should_recover_overflow(status, msg) {
                                    if let Some(step) = trim_for_overflow(&mut oai_msgs) {
                                        self.emit_turn_step(&mut report, step);
                                        trimmed = true;
                                        continue;
                                    }
                                }
                                return Err(provider_error("", status, msg));
                            }
                        }
                    };

                    let mut tc_map: std::collections::BTreeMap<usize, (String, String, String)> =
                        std::collections::BTreeMap::new();
                    let mut round_text = String::new(); let mut round_thinking = String::new();
                    let mut inline_filter = InlineToolStreamFilter::new();
                    let mut raw_title_buf = String::new();
                    let mut cut = None;

                    while let Some(ev) = stream.next_event().await? {
                        cut = cut.or(cut_off(&ev));
                        if let Some(r) = ev.pointer("/choices/0/delta/reasoning_content").and_then(|v| v.as_str()) {
                            full_thinking.push_str(r); round_thinking.push_str(r);
                            crate::desktop_overlay::update_thought(&round_thinking);
                            emit_smooth_stream(&tx, "thinking", r).await;
                        }
                        if let Some(c) = ev.pointer("/choices/0/delta/content").and_then(|v| v.as_str()) {
                            if let Some(vis) = title_filter.push(c, &tx, &mut raw_title_buf) {
                                if let Some(clean_vis) = inline_filter.push(&vis) {
                                    full_reply.push_str(&clean_vis);
                                    round_text.push_str(&clean_vis);
                                    self.update_active_reply_tail(chat_id, &clean_vis);
                                    if first_answer_at.is_none() && !full_reply.is_empty() {
                                        *first_answer_at = Some(Instant::now());
                                    }
                                    emit_smooth_stream(&tx, "token", &clean_vis).await;
                                }
                            }
                        }
                        if let Some(tcs) = ev.pointer("/choices/0/delta/tool_calls").and_then(|v| v.as_array()) {
                            for tc in tcs {
                                let idx = tc.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                                let entry = tc_map.entry(idx).or_insert_with(|| (String::new(), String::new(), String::new()));
                                if let Some(id) = tc.get("id").and_then(|v| v.as_str()) {
                                    entry.0.push_str(id);
                                }
                                if let Some(n) = tc.pointer("/function/name").and_then(|v| v.as_str()) {
                                    entry.1.push_str(n);
                                }
                                if let Some(a) = tc.pointer("/function/arguments").and_then(|v| v.as_str()) {
                                    entry.2.push_str(a);
                                }
                            }
                        }
                    }

                    let (inline_tail, inline_calls) = inline_filter.finish();
                    if let Some(tail) = inline_tail {
                        full_reply.push_str(&tail);
                        round_text.push_str(&tail);
                        self.update_active_reply_tail(chat_id, &tail);
                        if first_answer_at.is_none() && !full_reply.is_empty() {
                            *first_answer_at = Some(Instant::now());
                        }
                        emit_smooth_stream(&tx, "token", &tail).await;
                    }
                    if tc_map.is_empty() && !inline_calls.is_empty() {
                        for (idx, (tname, raw_args)) in inline_calls.into_iter().enumerate() {
                            tc_map.insert(
                                idx,
                                (
                                    format!("call_{}", uuid::Uuid::new_v4().simple()),
                                    tname,
                                    raw_args,
                                ),
                            );
                        }
                    }

                    if tc_map.is_empty() {
                        let mut injected = self.collect_pending_injections(chat_id, &tx, &mut *executed_steps);
                        if injected.is_none() && allow_tools && self.has_running_sub_agents(chat_id, None).is_some() {
                            let _ = tx.send(("activity".to_string(), json!({ "kind": "subagent", "label": "Waiting for sub-agent(s) to finish…" })));
                            self.wait_for_sub_agents(chat_id, None, 120).await;
                            let _ = tx.send(("activity".to_string(), json!({ "clear": true })));
                            injected = self.collect_pending_injections(chat_id, &tx, &mut *executed_steps);
                        }
                        if let Some(preamble) = injected {
                            if allow_tools {
                                push_round_thinking_step(&mut round_thinking, executed_steps);
                                if !round_text.is_empty() {
                                    oai_msgs.push(json!({ "role": "assistant", "content": round_text }));
                                    self.emit_round_note_step(chat_id, tx, &round_text, executed_steps);
                                    full_reply.clear();
                                }
                                oai_msgs.push(json!({
                                    "role": "user",
                                    "content": preamble
                                }));
                                continue;
                            }
                        }
                        let dismissed = self.dismiss_unanswered_mid_questions(chat_id);
                        if !dismissed.is_empty() {
                            let _ = tx.send(("questions_dismissed".to_string(), json!({ "ids": dismissed })));
                        }
                        push_round_thinking_step(&mut round_thinking, executed_steps);
                        if !allow_tools {
                            close_without_tools(tx, full_reply);
                        }
                        note_cut_off(tx, full_reply, cut);
                        break;
                    }

                    let mut report = TurnReport { chat_id, tx, executed_steps: &mut *executed_steps };
                    if let Some(halt) = Halt::check(tx.is_closed()) {
                        self.halt_turn(&mut report, halt, "The requested tools were not run.", full_reply);
                        break;
                    }
                    if !allow_tools {
                        // A closing round never runs tools, even if the model asks.
                        push_round_thinking_step(&mut round_thinking, executed_steps);
                        close_without_tools(tx, full_reply);
                        note_cut_off(tx, full_reply, cut);
                        break;
                    }

                    let mut assistant_tcs: Vec<Value> = Vec::new();
                    let mut tool_msgs: Vec<Value> = Vec::new();
                    let mut extra_vision_msgs: Vec<Value> = Vec::new();
                    push_round_thinking_step(&mut round_thinking, executed_steps);
                    if !round_text.is_empty() {
                        self.emit_round_note_step(chat_id, tx, &round_text, executed_steps);
                        full_reply.clear();
                    }
                    let mut oai_ids: Vec<String> = Vec::with_capacity(tc_map.len());
                    let mut oai_calls: Vec<(String, Value)> = Vec::with_capacity(tc_map.len());
                    let total = tc_map.len();
                    let mut rejected = Vec::with_capacity(total);
                    for (i, (_, (tid, tname, raw_args))) in tc_map.into_iter().enumerate() {
                        let call_id = if tid.is_empty() {
                            format!("call_{}", uuid::Uuid::new_v4().simple())
                        } else {
                            tid
                        };
                        let checked = parse_call_args(&raw_args, cut, i + 1 == total);
                        rejected.push(checked.as_ref().err().copied());
                        // The history must stay valid JSON, whatever arrived.
                        let sent_args = if checked.is_err() || raw_args.trim().is_empty() { "{}" } else { &raw_args };
                        assistant_tcs.push(json!({
                            "id": call_id,
                            "type": "function",
                            "function": { "name": tname, "arguments": sent_args }
                        }));
                        let parsed_args = checked.unwrap_or_else(|_| json!({}));
                        oai_ids.push(call_id);
                        oai_calls.push((tname, parsed_args));
                    }
                    let dispatched = self
                        .dispatch_main_tools_wave(
                            &oai_calls,
                            &rejected,
                            chat_id,
                            groupie_id,
                            active_model,
                            workspace_path,
                            permission_level,
                            browser_enabled,
                            computer_enabled,
                            tx,
                            executed_steps,
                        )
                        .await;
                    let mut report = TurnReport { chat_id, tx, executed_steps: &mut *executed_steps };
                    let note = self.after_tool_round(&mut report, &mut rounds, &mut instructions, round, &oai_calls, &dispatched);
                    for ((call_id, (tname, _)), (tool_res, _)) in oai_ids
                        .into_iter()
                        .zip(oai_calls.into_iter())
                        .zip(dispatched.into_iter())
                    {
                        if let Some(b64) = read_tool_screenshot_b64(&tname, &tool_res) {
                            has_vision_input = true;
                            extra_vision_msgs.push(json!({
                                "role": "user",
                                "content": [
                                    { "type": "text", "text": "Captured screenshot image:" },
                                    { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{b64}") } }
                                ]
                            }));
                        }
                        tool_msgs.push(json!({
                            "role": "tool",
                            "tool_call_id": call_id,
                            "content": tool_res.to_string()
                        }));
                    }
                    if let Some(preamble) = self.collect_pending_injections(chat_id, &tx, &mut *executed_steps) {
                        inject_question_reply_into_openai_tools(&mut tool_msgs, &preamble);
                    }
                    oai_msgs.push(json!({
                        "role": "assistant",
                        "content": if round_text.is_empty() { Value::Null } else { json!(round_text) },
                        "tool_calls": assistant_tcs
                    }));
                    oai_msgs.extend(tool_msgs);
                    oai_msgs.extend(extra_vision_msgs);
                    if let Some(note) = note {
                        oai_msgs.push(json!({ "role": "user", "content": note }));
                    }
                }
            }
        }
        Ok(())
    }
}
