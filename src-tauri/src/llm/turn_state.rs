use super::*;

impl LlmService {
    pub fn list_background_runs(&self) -> Vec<Value> {
        let map = self.background_runs.lock().unwrap_or_else(|e| e.into_inner());
        let mut out: Vec<Value> = map.values().map(BackgroundRun::to_json).collect();
        out.sort_by(|a, b| {
            let sa = a.get("status").and_then(|v| v.as_str()) == Some("running");
            let sb = b.get("status").and_then(|v| v.as_str()) == Some("running");
            sb.cmp(&sa)
        });
        out
    }

    pub fn stop_background_run_by_id(&self, run_id: &str) -> Option<Value> {
        let (pid, handle, snap) = {
            let mut map = self.background_runs.lock().unwrap_or_else(|e| e.into_inner());
            let run = map.get_mut(run_id)?;
            if run.status != "running" {
                return Some(run.to_json());
            }
            run.status = "stopped".to_string();
            run.finished_at = Some(now_time_label());
            run.wake_on_complete = false;
            (run.pid.take(), run.abort_handle.take(), run.to_json())
        };
        if let Some(p) = pid {
            powershell::kill_process_tree(p);
        }
        if let Some(h) = handle {
            h.abort();
        }
        let _ = self.events_tx.send(json!({
            "type": "background_run_updated",
            "run": snap,
            "runs": self.list_background_runs()
        }));
        Some(snap)
    }

    pub fn list_pending_wakes(&self) -> Vec<Value> {
        self.pending_wakes.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn ack_pending_wake(&self, wake_id: &str) {
        let mut list = self.pending_wakes.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|w| w.get("id").and_then(|v| v.as_str()) != Some(wake_id));
    }

    pub fn clear_pending_wakes_for_chat(&self, chat_id: &str) {
        let mut list = self.pending_wakes.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|w| w.get("chatId").and_then(|v| v.as_str()) != Some(chat_id));
    }

    pub fn stop_assistant_sub_agent(&self, agent_id: &str) -> bool {
        let target = agent_id.trim();
        if target.is_empty() {
            return false;
        }
        let now_lbl = now_time_label();
        let mut stopped_any = false;
        let mut chat_ids_to_idle: Vec<String> = Vec::new();
        let notify_opt = {
            let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut("head-assistant") {
                for sa in &mut st.sub_agents {
                    if sa.id.eq_ignore_ascii_case(target) && sa.status != "stopped" {
                        if let Some(h) = st.sub_agent_handles.remove(&sa.id) {
                            h.abort();
                        }
                        if let Some(h) = self
                            .detached_sub_agents
                            .lock()
                            .unwrap()
                            .remove(&detached_sub_agent_key("head-assistant", &sa.id))
                        {
                            h.abort();
                        }
                        sa.status = "stopped".to_string();
                        if sa.finished_at.is_none() {
                            sa.finished_at = Some(now_lbl.clone());
                        }
                        if let Some(ref cid) = sa.chat_id {
                            chat_ids_to_idle.push(cid.clone());
                        }
                        let _ = self.events_tx.send(json!({
                            "type": "sub_agent_updated",
                            "chatId": "head-assistant",
                            "subAgent": sa.to_json()
                        }));
                        stopped_any = true;
                    }
                }
                Some(st.sub_agent_notify.clone())
            } else {
                None
            }
        };
        if let Some(n) = notify_opt {
            n.notify_waiters();
        }
        if let Some(h) = self
            .detached_sub_agents
            .lock()
            .unwrap()
            .remove(&detached_sub_agent_key("head-assistant", target))
        {
            h.abort();
            stopped_any = true;
        }
        if let Some(snap) = self.update_sub_agent_in_db("head-assistant", target, |slot| {
            if let Some(obj) = slot.as_object_mut() {
                obj.insert("status".into(), json!("stopped"));
                if obj.get("finishedAt").map(|v| v.is_null()).unwrap_or(true) {
                    obj.insert("finishedAt".into(), json!(now_lbl));
                }
                if let Some(cid) = obj.get("chatId").and_then(|v| v.as_str()) {
                    if !cid.is_empty() {
                        chat_ids_to_idle.push(cid.to_string());
                    }
                }
            }
        }) {
            let _ = self.events_tx.send(json!({
                "type": "sub_agent_updated",
                "chatId": "head-assistant",
                "subAgent": snap
            }));
            stopped_any = true;
        }
        if !chat_ids_to_idle.is_empty() {
            for cid in &chat_ids_to_idle {
                if let Ok(Some(mut c)) = self.db.get_chat(cid) {
                    if let Some(cm) = c.as_object_mut() {
                        cm.insert("status".into(), json!("idle"));
                    }
                    let _ = self.db.upsert_chat(&c);
                }
            }
            self.broadcast_chats_updated();
        }
        stopped_any
    }

    pub(super) fn emit_silent_wake(&self, wake_id: &str, name: &str, chat_id: &str, message: &str) {
        let wake = json!({
            "id": wake_id,
            "name": name,
            "message": message,
            "chatId": chat_id,
            "firedAt": crate::db::now_iso()
        });
        {
            let mut list = self.pending_wakes.lock().unwrap_or_else(|e| e.into_inner());
            if !list.iter().any(|w| w.get("id").and_then(|v| v.as_str()) == Some(wake_id)) {
                list.push(wake.clone());
                if list.len() > 32 {
                    let drop_n = list.len() - 32;
                    list.drain(..drop_n);
                }
            }
        }
        let _ = self.events_tx.send(json!({
            "type": "schedule_wake",
            "wake": wake,
            "chatId": chat_id
        }));
    }

    pub(super) fn update_sub_agent_in_db<F: FnOnce(&mut Value)>(&self, chat_id: &str, agent_id: &str, mutate: F) -> Option<Value> {
        let is_asst = chat_id == "head-assistant";
        let mut thread = if is_asst {
            self.db.get_assistant().ok()?
        } else {
            self.db.get_chat(chat_id).ok().flatten()?
        };
        let mut msgs = thread.get("messages").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let mut updated_snap: Option<Value> = None;
        'outer: for m in msgs.iter_mut().rev() {
            if let Some(arr) = m.get_mut("subAgents").and_then(|v| v.as_array_mut()) {
                for slot in arr.iter_mut() {
                    if slot
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(|s| s.eq_ignore_ascii_case(agent_id))
                        .unwrap_or(false)
                    {
                        if slot.get("status").and_then(|v| v.as_str()) == Some("stopped") {
                            return None;
                        }
                        mutate(slot);
                        updated_snap = Some(slot.clone());
                        break 'outer;
                    }
                }
            }
        }
        if let Some(snap) = updated_snap {
            if let Some(obj) = thread.as_object_mut() {
                obj.insert("messages".into(), json!(msgs));
            }
            if is_asst {
                let _ = self.db.save_assistant(&thread);
            } else {
                let _ = self.db.upsert_chat(&thread);
            }
            Some(snap)
        } else {
            None
        }
    }

    pub(super) fn is_agent_chat_id(&self, chat_id: &str) -> bool {
        if chat_id.starts_with("agent-") {
            return true;
        }
        self.db
            .get_chat(chat_id)
            .ok()
            .flatten()
            .and_then(|c| c.get("isAgentChat").and_then(|v| v.as_bool()))
            .unwrap_or(false)
    }

    pub(super) fn live_chat_ids_if_assistant(&self, chat_id: &str) -> Option<HashSet<String>> {
        if chat_id != "head-assistant" {
            return None;
        }
        let chats = self.db.list_chats().ok()?;
        Some(
            chats
                .into_iter()
                .filter_map(|c| c.get("id").and_then(|v| v.as_str()).map(ToString::to_string))
                .collect(),
        )
    }

    pub(super) fn count_active_sub_agents_with(
        sub_agents: &[SubAgentRecord],
        live_chat_ids: Option<&HashSet<String>>,
    ) -> usize {
        sub_agents
            .iter()
            .filter(|s| {
                if s.status == "stopped" {
                    return false;
                }
                if let (Some(live), Some(ref cid)) = (live_chat_ids, &s.chat_id) {
                    return live.contains(cid);
                }
                true
            })
            .count()
    }

    pub(super) fn broadcast_chats_updated(&self) {
        if let Ok(chats) = self.db.list_chats() {
            let _ = self.events_tx.send(json!({
                "type": "chats_updated",
                "chats": chats
            }));
        }
    }

    pub(super) fn ensure_chat_memory_initialized_for_tool(&self, chat_id: &str) -> Vec<Value> {
        let Some(chat) = self.db.get_chat(chat_id).ok().flatten() else {
            return Vec::new();
        };
        let ms = chat.get("memorySharing").and_then(|v| v.as_object());
        let gid = chat
            .get("groupieId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let allow_p = ms.and_then(|o| o.get("profile").and_then(|v| v.as_bool())).unwrap_or(true);
        let allow_pr = ms.and_then(|o| o.get("preference").and_then(|v| v.as_bool())).unwrap_or(true);
        let allow_ep = gid.is_some()
            && ms.and_then(|o| o.get("episodic").and_then(|v| v.as_bool())).unwrap_or(true);
        self.db
            .ensure_chat_memory_snapshot(chat_id, allow_p, allow_pr, gid.as_deref(), allow_ep)
            .unwrap_or_default()
    }

    pub(super) fn resolve_chat_memory_scope(&self, chat_id: &str) -> ChatMemoryScope {
        if chat_id == "head-assistant" {
            return ChatMemoryScope::Assistant;
        }
        if self.is_agent_chat_id(chat_id) {
            return ChatMemoryScope::Blocked;
        }
        let gid = self
            .db
            .get_chat(chat_id)
            .ok()
            .flatten()
            .and_then(|c| {
                c.get("groupieId")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string)
            })
            .filter(|s| !s.is_empty());
        if let Some(groupie_id) = gid {
            let is_individual = self
                .db
                .get_groupie(&groupie_id)
                .ok()
                .flatten()
                .and_then(|g| {
                    g.get("memoryType")
                        .and_then(|v| v.as_str())
                        .map(|s| s == "individual")
                })
                .unwrap_or(false);
            if is_individual {
                ChatMemoryScope::GroupieIndividual(groupie_id)
            } else {
                ChatMemoryScope::GroupieDefault(groupie_id)
            }
        } else {
            ChatMemoryScope::NormalChat
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn sync_agent_chat_in_db(
        &self,
        agent_chat_id: &str,
        chat_status: &str,
        author: &str,
        model_id: &str,
        steps: &[Value],
        text: &str,
        error: Option<&str>,
        duration_ms: Option<u64>,
    ) {
        let Ok(Some(mut chat)) = self.db.get_chat(agent_chat_id) else {
            return;
        };
        let mut msgs = chat
            .get("messages")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let init_id = format!("msg-a-init-{agent_chat_id}");
        let mut ai_msg = json!({
            "id": init_id,
            "role": "assistant",
            "author": author,
            "modelId": model_id,
            "text": text,
            "steps": steps,
            "timestamp": now_time_label(),
            "sentAt": now_local_stamp()
        });
        if let Some(err) = error {
            ai_msg.as_object_mut().unwrap().insert("error".into(), json!(err));
        }
        if let Some(ms) = duration_ms {
            ai_msg
                .as_object_mut()
                .unwrap()
                .insert("answerDurationMs".into(), json!(ms));
        }
        if let Some(pos) = msgs
            .iter()
            .position(|m| m.get("id").and_then(|v| v.as_str()) == Some(init_id.as_str()))
        {
            msgs[pos] = ai_msg;
        } else {
            msgs.push(ai_msg);
        }
        if let Some(cm) = chat.as_object_mut() {
            cm.insert("messages".into(), json!(msgs));
            cm.insert("status".into(), json!(chat_status));
            cm.insert("updatedAgo".into(), json!("now"));
            cm.insert(
                "lastUsedAt".into(),
                json!(format!("{} · {}", now_date_label(), now_time_label())),
            );
        }
        let _ = self.db.upsert_chat(&chat);
        self.broadcast_chats_updated();
    }

    pub fn on_agent_chat_deleted(&self, agent_chat_id: &str) {
        let now_lbl = now_time_label();
        let notify_opt = {
            let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut("head-assistant") {
                for sa in &mut st.sub_agents {
                    if sa.chat_id.as_deref() == Some(agent_chat_id) {
                        if let Some(h) = st.sub_agent_handles.remove(&sa.id) {
                            h.abort();
                        }
                        if let Some(h) = self
                            .detached_sub_agents
                            .lock()
                            .unwrap()
                            .remove(&detached_sub_agent_key("head-assistant", &sa.id))
                        {
                            h.abort();
                        }
                        sa.status = "stopped".to_string();
                        sa.chat_id = None;
                        if sa.finished_at.is_none() {
                            sa.finished_at = Some(now_lbl.clone());
                        }
                        let _ = self.events_tx.send(json!({
                            "type": "sub_agent_updated",
                            "chatId": "head-assistant",
                            "subAgent": sa.to_json()
                        }));
                    }
                }
                Some(st.sub_agent_notify.clone())
            } else {
                None
            }
        };
        if let Some(n) = notify_opt {
            n.notify_waiters();
        }
        if let Ok(mut asst) = self.db.get_assistant() {
            let mut changed = false;
            let mut msgs = asst
                .get("messages")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            for m in &mut msgs {
                if let Some(arr) = m.get_mut("subAgents").and_then(|v| v.as_array_mut()) {
                    for slot in arr.iter_mut() {
                        if slot.get("chatId").and_then(|v| v.as_str()) == Some(agent_chat_id) {
                            if let Some(aid) = slot.get("id").and_then(|v| v.as_str()).map(ToString::to_string) {
                                if let Some(h) = self
                                    .detached_sub_agents
                                    .lock()
                                    .unwrap()
                                    .remove(&detached_sub_agent_key("head-assistant", &aid))
                                {
                                    h.abort();
                                }
                            }
                            if let Some(obj) = slot.as_object_mut() {
                                obj.insert("status".into(), json!("stopped"));
                                obj.insert("chatId".into(), Value::Null);
                                if obj.get("finishedAt").map(|v| v.is_null()).unwrap_or(true) {
                                    obj.insert("finishedAt".into(), json!(now_lbl));
                                }
                            }
                            changed = true;
                        }
                    }
                }
            }
            if changed {
                if let Some(obj) = asst.as_object_mut() {
                    obj.insert("messages".into(), json!(msgs));
                }
                let _ = self.db.save_assistant(&asst);
            }
        }
    }

    pub fn begin_active_turn_with_config(
        &self,
        chat_id: &str,
        user_prompt: &str,
        max_sub_agents: usize,
        compact_size_tokens: u64,
        agent_character: &str,
        mut prior_sub_agents: Vec<SubAgentRecord>,
    ) {
        {
            let detached = self.detached_sub_agents.lock().unwrap_or_else(|e| e.into_inner());
            for sa in &mut prior_sub_agents {
                if sa.status == "running"
                    && !detached.contains_key(&detached_sub_agent_key(chat_id, &sa.id))
                {
                    sa.status = "done".to_string();
                }
            }
        }
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        let is_assistant = chat_id == "head-assistant";
        let is_agent_chat = chat_id.starts_with("agent-");
        let clamped_max = if is_agent_chat {
            0
        } else if is_assistant {
            usize::MAX
        } else {
            max_sub_agents.min(12)
        };
        let clamped_compact = if is_assistant {
            ASSISTANT_CONTEXT_TOKENS
        } else if compact_size_tokens == 0 {
            450_000
        } else {
            compact_size_tokens.clamp(16_000, 2_000_000)
        };
        let char_norm = if agent_character.trim().is_empty() {
            "balanced".to_string()
        } else {
            agent_character.trim().to_lowercase()
        };
        map.insert(
            chat_id.to_string(),
            ActiveTurnState {
                user_prompt: user_prompt.chars().take(1200).collect(),
                max_sub_agents: clamped_max,
                compact_size_tokens: clamped_compact,
                agent_character: char_norm,
                listed_models: false,
                recent_steps: Vec::new(),
                partial_reply_tail: String::new(),
                btw_entries: Vec::new(),
                user_questions: Vec::new(),
                pending_approvals: Vec::new(),
                queued_question_replies: Vec::new(),
                queued_btw: Vec::new(),
                active_question_summary: None,
                sub_agents: prior_sub_agents,
                sub_agent_handles: HashMap::new(),
                queued_agent_updates: Vec::new(),
                sub_agent_notify: Arc::new(tokio::sync::Notify::new()),
                pending_compaction: None,
            },
        );
    }

    pub fn set_pending_compaction(&self, chat_id: &str, insert_index: usize, marker: Value) {
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(st) = map.get_mut(chat_id) {
            st.pending_compaction = Some((insert_index, marker));
        }
    }

    pub fn take_pending_compaction(&self, chat_id: &str) -> Option<(usize, Value)> {
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        map.get_mut(chat_id).and_then(|st| st.pending_compaction.take())
    }

    pub fn has_pending_final_question(&self, chat_id: &str) -> bool {
        let map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        map.get(chat_id)
            .map(|st| {
                st.user_questions.iter().any(|q| {
                    q.get("kind").and_then(|v| v.as_str()) == Some("final")
                        && q.get("status").and_then(|v| v.as_str()) == Some("pending")
                })
            })
            .unwrap_or(false)
    }

    /// Records the user's answer to a model-asked `ask_user` prompt.
    /// If the chat currently has an active turn running and contains `question_id`, queues the
    /// formatted Q&A block to be injected on top of the next tool response without stopping the
    /// agent, returning `Some(formatted_block)`. Otherwise runs `on_idle()` atomically while
    /// holding the turn map lock so it cannot race with `finish_active_turn_with`.
    pub fn submit_question_answer_or_else<R, F: FnOnce() -> R>(
        &self,
        chat_id: &str,
        question_id: &str,
        status: &str,
        answers: &Value,
        on_idle: F,
    ) -> Result<(String, String), R> {
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(st) = map.get_mut(chat_id) {
            if let Some(prompt_ref) = st
                .user_questions
                .iter_mut()
                .find(|p| p.get("id").and_then(|v| v.as_str()) == Some(question_id))
            {
                let kind = prompt_ref
                    .get("kind")
                    .and_then(|v| v.as_str())
                    .unwrap_or("final")
                    .to_string();
                let formatted_block = format_user_question_reply(prompt_ref, status, answers);
                let summary = summarize_user_answers(answers);
                if let Some(m) = prompt_ref.as_object_mut() {
                    m.insert("ephemeral".into(), json!(true));
                    m.insert("status".into(), json!(status));
                    m.insert("answers".into(), answers.clone());
                    m.insert("answeredAt".into(), json!(now_time_label()));
                    m.insert("deliveredToActive".into(), json!(true));
                }
                st.queued_question_replies.push(QueuedQuestionReply {
                    question_id: question_id.to_string(),
                    status: status.to_string(),
                    answers: answers.clone(),
                    formatted_block: formatted_block.clone(),
                    summary,
                });
                let remaining: Vec<String> = st
                    .user_questions
                    .iter()
                    .filter(|p| p.get("status").and_then(|v| v.as_str()) == Some("pending"))
                    .map(summarize_question_prompt)
                    .filter(|s| !s.is_empty())
                    .collect();
                st.active_question_summary = if remaining.is_empty() {
                    None
                } else {
                    Some(remaining.join("\n"))
                };
                return Ok((formatted_block, kind));
            }
        }
        Err(on_idle())
    }

    pub fn attach_question_ephemeral_reply_or_else<F: FnOnce()>(
        &self,
        chat_id: &str,
        question_id: &str,
        reply: &str,
        model_id: &str,
        on_idle: F,
    ) -> bool {
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(st) = map.get_mut(chat_id) {
            if let Some(prompt_ref) = st
                .user_questions
                .iter_mut()
                .find(|p| p.get("id").and_then(|v| v.as_str()) == Some(question_id))
            {
                if let Some(m) = prompt_ref.as_object_mut() {
                    m.insert("ephemeral".into(), json!(true));
                    m.insert("ephemeralReply".into(), json!(reply));
                    m.insert("ephemeralModelId".into(), json!(model_id));
                }
                return true;
            }
        }
        on_idle();
        false
    }

    pub(super) fn take_queued_question_replies(&self, chat_id: &str) -> Vec<QueuedQuestionReply> {
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        map.get_mut(chat_id)
            .map(|st| std::mem::take(&mut st.queued_question_replies))
            .unwrap_or_default()
    }

    pub fn record_active_step(&self, chat_id: &str, step_json: &Value) {
        let label = step_json
            .get("label")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let detail = step_json
            .get("detail")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if label.is_empty() && detail.is_empty() {
            return;
        }
        let summary = if detail.is_empty() {
            label.to_string()
        } else {
            let short_detail: String = detail.chars().take(160).collect();
            format!("{label} ({short_detail})")
        };
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(st) = map.get_mut(chat_id) {
            st.recent_steps.push(summary);
            if st.recent_steps.len() > 14 {
                let drop_n = st.recent_steps.len() - 14;
                st.recent_steps.drain(..drop_n);
            }
        }
    }

    pub fn update_active_reply_tail(&self, chat_id: &str, delta: &str) {
        if delta.is_empty() {
            return;
        }
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(st) = map.get_mut(chat_id) {
            st.partial_reply_tail.push_str(delta);
            if st.partial_reply_tail.len() > 2400 {
                let mut start = st.partial_reply_tail.len() - 1600;
                while !st.partial_reply_tail.is_char_boundary(start) {
                    start += 1;
                }
                st.partial_reply_tail.drain(..start);
            }
        }
    }

    pub(super) fn dismiss_unanswered_mid_questions(&self, chat_id: &str) -> Vec<String> {
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        let Some(st) = map.get_mut(chat_id) else {
            return Vec::new();
        };
        let mut removed = Vec::new();
        st.user_questions.retain(|p| {
            let is_mid = p.get("kind").and_then(|v| v.as_str()) == Some("mid");
            let is_pending = p.get("status").and_then(|v| v.as_str()) == Some("pending");
            if is_mid && is_pending {
                if let Some(id) = p.get("id").and_then(|v| v.as_str()) {
                    removed.push(id.to_string());
                }
                false
            } else {
                true
            }
        });
        if !removed.is_empty() {
            let remaining: Vec<String> = st
                .user_questions
                .iter()
                .filter(|p| p.get("status").and_then(|v| v.as_str()) == Some("pending"))
                .map(summarize_question_prompt)
                .filter(|s| !s.is_empty())
                .collect();
            st.active_question_summary = if remaining.is_empty() {
                None
            } else {
                Some(remaining.join("\n"))
            };
        }
        removed
    }

    pub fn finish_active_turn_with<R, F: FnOnce(Vec<Value>, Vec<Value>, Vec<Value>, Vec<Value>) -> R>(
        &self,
        chat_id: &str,
        f: F,
    ) -> R {
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        let (btw_entries, mut user_questions, sub_agents, pending_approvals) = map
            .remove(chat_id)
            .map(|st| {
                let mut detached = self.detached_sub_agents.lock().unwrap_or_else(|e| e.into_inner());
                for (aid, h) in st.sub_agent_handles {
                    let keep_detached = st
                        .sub_agents
                        .iter()
                        .find(|s| s.id == aid)
                        .map(|s| s.background && s.status == "running")
                        .unwrap_or(false);
                    if keep_detached {
                        detached.insert(detached_sub_agent_key(chat_id, &aid), h);
                    } else {
                        h.abort();
                    }
                }
                drop(detached);
                st.sub_agent_notify.notify_waiters();
                let sas: Vec<Value> = st.sub_agents.iter().map(SubAgentRecord::to_json).collect();
                (st.btw_entries, st.user_questions, sas, st.pending_approvals)
            })
            .unwrap_or_default();
        // Drop any unanswered `mid` questions once the turn completes
        user_questions.retain(|p| {
            !(p.get("kind").and_then(|v| v.as_str()) == Some("mid")
                && p.get("status").and_then(|v| v.as_str()) == Some("pending"))
        });
        f(btw_entries, user_questions, sub_agents, pending_approvals)
    }

    pub fn record_btw_or_else<F: FnOnce(&Value)>(&self, chat_id: &str, entry: Value, on_idle: F) -> bool {
        let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(st) = map.get_mut(chat_id) {
            st.btw_entries.push(entry);
            true
        } else {
            on_idle(&entry);
            false
        }
    }

    pub fn list_active_work_snapshot(&self) -> Vec<Value> {
        let map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
        map.iter()
            .map(|(cid, st)| {
                let cur_step = st.recent_steps.last().cloned().unwrap_or_default();
                let sas: Vec<Value> = st.sub_agents.iter().map(SubAgentRecord::to_json).collect();
                json!({
                    "chatId": cid,
                    "userPrompt": st.user_prompt,
                    "currentStep": cur_step,
                    "subAgents": sas,
                })
            })
            .collect()
    }
}
