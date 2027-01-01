use super::project_instructions::{insert_into_system, ProjectInstructions};
use super::round_policy::main_turn_rounds;
use super::turn_recovery::keep_partial_work;
use super::turn_stream_providers::{StreamTurnParams, StreamTurnState};
use super::*;

impl LlmService {
    #[allow(clippy::too_many_arguments)]
    pub async fn run_turn_stream(
        &self,
        chat_id: &str,
        groupie_id: Option<&str>,
        model_id: &str,
        reasoning_effort: Option<&str>,
        system_prompt: &str,
        history: &[Value],
        user_text: &str,
        attachments: &[Value],
        workspace_path: Option<&str>,
        permission_level: &str,
        execution_mode: &str,
        needs_title: bool,
        tx: tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    ) -> Result<(String, String, String, Vec<Value>, Option<String>, StreamMetrics), String> {

        let trimmed = user_text.trim();
        // Slash commands run directly and emit as a single token chunk
        if trimmed.starts_with("/shell ")
            || trimmed.starts_with("/ps ")
            || trimmed.starts_with("/doc ")
            || trimmed.starts_with("/orkas ")
        {
            if chat_id == "head-assistant" {
                let msg = "I'm your Personal Assistant/coordinator, so I don't run shell commands or generate files directly. Ask me to spin up a sub-agent to handle that for you.";
                let _ = tx.send(("token".to_string(), json!({ "delta": msg })));
                return Ok((msg.to_string(), String::new(), model_id.to_string(), Vec::new(), None, StreamMetrics::default()));
            }
            let res = self
                .run_turn(model_id, system_prompt, history, user_text, workspace_path, permission_level)
                .await?;
            let reply = res.get("reply").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let _ = tx.send(("token".to_string(), json!({ "delta": reply })));
            return Ok((reply, String::new(), model_id.to_string(), Vec::new(), None, StreamMetrics::default()));
        }

        let Some((prov, resolved_model)) = self.find_provider_for_model(model_id)? else {
            let msg = "No API key or selected model is configured yet.\n\nOpen **Settings → Model API Keys**, add a key, click **Fetch models**, and select the models you want to use.".to_string();
            let _ = tx.send(("token".to_string(), json!({ "delta": msg })));
            return Ok((msg, String::new(), model_id.to_string(), Vec::new(), None, StreamMetrics::default()));
        };

        let active_model = resolved_model.as_str();
        let kind = prov.get("provider").and_then(|v| v.as_str()).unwrap_or("openai");
        let endpoint = prov
            .get("endpoint")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim_end_matches('/');
        let api_key = prov.get("apiKey").and_then(|v| v.as_str()).unwrap_or("").trim();
        let ui_settings = self.db.get_ui_settings().unwrap_or_else(|_| json!({}));
        let browser_enabled = ui_settings
            .get("browserSkillEnabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let computer_enabled = ui_settings
            .get("computerSkillEnabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let (max_sub_agents, compact_size_tokens, agent_character, active_sub_summary) = {
            let map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            map.get(chat_id)
                .map(|st| {
                    let summary = st
                        .sub_agents
                        .iter()
                        .filter(|s| s.status != "stopped")
                        .map(|s| {
                            let em_part = if s.emoji.is_empty() {
                                String::new()
                            } else {
                                format!("emoji: {}, ", s.emoji)
                            };
                            format!(
                                "    * `{}` ({em_part}model: {}, permission: {}, status: {})",
                                s.id, s.model_id, s.permission_level, s.status
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    (
                        st.max_sub_agents,
                        st.compact_size_tokens,
                        st.agent_character.clone(),
                        summary,
                    )
                })
                .unwrap_or((0, 450_000, "balanced".to_string(), String::new()))
        };
        let is_assistant = chat_id == "head-assistant";
        let is_agent_chat = !is_assistant && self.is_agent_chat_id(chat_id);
        let is_org_chat = !is_assistant
            && self
                .db
                .get_chat(chat_id)
                .ok()
                .flatten()
                .map(|c| crate::server::org_governance::is_org_chat_record(&c))
                .unwrap_or(false);
        let allow_memory = !is_agent_chat && !is_org_chat;
        let mem_scope = if allow_memory {
            self.resolve_chat_memory_scope(chat_id)
        } else {
            ChatMemoryScope::Blocked
        };
        let allow_episodic = matches!(
            mem_scope,
            ChatMemoryScope::Assistant
                | ChatMemoryScope::GroupieDefault(_)
                | ChatMemoryScope::GroupieIndividual(_)
        );
        let compact_size_tokens = if is_org_chat {
            crate::server::org_settings::load_org_settings(&self.db).compact_size_tokens
        } else {
            compact_size_tokens
        };
        let max_sub_agents = if is_agent_chat || is_org_chat { 0 } else { max_sub_agents };
        let is_voice_call = is_assistant && execution_mode == "voice_call";
        let include_sub_agents = if is_agent_chat || is_org_chat {
            false
        } else {
            is_assistant || is_voice_call || max_sub_agents > 0 || !active_sub_summary.is_empty()
        };
        let browser_enabled = if is_assistant { false } else { browser_enabled };
        let computer_enabled = if is_assistant || is_agent_chat || is_org_chat { false } else { computer_enabled };
        let assistant_name = if is_assistant {
            self.db
                .get_assistant()
                .ok()
                .and_then(|a| {
                    a.get("name")
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToString::to_string)
                })
                .unwrap_or_else(|| "Zeto".to_string())
        } else {
            "Zeto".to_string()
        };
        let mut full_system = if is_org_chat {
            let (role_header, role_kind) = tool_org::resolve_org_prompt_role(&self.db, chat_id);
            let mut ctx_with_paths = system_prompt.to_string();
            if let Some(scope) = crate::server::org_workspace::compute_org_fs_scope(&self.db, chat_id) {
                ctx_with_paths.push_str(&format!(
                    "\n\n[Records & Rule Book]\n- Record folder (log every task, decision, source, and outcome in RECORDS.md): {}\n- Rule Book (read-only for everyone; synced from Settings): {}",
                    scope.own_folder.display(),
                    scope.rulebook.display()
                ));
            }
            build_org_system_prompt(
                &role_header,
                role_kind,
                browser_enabled,
                workspace_path,
                permission_level,
                &ctx_with_paths,
            )
        } else {
            build_runtime_system_prompt(
                workspace_path,
                permission_level,
                if is_assistant && execution_mode == "compact" { "task" } else { execution_mode },
                browser_enabled,
                computer_enabled,
                max_sub_agents,
                &active_sub_summary,
                &agent_character,
                is_assistant,
                &assistant_name,
                allow_memory,
                allow_episodic,
                system_prompt,
            )
        };
        if allow_memory {
            match mem_scope {
                ChatMemoryScope::NormalChat => {
                    full_system.push_str("\n\n[Memory Scope]\nThis chat has its own separate memory (`user_profile` and `preference` only). If memory sharing was enabled when created, it started from a snapshot of shared memory. Any `save_memory` or `delete_memory` updates ONLY this chat's memory — only the Main Assistant can modify the global shared memory.");
                }
                ChatMemoryScope::GroupieDefault(_) => {
                    full_system.push_str("\n\n[Memory Scope]\nThis chat has its own separate memory (`user_profile`, `preference`, and `episodic`). It started from a snapshot of shared memory (when enabled) plus this Groupie's initial memory (never the Main Assistant's episodic memory). Any `save_memory` or `delete_memory` updates ONLY this chat's memory — only the Main Assistant can modify the global shared memory.");
                }
                ChatMemoryScope::GroupieIndividual(_) => {
                    full_system.push_str("\n\n[Memory Scope]\nThis chat has its own separate 3-tier memory (`user_profile`, `preference`, `episodic`). It started isolated from global shared memory. Any `save_memory` or `delete_memory` updates ONLY this chat's memory — only the Main Assistant can modify the global shared memory.");
                }
                _ => {}
            }
        }
        if !is_assistant && (!is_org_chat || browser_enabled) && !self.browser.is_agent_control_enabled() {
            full_system.push_str("\n\n[Internal Browser Notice]\nThe user previously took manual control of the browser. They are now sending a new message — you may resume browser tools only if they ask you to.");
            self.browser.set_agent_control(true);
        }
        move_volatile_agents_to_tail(&mut full_system);
        // The Main Assistant only coordinates, so it has no workspace files to follow.
        let mut instructions = if is_assistant {
            ProjectInstructions::default()
        } else {
            let org = is_org_chat.then(|| (self.db.clone(), chat_id.to_string()));
            ProjectInstructions::new(workspace_path, permission_level, org)
        };
        if let Some(block) = instructions.root_block() {
            insert_into_system(&mut full_system, &block);
        }

        // Generate the Turn-1 chat title in a tiny background fast-model call so `full_system`
        // stays identical across turns 1..N (no cache busting) and the main model spends 0 output tokens on titles.
        let bg_title_handle: Option<tokio::task::JoinHandle<Option<String>>> = if needs_title && !trimmed.is_empty() {
            let llm_bg = self.clone();
            let preferred_model = active_model.to_string();
            let snippet: String = trimmed.chars().take(600).collect();
            let tx_title = tx.clone();
            Some(tokio::spawn(async move {
                let title_sys = "Generate a concise 2-5 word title summarizing the user's message. Output ONLY the plain title with no quotes, markdown, or trailing punctuation.";
                let res = llm_bg
                    .call_fast_ephemeral_model(
                        &preferred_model,
                        title_sys,
                        vec![json!({ "role": "user", "content": snippet })],
                        32,
                    )
                    .await;
                let Ok((raw, _)) = res else {
                    return None;
                };
                let first_line = raw.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
                let stripped = first_line
                    .strip_prefix("Title:")
                    .or_else(|| first_line.strip_prefix("title:"))
                    .unwrap_or(first_line)
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .trim_matches('`')
                    .trim_end_matches(['.', '!', '?'])
                    .trim();
                let clean: String = stripped.chars().take(64).collect();
                if clean.is_empty() {
                    None
                } else {
                    let _ = tx_title.send(("title".to_string(), json!({ "title": clean })));
                    Some(clean)
                }
            }))
        } else {
            None
        };

        let start_idx = context_boundary_start(history);
        let effective_history = &history[start_idx..];
        let max_hist_scan = if is_assistant { 2000 } else { 200 };
        let mut msgs: Vec<Value> = Vec::new();
        for h in effective_history.iter().rev().take(max_hist_scan).rev() {
            if h.get("ephemeral").and_then(|v| v.as_bool()) == Some(true) {
                continue;
            }
            let role = h.get("role").and_then(|v| v.as_str()).unwrap_or("user");
            let text = h.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let clean = sanitize_history_text(text);
            if !clean.is_empty() && (role == "user" || role == "assistant" || role == "head-agent") {
                let norm_role = if role == "user" { "user" } else { "assistant" };
                // Stamp only user messages so prior assistant turns don't teach timestamp echoing.
                let stamped = if norm_role == "user" {
                    format_msg_with_time(h, &clean)
                } else {
                    strip_leading_timestamp_prefix(&clean)
                };
                push_merged_msg(&mut msgs, norm_role, &stamped);
            }
        }

        let timed_trimmed = format!("[{}] {trimmed}", now_local_stamp());
        let mut executed_steps: Vec<Value> = Vec::new();
        if is_assistant {
            // Fixed 200k sliding window for Main Assistant — NO compaction.
            // Total budget includes system prompt (with memories + state card), tool schemas, current user message, and framing overhead.
            let tools_chars = openai_tools_spec(false, false, include_sub_agents, true, true, true, false)
                .to_string()
                .len();
            let max_chars = (ASSISTANT_CONTEXT_TOKENS as usize) * 4;
            let overhead = full_system.len() + timed_trimmed.len() + tools_chars + 4_000;
            let history_budget = max_chars.saturating_sub(overhead);
            let mut kept_rev: Vec<Value> = Vec::new();
            let mut used = 0usize;
            for m in msgs.into_iter().rev() {
                let c_len = m.get("content").and_then(|v| v.as_str()).map(|s| s.len()).unwrap_or(0) + 32;
                if used + c_len <= history_budget {
                    used += c_len;
                    kept_rev.push(m);
                } else {
                    break;
                }
            }
            kept_rev.reverse();
            msgs = kept_rev;
        } else {
            // Auto-compact older history when estimated context reaches (compact_size - auto_buffer),
            // or when the chat explicitly runs in Compact mode.
            let compact_buffer = compute_compact_buffer(compact_size_tokens);
            let compact_trigger = compact_size_tokens.saturating_sub(compact_buffer);
            let est_chars: usize = full_system.len()
                + timed_trimmed.len()
                + msgs
                    .iter()
                    .filter_map(|m| m.get("content").and_then(|v| v.as_str()))
                    .map(|s| s.len())
                    .sum::<usize>();
            let est_tokens = (est_chars as u64) / 4;
            let force_compact = execution_mode.eq_ignore_ascii_case("compact") && msgs.len() >= 2;
            let auto_compact = est_tokens > compact_trigger && msgs.len() > 2;
            if force_compact || auto_compact {
                let _ = tx.send((
                    "compact_start".to_string(),
                    json!({ "label": "Compacting context…", "auto": !force_compact }),
                ));
                let keep_tail = if msgs.len() > 4 { 4 } else { 0 };
                let result = self
                    .compact_chat_history(active_model, history, keep_tail)
                    .await;
                match result {
                    Ok(val) if val.get("compacted").and_then(|v| v.as_bool()) == Some(true) => {
                        let before_tokens = val
                            .get("beforeTokens")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0);
                        let after_tokens = val
                            .get("afterTokens")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0);
                        let used_fallback = val
                            .get("usedFallback")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        let insert_idx = val
                            .get("insertIndex")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(history.len() as u64) as usize;
                        if let Some(marker) = val.get("marker").cloned() {
                            let summary_text = marker
                                .get("text")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let recent_tail: Vec<Value> = if keep_tail > 0 && msgs.len() > keep_tail {
                                msgs[msgs.len() - keep_tail..].to_vec()
                            } else {
                                Vec::new()
                            };
                            msgs = vec![json!({
                                "role": "assistant",
                                "content": summary_text
                            })];
                            for r in recent_tail {
                                let role = r.get("role").and_then(|v| v.as_str()).unwrap_or("user");
                                let content = r.get("content").and_then(|v| v.as_str()).unwrap_or("");
                                push_merged_msg(&mut msgs, role, content);
                            }
                            self.set_pending_compaction(chat_id, insert_idx, marker.clone());
                            let detail = if force_compact {
                                format!(
                                    "~{}k → ~{}k tokens{}",
                                    (before_tokens + 500) / 1000,
                                    (after_tokens + 500) / 1000,
                                    if used_fallback { " (offline summary)" } else { "" }
                                )
                            } else {
                                format!(
                                    "~{}k → ~{}k · Threshold {}k / {}k ({}k buffer){}",
                                    (before_tokens + 500) / 1000,
                                    (after_tokens + 500) / 1000,
                                    compact_trigger / 1000,
                                    compact_size_tokens / 1000,
                                    compact_buffer / 1000,
                                    if used_fallback { " · offline summary" } else { "" }
                                )
                            };
                            let _ = tx.send((
                                "compact_done".to_string(),
                                json!({ "marker": marker, "detail": detail }),
                            ));
                            let c_step = json!({
                                "id": format!("step-compact-{}", uuid::Uuid::new_v4().simple()),
                                "kind": "tool",
                                "label": "Compacted earlier context",
                                "detail": detail,
                                "duration": ""
                            });
                            let _ = tx.send(("step".to_string(), c_step.clone()));
                            executed_steps.push(c_step);
                        } else {
                            let _ = tx.send((
                                "compact_error".to_string(),
                                json!({ "reason": "Compact summary was empty.", "isError": true }),
                            ));
                        }
                    }
                    Ok(val) => {
                        let reason = val
                            .get("reason")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Nothing to compact yet.");
                        let _ = tx.send((
                            "compact_error".to_string(),
                            json!({ "reason": reason, "isError": false }),
                        ));
                    }
                    Err(err) => {
                        let _ = tx.send((
                            "compact_error".to_string(),
                            json!({ "reason": format!("Auto-compact failed: {err}"), "isError": true }),
                        ));
                    }
                }
            }
        }

        msgs.push(json!({ "role": "user", "content": timed_trimmed }));

        let attached_images = load_attachment_images(&self.db.artifacts_dir(), attachments);
        if !attached_images.is_empty() && self.model_supports_vision(active_model) == Some(false) {
            return Err(format_vision_not_supported(active_model));
        }

        let mut full_reply = String::new();
        let mut full_thinking = String::new();
        let mut title_filter = TitleStreamFilter::new(false);
        let turn_started = Instant::now();
        let mut first_answer_at: Option<Instant> = None;
        let mut api_think_tokens: Option<u64> = None;
        let mut api_answer_tokens: Option<u64> = None;

        let params = StreamTurnParams {
            chat_id,
            groupie_id,
            reasoning_effort,
            workspace_path,
            permission_level,
            tx: &tx,
            active_model,
            kind,
            endpoint,
            api_key,
            browser_enabled,
            computer_enabled,
            is_assistant,
            voice_call: is_voice_call,
            allow_memory,
            allow_episodic,
            include_sub_agents,
            full_system: &full_system,
            attached_images: &attached_images,
            max_rounds: main_turn_rounds(&ui_settings, is_voice_call),
            instructions: &instructions,
        };
        let mut state = StreamTurnState {
            executed_steps: &mut executed_steps,
            full_reply: &mut full_reply,
            full_thinking: &mut full_thinking,
            title_filter: &mut title_filter,
            first_answer_at: &mut first_answer_at,
            api_think_tokens: &mut api_think_tokens,
            api_answer_tokens: &mut api_answer_tokens,
        };
        let outcome = self
            .stream_with_fallback(&params, msgs, &mut state, || {
                self.db
                    .get_routing()
                    .ok()
                    .and_then(|r| r.get("fallbackModelId").and_then(|v| v.as_str()).map(str::trim).map(ToString::to_string))
                    .filter(|s| !s.is_empty() && s != active_model)
                    .and_then(|id| self.find_provider_for_model(&id).ok().flatten())
            })
            .await;

        if let Some(vis) = title_filter.finish(&mut full_reply) {
            if first_answer_at.is_none() && !full_reply.is_empty() {
                first_answer_at = Some(Instant::now());
            }
            emit_smooth_stream(&tx, "token", &vis).await;
        }
        let (clean_reply, fallback_title) = strip_chat_title_tags(&full_reply);
        full_reply = strip_leading_timestamp_prefix(&clean_reply);
        // A failure after real work keeps that work: it is returned as a reply that
        // ends in the error, so every caller saves it like any other turn.
        let (resolved_model, interrupted) = match outcome {
            Ok(model) => (model, false),
            Err((model, error)) => {
                let note = keep_partial_work(&mut full_reply, &executed_steps, error)?;
                let _ = tx.send(("token".to_string(), json!({ "delta": note })));
                let dismissed = self.dismiss_unanswered_mid_questions(chat_id);
                if !dismissed.is_empty() {
                    let _ = tx.send(("questions_dismissed".to_string(), json!({ "ids": dismissed })));
                }
                (model, true)
            }
        };
        let mut final_title = if let Some(handle) = bg_title_handle {
            tokio::time::timeout(Duration::from_secs(3), handle)
                .await
                .ok()
                .and_then(|r| r.ok())
                .flatten()
        } else {
            None
        };
        if needs_title && final_title.is_none() {
            final_title = title_filter.title.or(fallback_title);
        }
        let total_ms = turn_started.elapsed().as_millis() as u64;
        let thinking_duration_ms = if let Some(ans_t) = first_answer_at {
            ans_t.duration_since(turn_started).as_millis() as u64
        } else if !full_thinking.is_empty() {
            total_ms
        } else {
            0
        };
        let answer_duration_ms = if first_answer_at.is_some() {
            total_ms.saturating_sub(thinking_duration_ms)
        } else {
            0
        };
        let thinking_tokens = api_think_tokens.unwrap_or_else(|| {
            let l = full_thinking.trim().len();
            if l == 0 { 0 } else { ((l + 3) / 4) as u64 }
        });
        let answer_tokens = api_answer_tokens.unwrap_or_else(|| {
            let l = full_reply.trim().len();
            if l == 0 { 0 } else { ((l + 3) / 4) as u64 }
        });
        let metrics = StreamMetrics {
            thinking_duration_ms,
            answer_duration_ms,
            thinking_tokens,
            answer_tokens,
            interrupted,
        };
        crate::desktop_overlay::hide();
        Ok((full_reply, full_thinking, resolved_model, executed_steps, final_title, metrics))
    }

    pub async fn compact_chat_history(
        &self,
        model_id: &str,
        history: &[Value],
        keep_tail_count: usize,
    ) -> Result<Value, String> {
        let start_idx = context_boundary_start(history);
        let mut eligible_indices: Vec<(usize, String, String)> = Vec::new();
        for (offset, h) in history[start_idx..].iter().enumerate() {
            if h.get("ephemeral").and_then(|v| v.as_bool()) == Some(true) {
                continue;
            }
            let kind = h.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            if kind == "context_cleared" {
                continue;
            }
            let role = h.get("role").and_then(|v| v.as_str()).unwrap_or("user");
            if role != "user" && role != "assistant" && role != "head-agent" {
                continue;
            }
            let text = h.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let clean = sanitize_history_text(text);
            if clean.is_empty() {
                continue;
            }
            let norm_role = if role == "user" { "user" } else { "assistant" };
            eligible_indices.push((start_idx + offset, norm_role.to_string(), clean));
        }

        if eligible_indices.len() < 2 {
            return Ok(json!({
                "ok": true,
                "compacted": false,
                "reason": "Need at least 2 messages to compact."
            }));
        }

        let effective_keep = if keep_tail_count > 0 && eligible_indices.len() > keep_tail_count + 1 {
            keep_tail_count
        } else if keep_tail_count > 0 && eligible_indices.len() > 2 {
            2.min(eligible_indices.len() - 1)
        } else {
            0
        };
        let split_pos = eligible_indices.len().saturating_sub(effective_keep);
        if split_pos == 0 {
            return Ok(json!({
                "ok": true,
                "compacted": false,
                "reason": "Not enough earlier messages to compact."
            }));
        }

        let older = &eligible_indices[..split_pos];
        let insert_index = if effective_keep > 0 {
            eligible_indices[split_pos].0
        } else {
            history.len()
        };

        let before_chars: usize = eligible_indices.iter().map(|(_, _, c)| c.len() + 32).sum();
        let before_tokens = (before_chars as u64) / 4;

        let mut older_chunks: Vec<String> = Vec::new();
        let mut total_chars = 0usize;
        for (_, r, c) in older.iter().rev() {
            let clip: String = c.chars().take(2400).collect();
            let chunk = format!("[{r}]: {clip}\n\n");
            if total_chars + chunk.len() > 64_000 && !older_chunks.is_empty() {
                break;
            }
            total_chars += chunk.len();
            older_chunks.push(chunk);
        }
        older_chunks.reverse();
        let transcript = older_chunks.join("");

        let summary_prompt = "Compact the earlier conversation into a structured checkpoint (under 600 words) preserving exact paths, IDs, and results:\n- Goal & Constraints (requirements, guardrails, key decisions)\n- Completed (verified work, modified paths, test/build results)\n- Remaining Checklist (ordered open steps and next action)\n- Active State (key facts, IDs, open blockers)";
        let fallback_summary = || {
            older
                .iter()
                .rev()
                .take(8)
                .rev()
                .map(|(_, r, c)| {
                    let clip: String = c.chars().take(240).collect();
                    format!("- **{r}:** {clip}")
                })
                .collect::<Vec<_>>()
                .join("\n")
        };

        let (summary_body, used_fallback) = if model_id.trim().is_empty() {
            (fallback_summary(), true)
        } else {
            match self
                .call_exact_model(
                    model_id,
                    summary_prompt,
                    vec![json!({ "role": "user", "content": transcript })],
                    1024,
                )
                .await
            {
                Ok((s, _)) if !s.trim().is_empty() => (s.trim().to_string(), false),
                _ => (fallback_summary(), true),
            }
        };

        let marker_text = format!("[Compacted earlier conversation summary]\n{summary_body}");
        let tail_chars: usize = eligible_indices[split_pos..]
            .iter()
            .map(|(_, _, c)| c.len() + 32)
            .sum();
        let after_tokens = ((marker_text.len() + 32 + tail_chars) as u64) / 4;

        let marker = json!({
            "id": format!("msg-cmp-{}", uuid::Uuid::new_v4().simple()),
            "role": "assistant",
            "kind": "context_compacted",
            "author": "Zeto",
            "timestamp": now_time_label(),
            "sentAt": now_local_stamp(),
            "text": marker_text,
            "compactStats": {
                "beforeTokens": before_tokens,
                "afterTokens": after_tokens,
                "compactedCount": older.len(),
                "usedFallback": used_fallback,
            }
        });

        Ok(json!({
            "ok": true,
            "compacted": true,
            "insertIndex": insert_index,
            "marker": marker,
            "beforeTokens": before_tokens,
            "afterTokens": after_tokens,
            "compactedCount": older.len(),
            "usedFallback": used_fallback,
        }))
    }
}

pub fn context_boundary_start(history: &[Value]) -> usize {
    for (idx, h) in history.iter().enumerate().rev() {
        match h.get("kind").and_then(|v| v.as_str()) {
            Some("context_cleared") => return idx + 1,
            Some("context_compacted") => return idx,
            _ => {}
        }
    }
    0
}

#[cfg(test)]
mod compact_tests {
    use super::context_boundary_start;
    use serde_json::json;

    #[test]
    fn context_boundary_respects_clear_and_compact() {
        let msgs = vec![
            json!({ "role": "user", "text": "old 1" }),
            json!({ "role": "assistant", "kind": "context_cleared", "text": "" }),
            json!({ "role": "user", "text": "mid 1" }),
            json!({ "role": "assistant", "kind": "context_compacted", "text": "[Compacted earlier conversation summary]\n- mid" }),
            json!({ "role": "user", "text": "recent" }),
        ];
        assert_eq!(context_boundary_start(&msgs), 3);

        let cleared_last = vec![
            json!({ "role": "assistant", "kind": "context_compacted", "text": "sum" }),
            json!({ "role": "assistant", "kind": "context_cleared", "text": "" }),
            json!({ "role": "user", "text": "fresh" }),
        ];
        assert_eq!(context_boundary_start(&cleared_last), 2);
        assert_eq!(context_boundary_start(&[json!({ "role": "user", "text": "a" })]), 0);
    }
}
