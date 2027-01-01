use super::*;

impl LlmService {
    pub fn pick_fast_model_for_btw(
        &self,
        preferred_model_id: &str,
    ) -> Result<Option<(Value, String)>, String> {
        let providers = self.db.list_providers(true)?;
        // 1. Prefer an explicitly configured fast/fallback routing model when present
        if let Ok(routing) = self.db.get_routing() {
            for key in ["fastCompaction", "fastModel", "fastModelId", "fallbackModelId"] {
                if let Some(candidate) = routing.get(key).and_then(|v| v.as_str()) {
                    if let Some(found) = find_exact_provider_model(&providers, candidate) {
                        return Ok(Some(found));
                    }
                }
            }
        }
        // 2. Pick a faster/lighter sibling from the active provider's fetched models by tier keyword
        let active_provider = find_exact_provider_model(&providers, preferred_model_id);
        let active_prov_id = active_provider
            .as_ref()
            .and_then(|(p, _)| p.get("id").and_then(|v| v.as_str()))
            .map(|s| s.to_string());
        if let Some((ref prov, _)) = active_provider {
            if let Some(models) = prov.get("models").and_then(|v| v.as_array()) {
                for token in FAST_TIER_TOKENS {
                    if let Some(m) = models.iter().filter_map(|v| v.as_str()).find(|m| {
                        let low = m.to_lowercase();
                        low.contains(token) && !is_non_chat_or_heavy_tier(&low)
                    }) {
                        return Ok(Some((prov.clone(), m.to_string())));
                    }
                }
            }
        }
        // 3. Otherwise scan other configured providers with API keys for a fast-tier text model
        for token in FAST_TIER_TOKENS {
            for p in &providers {
                if !p.get("hasKey").and_then(|v| v.as_bool()).unwrap_or(false) {
                    continue;
                }
                if active_prov_id.as_deref().is_some()
                    && p.get("id").and_then(|v| v.as_str()) == active_prov_id.as_deref()
                {
                    continue;
                }
                if let Some(models) = p.get("models").and_then(|v| v.as_array()) {
                    if let Some(m) = models.iter().filter_map(|v| v.as_str()).find(|m| {
                        let low = m.to_lowercase();
                        low.contains(token) && !is_non_chat_or_heavy_tier(&low)
                    }) {
                        return Ok(Some((p.clone(), m.to_string())));
                    }
                }
            }
        }
        // 4. Fall back to the active chat's own model (or first configured model)
        if active_provider.is_some() {
            return Ok(active_provider);
        }
        self.find_provider_for_model(preferred_model_id)
    }

    pub(super) fn build_ephemeral_snapshot_and_history(
        &self,
        chat_id: &str,
        history: &[Value],
        workspace_path: Option<&str>,
    ) -> (String, Vec<Value>) {
        let active_snapshot = {
            let map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            map.get(chat_id).cloned()
        };
        let browser_state = self.browser.state_json();
        let browser_url = browser_state
            .get("currentUrl")
            .and_then(|v| v.as_str())
            .or_else(|| browser_state.get("url").and_then(|v| v.as_str()))
            .unwrap_or("")
            .trim()
            .to_string();
        let browser_title = browser_state
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        let mut ctx_lines: Vec<String> = Vec::new();
        if let Some(ws) = workspace_path.map(|s| s.trim()).filter(|s| !s.is_empty()) {
            ctx_lines.push(format!("- Workspace: {ws}"));
        }
        if !browser_url.is_empty() && browser_url != "about:blank" {
            if browser_title.is_empty() {
                ctx_lines.push(format!("- Active in-app browser URL: {browser_url}"));
            } else {
                ctx_lines.push(format!("- Active in-app browser: \"{browser_title}\" ({browser_url})"));
            }
        }
        if let Some(ref st) = active_snapshot {
            ctx_lines.push("- Main agent status: CURRENTLY RUNNING".to_string());
            if !st.user_prompt.is_empty() {
                ctx_lines.push(format!("- Main task prompt: {}", st.user_prompt));
            }
            if !st.recent_steps.is_empty() {
                ctx_lines.push(format!(
                    "- Recent tool steps:\n  - {}",
                    st.recent_steps.join("\n  - ")
                ));
            }
            if let Some(ref qsum) = st.active_question_summary {
                ctx_lines.push(format!(
                    "- Open inline question from the main agent (continuing to work while waiting):\n{qsum}"
                ));
            }
            let tail = st.partial_reply_tail.trim();
            if !tail.is_empty() {
                ctx_lines.push(format!("- Main agent partial reply so far:\n{tail}"));
            }
        } else {
            ctx_lines.push("- Main agent status: idle".to_string());
        }
        ctx_lines.push(format!(
            "- Current Local Date/Time: {}",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S %Z")
        ));

        let snapshot = if ctx_lines.is_empty() {
            String::new()
        } else {
            format!("\n\n[Read-Only Live Snapshot]\n{}", ctx_lines.join("\n"))
        };

        let mut msgs: Vec<Value> = Vec::new();
        for h in history.iter().rev().take(10).rev() {
            if h.get("ephemeral").and_then(|v| v.as_bool()) == Some(true) {
                continue;
            }
            let role = h.get("role").and_then(|v| v.as_str()).unwrap_or("user");
            if role != "user" && role != "assistant" && role != "head-agent" {
                continue;
            }
            let raw_text = h.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let clean = sanitize_history_text(raw_text);
            if clean.is_empty() {
                continue;
            }
            let truncated: String = clean.chars().take(1200).collect();
            let norm_role = if role == "user" { "user" } else { "assistant" };
            let stamped = if norm_role == "user" {
                format_msg_with_time(h, &truncated)
            } else {
                strip_leading_timestamp_prefix(&truncated)
            };
            push_merged_msg(&mut msgs, norm_role, &stamped);
        }
        (snapshot, msgs)
    }

    pub(super) async fn call_exact_model(
        &self,
        preferred_model_id: &str,
        system: &str,
        msgs: Vec<Value>,
        max_tokens: u32,
    ) -> Result<(String, String), String> {
        let providers = self.db.list_providers(true)?;
        let picked = find_exact_provider_model(&providers, preferred_model_id)
            .or(self.find_provider_for_model(preferred_model_id)?);
        let Some((prov, resolved_model)) = picked else {
            return Err("No API key or selected model is configured yet.".to_string());
        };
        self.call_single_turn_model(&prov, &resolved_model, system, msgs, max_tokens)
            .await
    }

    pub(crate) async fn call_fast_ephemeral_model(
        &self,
        preferred_model_id: &str,
        system: &str,
        msgs: Vec<Value>,
        max_tokens: u32,
    ) -> Result<(String, String), String> {
        let Some((prov, resolved_model)) = self.pick_fast_model_for_btw(preferred_model_id)? else {
            return Err("No API key or selected model is configured yet.".to_string());
        };
        self.call_single_turn_model(&prov, &resolved_model, system, msgs, max_tokens)
            .await
    }

    pub(super) async fn call_single_turn_model(
        &self,
        prov: &Value,
        resolved_model: &str,
        system: &str,
        msgs: Vec<Value>,
        max_tokens: u32,
    ) -> Result<(String, String), String> {
        let kind = prov.get("provider").and_then(|v| v.as_str()).unwrap_or("openai");
        let endpoint = prov
            .get("endpoint")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim_end_matches('/');
        let api_key = prov.get("apiKey").and_then(|v| v.as_str()).unwrap_or("").trim();

        let raw_answer = match kind {
            "anthropic" => {
                let resp = self
                    .http
                    .post(format!("{endpoint}/messages"))
                    .header("x-api-key", api_key)
                    .header("anthropic-version", "2023-06-01")
                    .json(&json!({
                        "model": resolved_model,
                        "max_tokens": max_tokens,
                        "system": system,
                        "messages": msgs
                    }))
                    .send()
                    .await
                    .map_err(|e| format_reqwest_err(&e))?;
                let status = resp.status();
                let raw = resp.text().await.map_err(|e| e.to_string())?;
                let body: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({ "raw": raw }));
                if !status.is_success() {
                    let msg = body
                        .pointer("/error/message")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&raw);
                    return Err(format!("Anthropic HTTP {}: {msg}", status.as_u16()));
                }
                // Only a reply without a `content` array is passed through raw: one with
                // just a thinking block is empty, not an answer.
                body.get("content")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter(|b| b.get("type").and_then(|v| v.as_str()) == Some("text"))
                            .filter_map(|b| b.get("text").and_then(|v| v.as_str()))
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or(raw)
            }
            "gemini" => {
                let contents: Vec<Value> = msgs
                    .iter()
                    .map(|m| {
                        let r = if m.get("role").and_then(|v| v.as_str()) == Some("assistant") {
                            "model"
                        } else {
                            "user"
                        };
                        json!({
                            "role": r,
                            "parts": [{ "text": m.get("content").and_then(|v| v.as_str()).unwrap_or("") }]
                        })
                    })
                    .collect();
                let resp = self
                    .http
                    .post(format!("{endpoint}/models/{resolved_model}:generateContent"))
                    .header("x-goog-api-key", api_key)
                    .json(&json!({
                        "systemInstruction": { "parts": [{ "text": system }] },
                        "contents": contents,
                        "generationConfig": { "maxOutputTokens": max_tokens.max(1024) }
                    }))
                    .send()
                    .await
                    .map_err(|e| format_reqwest_err(&e))?;
                let status = resp.status();
                let raw = resp.text().await.map_err(|e| e.to_string())?;
                let body: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({ "raw": raw }));
                if !status.is_success() {
                    let msg = body
                        .pointer("/error/message")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&raw);
                    return Err(format!("Gemini HTTP {}: {msg}", status.as_u16()));
                }
                let parts = body
                    .pointer("/candidates/0/content/parts")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                let joined: String = parts
                    .iter()
                    .filter(|p| !p.get("thought").and_then(|v| v.as_bool()).unwrap_or(false))
                    .filter_map(|p| p.get("text").and_then(|v| v.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n");
                if !joined.trim().is_empty() {
                    joined
                } else {
                    parts
                        .iter()
                        .filter_map(|p| p.get("text").and_then(|v| v.as_str()))
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            }
            _ => {
                let mut oai_msgs = vec![json!({ "role": "system", "content": system })];
                oai_msgs.extend(msgs);
                let mut req = self.http.post(format!("{endpoint}/chat/completions"));
                if !api_key.is_empty() {
                    req = req.bearer_auth(api_key);
                }
                let resp = req
                    .json(&json!({
                        "model": resolved_model,
                        "messages": oai_msgs
                    }))
                    .send()
                    .await
                    .map_err(|e| format_reqwest_err(&e))?;
                let status = resp.status();
                let raw = resp.text().await.map_err(|e| e.to_string())?;
                let body: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({ "raw": raw }));
                if !status.is_success() {
                    let msg = body
                        .pointer("/error/message")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&raw);
                    return Err(format!("Provider HTTP {}: {msg}", status.as_u16()));
                }
                body.pointer("/choices/0/message/content")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or(raw)
            }
        };

        let (no_title, _) = strip_chat_title_tags(&raw_answer);
        let cleaned = strip_outer_btw_fence(&no_title).trim().to_string();
        if cleaned.is_empty() {
            return Err("Model returned an empty ephemeral reply.".to_string());
        }
        Ok((cleaned, resolved_model.to_string()))
    }

    pub async fn maybe_extract_and_save_memories(
        &self,
        preferred_model_id: &str,
        user_text: &str,
        assistant_reply: &str,
        target_chat_id: Option<&str>,
        allow_episodic: bool,
    ) -> (Vec<Value>, Option<Value>) {
        let trimmed = user_text.trim();
        if trimmed.chars().count() < 6
            || trimmed.starts_with("/btw")
            || trimmed.starts_with("/schedule")
            || trimmed.starts_with("/shell ")
            || trimmed.starts_with("/ps ")
            || trimmed.starts_with("/doc ")
            || trimmed.starts_with("/orkas ")
            || trimmed.starts_with("[User Answered Your Question]")
        {
            return (Vec::new(), None);
        }
        // Per-chat isolation: when `target_chat_id` is Some, read/write ONLY that chat's `memories`.
        // Only when `target_chat_id` is None (Main Assistant) may global shared memory be modified.
        let existing = if let Some(cid) = target_chat_id {
            self.db.list_chat_memories(cid).unwrap_or_default()
        } else {
            self.db.list_assistant_memories().unwrap_or_default()
        };
        let existing_lines: Vec<String> = existing
            .iter()
            .take(60)
            .filter_map(|m| {
                let tier = m.get("tier").and_then(|v| v.as_str()).unwrap_or("preference");
                let title = m.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let content = m.get("content").and_then(|v| v.as_str()).unwrap_or("");
                if content.is_empty() {
                    None
                } else {
                    Some(format!("- [{tier}] {title}: {content}"))
                }
            })
            .collect();
        let existing_block = if existing_lines.is_empty() {
            "(none yet)".to_string()
        } else {
            existing_lines.join("\n")
        };
        let now_local_str = chrono::Local::now().format("%Y-%m-%d %H:%M:%S %Z").to_string();
        let tier_enum = if allow_episodic {
            "\"user_profile\"|\"preference\"|\"episodic\""
        } else {
            "\"user_profile\"|\"preference\""
        };
        let tier_rules = if allow_episodic {
            MEMORY_TIER_RULES
        } else {
            MEMORY_TIER_RULES_NO_EPISODIC
        };
        let sys = format!(
            "You are a strict memory classifier for a personal AI assistant.\n\
             Current Local Date/Time: {now_local_str}\n\
             Decide whether the user's latest message contains any durable, reusable information worth remembering.\n\
             {tier_rules}\n\
             - Return ONLY valid JSON with no extra text: {{\"save\":[{{\"tier\":{tier_enum},\"title\":\"2-5 words\",\"content\":\"One clear sentence about the user strictly belonging to that tier.\"}}]}}\n\
             - If nothing should be saved, return {{\"save\":[]}}.\n\n\
             Existing Memories:\n{existing_block}"
        );
        let clipped_user: String = trimmed.chars().take(1500).collect();
        let clipped_reply: String = assistant_reply.trim().chars().take(600).collect();
        let msgs = vec![json!({
            "role": "user",
            "content": format!("User message:\n{clipped_user}\n\nAssistant reply (for context only):\n{clipped_reply}")
        })];
        let Ok((raw, _)) = self
            .call_fast_ephemeral_model(preferred_model_id, &sys, msgs, 1024)
            .await
        else {
            return (Vec::new(), None);
        };
        let Some(parsed) = extract_first_json_object(&raw) else {
            return (Vec::new(), None);
        };
        let Some(items) = parsed.get("save").and_then(|v| v.as_array()) else {
            return (Vec::new(), None);
        };
        let mut added: Vec<Value> = Vec::new();
        let mut updated_chat: Option<Value> = None;
        for item in items.iter().take(4) {
            let content = item
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if content.chars().count() < 4 {
                continue;
            }
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let raw_tier = item
                .get("tier")
                .and_then(|v| v.as_str())
                .unwrap_or("preference");
            let norm_tier = ZetoDb::normalize_memory_tier(raw_tier);
            if norm_tier == "episodic" && !allow_episodic {
                continue;
            }
            let stamped = stamp_episodic_if_needed(norm_tier, content);
            if let Some(cid) = target_chat_id {
                if let Ok((Some(entry), saved_chat)) =
                    self.db.add_chat_memory_dedup(cid, norm_tier, title, &stamped, None)
                {
                    added.push(entry);
                    updated_chat = Some(saved_chat);
                }
            } else if let Ok((Some(entry), _)) =
                self.db.add_assistant_memory_dedup(norm_tier, title, &stamped, None)
            {
                added.push(entry);
            }
        }
        (added, updated_chat)
    }

    pub async fn apply_memory_edit_instruction(
        &self,
        preferred_model_id: &str,
        tier: &str,
        instruction: &str,
    ) -> Result<(String, Vec<Value>), String> {
        let norm_tier = crate::db::ZetoDb::normalize_memory_tier(tier);
        let all = self.db.list_assistant_memories()?;
        let cur_tier: Vec<Value> = all
            .iter()
            .filter(|m| m.get("tier").and_then(|v| v.as_str()) == Some(norm_tier))
            .cloned()
            .collect();
        let sys = format!(
            "You update a user's persistent '{norm_tier}' memory list according to their instruction.\n\
             You may add, edit, merge, or remove entries in this tier only. Keep entries that are not affected, and ensure every entry strictly fits '{norm_tier}'.\n\
             {MEMORY_TIER_RULES}\n\
             Return ONLY valid JSON: {{\"summary\":\"Short confirmation\",\"entries\":[{{\"title\":\"2-5 words\",\"content\":\"Clear sentence\",\"pinned\":true}}]}}"
        );
        let msgs = vec![json!({
            "role": "user",
            "content": format!(
                "Current '{norm_tier}' entries:\n{}\n\nUser instruction:\n{}",
                serde_json::to_string_pretty(&cur_tier).unwrap_or_else(|_| "[]".to_string()),
                instruction.trim()
            )
        })];
        if let Ok((raw, _)) = self
            .call_fast_ephemeral_model(preferred_model_id, &sys, msgs, 1536)
            .await
        {
            if let Some(parsed) = extract_first_json_object(&raw) {
                if let Some(entries) = parsed.get("entries").and_then(|v| v.as_array()) {
                    let updated = self
                        .db
                        .replace_assistant_memories_for_tier(norm_tier, entries.clone())?;
                    let summary = parsed
                        .get("summary")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("Updated memory.")
                        .to_string();
                    return Ok((summary, updated));
                }
            }
        }
        let (_, updated) = self
            .db
            .add_assistant_memory_dedup(norm_tier, "", instruction.trim(), None)?;
        Ok(("Saved note to memory.".to_string(), updated))
    }

    pub async fn answer_btw_ephemeral(
        &self,
        chat_id: &str,
        chat_model_id: &str,
        history: &[Value],
        workspace_path: Option<&str>,
        question: &str,
    ) -> Result<Value, String> {
        let q = question.trim();
        if q.is_empty() {
            return Err("BTW question cannot be empty.".to_string());
        }
        let (snapshot, mut msgs) =
            self.build_ephemeral_snapshot_and_history(chat_id, history, workspace_path);
        let mut system = String::from(
            "You are Zeto's ephemeral BTW side-channel assistant. Answer the user's quick side question immediately while the main agent works undisturbed.\n\
             Rules:\n\
             - Reply ONLY with the plain, helpful answer text (1-4 short sentences, or a few concise bullets when clearer).\n\
             - Do NOT repeat the user's question, do NOT wrap the reply in ```btw fences, do NOT output Q:/A: prefixes, and NEVER output [[CHAT_TITLE:...]].\n\
             - You are strictly read-only and cannot run tools, open pages, click buttons, or modify the main agent's task. Never claim you performed an action.\n\
             - If the user asks you to perform a new action (like opening a site, clicking a link, or editing a file), answer directly based on current state if it's already done, or briefly note that BTW is read-only and suggest clicking **Steer** to redirect the main agent.\n\
             - Keep the tone crisp, accurate, and easy to scan."
        );
        system.push_str(&snapshot);
        msgs.push(json!({
            "role": "user",
            "content": format!("[{} | BTW side question]\n{q}", now_local_stamp())
        }));

        let (cleaned_answer, resolved_model) = self
            .call_exact_model(chat_model_id, &system, msgs, 512)
            .await?;

        Ok(json!({
            "id": format!("btw-{}", uuid::Uuid::new_v4().simple()),
            "question": q,
            "answer": cleaned_answer,
            "modelId": resolved_model,
            "timestamp": now_time_label(),
            "ephemeral": true
        }))
    }

    pub async fn acknowledge_question_ephemeral(
        &self,
        chat_id: &str,
        chat_model_id: &str,
        history: &[Value],
        workspace_path: Option<&str>,
        formatted_qa: &str,
        delivered_to_active: bool,
    ) -> Result<(String, String), String> {
        let (snapshot, mut msgs) =
            self.build_ephemeral_snapshot_and_history(chat_id, history, workspace_path);
        let mut system = if delivered_to_active {
            String::from(
                "You are Zeto's ephemeral fast-model side channel. The user just answered an inline question posted by the main agent.\n\
                 Their answer has already been queued for delivery to the main agent on its next tool step without stopping it.\n\
                 Rules:\n\
                 - Reply in 1 short, crisp sentence confirming how their answer will be passed along (and briefly answer if their custom text asks a quick read-only question).\n\
                 - Do NOT wrap in fences, do NOT repeat the full question verbatim, do NOT claim you executed tools, and NEVER output [[CHAT_TITLE:...]]."
            )
        } else {
            String::from(
                "You are Zeto's ephemeral fast-model side channel. The user just answered an inline question posted by the main agent, after the main turn already finished.\n\
                 Rules:\n\
                 - Reply in 1-2 short, helpful sentences acknowledging their choice (and briefly note they can click **Send to agent** if they want the main agent to run a new turn with it).\n\
                 - If their custom text asks a quick read-only question you can answer directly from context, answer it concisely.\n\
                 - Do NOT wrap in fences, do NOT claim you executed tools, and NEVER output [[CHAT_TITLE:...]]."
            )
        };
        system.push_str(&snapshot);
        msgs.push(json!({
            "role": "user",
            "content": format!("[{} | Ephemeral reply to ask_user question]\n{formatted_qa}", now_local_stamp())
        }));
        self.call_fast_ephemeral_model(chat_model_id, &system, msgs, 220)
            .await
    }

    pub(super) fn post_user_question(
        &self,
        chat_id: &str,
        args: &Value,
        tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    ) -> (Value, Value) {
        let qid = format!("uq-{}", uuid::Uuid::new_v4().simple());
        let prompt = normalize_ask_user_args(chat_id, &qid, args);
        let first_q = prompt
            .pointer("/questions/0/question")
            .and_then(|v| v.as_str())
            .unwrap_or("Posted a question for the user")
            .to_string();
        let q_count = prompt
            .get("questions")
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(1);
        {
            let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut(chat_id) {
                st.user_questions.push(prompt.clone());
                let pending_lines: Vec<String> = st
                    .user_questions
                    .iter()
                    .filter(|p| p.get("status").and_then(|v| v.as_str()) == Some("pending"))
                    .map(summarize_question_prompt)
                    .filter(|s| !s.is_empty())
                    .collect();
                st.active_question_summary = if pending_lines.is_empty() {
                    None
                } else {
                    Some(pending_lines.join("\n"))
                };
            }
        }
        let is_mid = prompt.get("kind").and_then(|v| v.as_str()) == Some("mid");
        let _ = tx.send(("question".to_string(), prompt));
        let kind_str = if is_mid { "mid" } else { "final" };
        let short_q: String = first_q.chars().take(80).collect();
        let label = if q_count > 1 {
            format!("Asked user ({q_count}): {short_q}")
        } else {
            format!("Asked user: {short_q}")
        };
        let detail = if is_mid {
            "Mid-task question — continuing while awaiting reply"
        } else {
            "Final question — wakes and continues when answered"
        };
        let step_json = json!({
            "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
            "kind": "tool",
            "label": label,
            "detail": detail,
            "duration": "0ms"
        });
        let note = if is_mid {
            "Your MID question is shown inline. Do NOT stop or wait — continue working on the task right now. If the user answers before you finish, their question and answer will be injected on top of your next tool response; if left unanswered when you write your final output, it disappears automatically."
        } else {
            "Your FINAL question is shown inline. Do NOT repeat the exact same question verbatim in plain text. Wrap up briefly (or return no extra text) and end this turn now — when the user answers and presses Enter, your turn will automatically wake up and continue with their answer."
        };
        let tool_res = json!({
            "ok": true,
            "status": "posted",
            "kind": kind_str,
            "questionId": qid,
            "note": note
        });
        (tool_res, step_json)
    }

    pub fn enqueue_btw_if_active(&self, chat_id: &str, question: &str) -> bool {
        let q = question.trim();
        if q.is_empty() {
            return false;
        }
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(st) = map.get_mut(chat_id) {
            st.queued_btw.push(q.to_string());
            true
        } else {
            false
        }
    }

    pub(super) fn take_queued_btw(&self, chat_id: &str) -> Vec<String> {
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        map.get_mut(chat_id)
            .map(|st| std::mem::take(&mut st.queued_btw))
            .unwrap_or_default()
    }

    pub(super) fn take_queued_agent_updates(&self, chat_id: &str) -> Vec<String> {
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        map.get_mut(chat_id)
            .map(|st| std::mem::take(&mut st.queued_agent_updates))
            .unwrap_or_default()
    }

    pub(super) fn collect_pending_injections(
        &self,
        chat_id: &str,
        tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
        executed_steps: &mut Vec<Value>,
    ) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        let btw_questions = self.take_queued_btw(chat_id);
        if !btw_questions.is_empty() {
            for q in &btw_questions {
                let step = json!({
                    "id": format!("step-btw-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": "Delivering BTW to active model",
                    "detail": q.chars().take(120).collect::<String>(),
                    "btwQuestion": q,
                    "duration": "0ms"
                });
                let _ = tx.send(("step".to_string(), step.clone()));
                executed_steps.push(step);
            }
            let block = btw_questions
                .iter()
                .map(|q| {
                    format!(
                        "[BTW Side Question from User]\nUser asked: {q}\n\
                         Answer this briefly in a ```btw block in your VISIBLE reply text (NOT inside internal thinking/reasoning), BEFORE calling any more tools, using this exact format:\n\
                         ```btw\nQ: {q}\nA: <concise answer>\n```\n\
                         After answering, continue your current work undisturbed without losing progress."
                    )
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            parts.push(block);
        }
        let q_replies = self.take_queued_question_replies(chat_id);
        if !q_replies.is_empty() {
            emit_question_replies_resolved(tx, executed_steps, &q_replies);
            parts.push(combine_question_replies_preamble(&q_replies));
        }
        let agent_updates = self.take_queued_agent_updates(chat_id);
        if !agent_updates.is_empty() {
            parts.push(agent_updates.join("\n\n"));
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("\n\n"))
        }
    }

    pub(super) fn has_running_sub_agents(&self, chat_id: &str, filter: Option<&str>) -> Option<Arc<tokio::sync::Notify>> {
        let map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        let st = map.get(chat_id)?;
        let f_norm = filter.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
        let running = st.sub_agents.iter().any(|sa| {
            if sa.status != "running" {
                return false;
            }
            if let Some(ref f) = f_norm {
                sa.id.eq_ignore_ascii_case(f) || sa.name.to_lowercase() == *f
            } else {
                !sa.background
            }
        });
        if running {
            Some(st.sub_agent_notify.clone())
        } else {
            None
        }
    }

    pub(super) async fn wait_for_sub_agents(&self, chat_id: &str, filter: Option<&str>, timeout_secs: u64) {
        let deadline = Instant::now() + Duration::from_secs(timeout_secs);
        loop {
            let Some(notify) = self.has_running_sub_agents(chat_id, filter) else {
                return;
            };
            let now = Instant::now();
            if now >= deadline {
                return;
            }
            let rem = deadline.saturating_duration_since(now).min(Duration::from_secs(2));
            let _ = tokio::time::timeout(rem, notify.notified()).await;
        }
    }

}
