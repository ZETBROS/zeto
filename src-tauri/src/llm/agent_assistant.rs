use super::*;

impl LlmService {
    /// Spawns a Main Assistant dedicated agent ONLY after explicit user approval.
    /// Calls `before_spawn(&sub_agent_snapshot)` before launching the background task so the
    /// caller can persist the approval status and sub-agent record atomically with no race.
    pub fn prepare_and_spawn_assistant_agent<F: FnOnce(&Value) -> Result<(), String>>(
        &self,
        req: &Value,
        approval_id: Option<&str>,
        before_spawn: F,
    ) -> Result<Value, String> {
        let name = req.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let role = req.get("role").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let purpose = req
            .get("purpose")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let requested_emoji = req
            .get("emoji")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let model_id = req.get("modelId").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let normalized_effort = req
            .get("reasoningEffort")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let requested_perm_raw = req
            .get("permissionLevel")
            .and_then(|v| v.as_str())
            .unwrap_or("sandbox")
            .trim();
        let question = req.get("question").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let allow_tools = req.get("allowTools").and_then(|v| v.as_bool()).unwrap_or(true);
        let assigned_skills: Vec<String> = req
            .get("assignedSkills")
            .or_else(|| req.get("skills"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|i| i.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let assigned_mcp_servers: Vec<String> = req
            .get("assignedMcpServers")
            .or_else(|| req.get("mcpServers"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|i| i.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let default_ws = crate::db::default_home_dir();
        let ws_raw = req.get("workspacePath").and_then(|v| v.as_str()).unwrap_or("").trim();
        let ws_str = if ws_raw.is_empty() { default_ws.as_str() } else { ws_raw };
        let active_chat_model = req
            .get("activeChatModel")
            .and_then(|v| v.as_str())
            .unwrap_or(&model_id)
            .trim()
            .to_string();

        if name.is_empty() {
            return Err("Missing agent name.".to_string());
        }
        if question.is_empty() {
            return Err("Missing initial agent task.".to_string());
        }

        let asst = self.db.get_assistant().unwrap_or_else(|_| json!({}));
        let asst_perm_raw = asst
            .get("permissionLevel")
            .and_then(|v| v.as_str())
            .unwrap_or("full");
        let parent_perm = crate::permissions::PermissionLevel::parse(asst_perm_raw);
        let requested_perm = crate::permissions::PermissionLevel::parse(requested_perm_raw);
        if permission_rank(requested_perm) > permission_rank(parent_perm) {
            return Err(format!(
                "Agent permission '{}' exceeds assistant ceiling '{}'.",
                requested_perm.as_str(),
                parent_perm.as_str()
            ));
        }
        let sub_perm_str = requested_perm.as_str().to_string();

        let providers = self.db.list_providers(true)?;
        let picked = find_exact_provider_model(&providers, &model_id)
            .or(self.find_provider_for_model(&model_id)?);
        let Some((prov, resolved_model)) = picked else {
            return Err(format!(
                "Model '{model_id}' is no longer available in your configured providers."
            ));
        };

        let mut existing_ids: Vec<String> = {
            let map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            map.get("head-assistant")
                .map(|st| st.sub_agents.iter().map(|s| s.id.clone()).collect())
                .unwrap_or_default()
        };
        if let Ok(all_chats) = self.db.list_chats() {
            for c in all_chats {
                if let Some(aid) = c.get("agentId").and_then(|v| v.as_str()) {
                    if !aid.is_empty() && !existing_ids.iter().any(|x| x.eq_ignore_ascii_case(aid)) {
                        existing_ids.push(aid.to_string());
                    }
                }
            }
        }
        let agent_id = generate_sub_agent_id(&name, &role, &existing_ids);
        let display_name = if role.trim().is_empty()
            && name.eq_ignore_ascii_case(agent_id.split(" - ").nth(1).unwrap_or(""))
        {
            agent_id.clone()
        } else {
            name.clone()
        };
        let sub_browser_enabled = self
            .db
            .get_ui_settings()
            .ok()
            .and_then(|s| s.get("browserSkillEnabled").and_then(|v| v.as_bool()))
            .unwrap_or(true);
        let mut system_prompt = build_sub_agent_system_prompt(
            &display_name,
            &agent_id,
            &role,
            Some(ws_str),
            &sub_perm_str,
            allow_tools,
            "- `main` — Main Assistant",
            true,
            sub_browser_enabled,
        );
        if !purpose.is_empty() {
            system_prompt.push_str(&format!("\nDedicated Purpose: {purpose}"));
        }
        if !assigned_skills.is_empty() {
            system_prompt.push_str(&format!(
                "\nAssigned Custom Skills (call `use_skill` when needed): {}",
                assigned_skills.join(", ")
            ));
        }
        if !assigned_mcp_servers.is_empty() {
            system_prompt.push_str(&format!(
                "\nAssigned MCP Servers (call `call_mcp_tool` when needed): {}",
                assigned_mcp_servers.join(", ")
            ));
        }

        let used_emojis = self.collect_used_agent_emojis("head-assistant", approval_id);
        let chosen_emoji = pick_unique_agent_emoji(&requested_emoji, &name, &role, &purpose, &used_emojis);

        let now_lbl = now_time_label();
        let now_stamp = now_local_stamp();
        let acid = format!("agent-{}", &uuid::Uuid::new_v4().simple().to_string()[..16]);
        let asst_name = asst
            .get("name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Zeto")
            .to_string();
        let ws_name = std::path::Path::new(ws_str)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Workspace")
            .to_string();
        let mut role_sys = if role.trim().is_empty() {
            format!("You are {display_name} ({agent_id}), a dedicated agent created by {asst_name}.")
        } else {
            format!(
                "You are {display_name} ({agent_id}), a dedicated agent created by {asst_name}. Role: {}.",
                role.trim()
            )
        };
        if !purpose.is_empty() {
            role_sys.push_str(&format!(" Purpose: {purpose}."));
        }

        let rec = SubAgentRecord {
            id: agent_id.clone(),
            name: display_name.clone(),
            emoji: chosen_emoji.clone(),
            model_id: resolved_model.clone(),
            reasoning_effort: normalized_effort.clone(),
            permission_level: sub_perm_str.clone(),
            status: "running".to_string(),
            system_prompt: system_prompt.clone(),
            question: question.clone(),
            reply: String::new(),
            error: None,
            steps: Vec::new(),
            messages: vec![
                json!({
                    "id": format!("sam-{}", uuid::Uuid::new_v4().simple()),
                    "role": "system",
                    "author": "System Prompt",
                    "text": system_prompt,
                    "timestamp": now_lbl,
                    "sentAt": now_stamp
                }),
                json!({
                    "id": format!("sam-{}", uuid::Uuid::new_v4().simple()),
                    "role": "main",
                    "author": asst_name,
                    "text": question,
                    "timestamp": now_lbl,
                    "sentAt": now_stamp
                }),
            ],
            started_at: now_lbl.clone(),
            finished_at: None,
            duration_ms: None,
            background: true,
            chat_id: Some(acid.clone()),
            compact_summary: None,
            assigned_skills: assigned_skills.clone(),
            assigned_mcp_servers: assigned_mcp_servers.clone(),
        };
        let snap = rec.to_json();
        before_spawn(&snap)?;

        let new_chat = json!({
            "id": acid,
            "title": display_name,
            "groupieId": Value::Null,
            "workspaceName": ws_name,
            "workspacePath": ws_str,
            "updatedAgo": "now",
            "executionEnv": "local",
            "gitBranch": "main",
            "permissionLevel": sub_perm_str,
            "modelId": resolved_model,
            "reasoningEffort": if normalized_effort.is_empty() { Value::Null } else { json!(normalized_effort) },
            "mode": "task",
            "maxSubAgents": 0,
            "compactSizeTokens": 450_000,
            "agentCharacter": "balanced",
            "systemPrompt": role_sys,
            "memorySharing": { "profile": false, "preference": false, "episodic": false },
            "isAgentChat": true,
            "agentId": agent_id,
            "agentName": display_name,
            "agentRole": role,
            "agentEmoji": chosen_emoji,
            "agentPurpose": purpose,
            "managedByAssistant": true,
            "assignedSkills": assigned_skills,
            "assignedMcpServers": assigned_mcp_servers,
            "status": "running",
            "archived": false,
            "messages": [{
                "id": format!("msg-u-{}", uuid::Uuid::new_v4().simple()),
                "role": "user",
                "author": asst_name,
                "text": question,
                "timestamp": now_lbl,
                "sentAt": now_stamp
            }]
        });
        let _ = self.db.upsert_chat(&new_chat);
        self.broadcast_chats_updated();

        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel::<(String, Value)>();
        let was_active = {
            let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut("head-assistant") {
                st.sub_agents.push(rec);
                true
            } else {
                false
            }
        };

        let llm_clone = self.clone();
        let aid = agent_id.clone();
        let aname = display_name.clone();
        let acid_clone = acid.clone();
        let rmodel = resolved_model.clone();
        let reff = normalized_effort.clone();
        let ws_owned = ws_str.to_string();
        let perm = sub_perm_str.clone();
        let main_model = if active_chat_model.is_empty() {
            resolved_model.clone()
        } else {
            active_chat_model
        };

        let join_handle = tokio::spawn(async move {
            llm_clone
                .run_sub_agent_loop(
                    "head-assistant",
                    None,
                    &aid,
                    &aname,
                    Some(&acid_clone),
                    prov,
                    &rmodel,
                    &reff,
                    &system_prompt,
                    &question,
                    allow_tools,
                    Some(&ws_owned),
                    &perm,
                    &main_model,
                    tx,
                )
                .await;
        });
        let abort_h = join_handle.abort_handle();
        if was_active {
            let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut("head-assistant") {
                st.sub_agent_handles.insert(agent_id, abort_h);
            } else {
                self.detached_sub_agents
                    .lock()
                    .unwrap()
                    .insert(detached_sub_agent_key("head-assistant", &agent_id), abort_h);
            }
        } else {
            self.detached_sub_agents
                .lock()
                .unwrap()
                .insert(detached_sub_agent_key("head-assistant", &agent_id), abort_h);
        }

        Ok(snap)
    }

    pub(super) fn list_agents_tool(&self, chat_id: &str, caller_id: &str, caller_name: &str) -> (Value, Value) {
        let is_ma_child = chat_id == "head-assistant" && caller_id != "main";
        let mut agents = vec![json!({
            "id": "main",
            "name": if chat_id == "head-assistant" { "Main Assistant" } else { "Main Agent" },
            "role": "main",
            "status": "running",
            "isYou": caller_id == "main"
        })];
        {
            let map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get(chat_id) {
                for sa in &st.sub_agents {
                    if is_ma_child && sa.id != caller_id {
                        continue;
                    }
                    agents.push(json!({
                        "id": sa.id,
                        "name": sa.name,
                        "emoji": if sa.emoji.is_empty() { Value::Null } else { json!(sa.emoji) },
                        "role": "sub_agent",
                        "modelId": sa.model_id,
                        "permissionLevel": sa.permission_level,
                        "status": sa.status,
                        "chatId": sa.chat_id,
                        "isYou": sa.id == caller_id
                    }));
                }
            }
        }
        let count = agents.len();
        let res = json!({
            "ok": true,
            "yourId": caller_id,
            "yourName": caller_name,
            "agents": agents,
            "note": if is_ma_child {
                "Use `ask_agent(to: \"main\", message)` to message the Main Assistant."
            } else {
                "Use the exact `id` field as `to` when calling `ask_agent` to message or transfer context to another agent."
            }
        });
        let step = json!({
            "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
            "kind": "tool",
            "label": "Listed active agents",
            "detail": format!("{count} agent{}", if count == 1 { "" } else { "s" }),
            "duration": "0ms"
        });
        (res, step)
    }

    pub(super) fn stop_sub_agent_tool(
        &self,
        chat_id: &str,
        args: &Value,
        tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    ) -> (Value, Value) {
        let target = args
            .get("agent_id")
            .or_else(|| args.get("agentId"))
            .or_else(|| args.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if target.is_empty() {
            return (
                json!({ "ok": false, "error": "Provide the exact `agent_id` to stop (or 'all')." }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": "Stop sub-agent failed",
                    "detail": "Missing agent_id",
                    "duration": "0ms"
                }),
            );
        }
        let stop_all = target.eq_ignore_ascii_case("all");
        let now_lbl = now_time_label();
        let live_ids = self.live_chat_ids_if_assistant(chat_id);
        let (stopped_ids, stopped_chat_ids, remaining_slots, notify_opt) = {
            let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut(chat_id) {
                let mut ids = Vec::new();
                let mut cids = Vec::new();
                for sa in &mut st.sub_agents {
                    let matches = stop_all || sa.id.eq_ignore_ascii_case(target);
                    if matches && sa.status != "stopped" {
                        if let Some(h) = st.sub_agent_handles.remove(&sa.id) {
                            h.abort();
                        }
                        if let Some(h) = self
                            .detached_sub_agents
                            .lock()
                            .unwrap()
                            .remove(&detached_sub_agent_key(chat_id, &sa.id))
                        {
                            h.abort();
                        }
                        sa.status = "stopped".to_string();
                        if sa.finished_at.is_none() {
                            sa.finished_at = Some(now_lbl.clone());
                        }
                        if let Some(ref acid) = sa.chat_id {
                            cids.push(acid.clone());
                        }
                        let _ = tx.send(("sub_agent".to_string(), sa.to_json()));
                        ids.push(sa.id.clone());
                    }
                }
                let active_n = Self::count_active_sub_agents_with(&st.sub_agents, live_ids.as_ref());
                let rem = st.max_sub_agents.saturating_sub(active_n);
                (ids, cids, rem, Some(st.sub_agent_notify.clone()))
            } else {
                (Vec::new(), Vec::new(), 0, None)
            }
        };
        if let Some(n) = notify_opt {
            n.notify_waiters();
        }
        if !stopped_chat_ids.is_empty() {
            for acid in &stopped_chat_ids {
                if let Ok(Some(mut c)) = self.db.get_chat(acid) {
                    if let Some(cm) = c.as_object_mut() {
                        cm.insert("status".into(), json!("idle"));
                    }
                    let _ = self.db.upsert_chat(&c);
                }
            }
            self.broadcast_chats_updated();
        }
        if stopped_ids.is_empty() {
            return (
                json!({ "ok": false, "error": format!("No active sub-agent found with ID '{target}'. Call `list_agents` to view current IDs.") }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Stop sub-agent: {target}"),
                    "detail": "Not found or already stopped",
                    "duration": "0ms"
                }),
            );
        }
        let joined = stopped_ids.join(", ");
        let is_assistant = chat_id == "head-assistant";
        let res = json!({
            "ok": true,
            "stopped": stopped_ids,
            "remainingSlots": if is_assistant { Value::Null } else { json!(remaining_slots) }
        });
        let step = json!({
            "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
            "kind": "tool",
            "label": if stop_all { "Stopped all sub-agents".to_string() } else { format!("Stopped sub-agent: {joined}") },
            "detail": if is_assistant {
                format!("{} stopped", stopped_ids.len())
            } else {
                format!("{remaining_slots} slot{} available", if remaining_slots == 1 { "" } else { "s" })
            },
            "duration": "0ms"
        });
        (res, step)
    }

    pub(super) fn delete_agent_chat_tool(
        &self,
        chat_id: &str,
        args: &Value,
        tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    ) -> (Value, Value) {
        if chat_id != "head-assistant" {
            return (
                json!({ "ok": false, "blocked": true, "error": "Only the Main Assistant can delete agent chats." }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": "Delete agent chat blocked",
                    "detail": "Main Assistant only",
                    "duration": "0ms"
                }),
            );
        }
        let target = args
            .get("agent_id")
            .or_else(|| args.get("agentId"))
            .or_else(|| args.get("chat_id"))
            .or_else(|| args.get("chatId"))
            .or_else(|| args.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if target.is_empty() {
            return (
                json!({ "ok": false, "error": "Provide `agent_id` (agent ID, name, chat ID, or 'all')." }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": "Delete agent chat failed",
                    "detail": "Missing agent_id",
                    "duration": "0ms"
                }),
            );
        }
        let del_all = target.eq_ignore_ascii_case("all");
        let now_lbl = now_time_label();
        let all_chats = self.db.list_chats().unwrap_or_default();
        let mut to_delete_chat_ids: HashSet<String> = HashSet::new();
        let mut deleted_labels: Vec<String> = Vec::new();
        for c in &all_chats {
            let is_agent = c.get("isAgentChat").and_then(|v| v.as_bool()).unwrap_or(false)
                || c.get("id").and_then(|v| v.as_str()).map(|s| s.starts_with("agent-")).unwrap_or(false);
            if !is_agent {
                continue;
            }
            let cid = c.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let aid = c.get("agentId").and_then(|v| v.as_str()).unwrap_or("");
            let aname = c.get("agentName").and_then(|v| v.as_str()).unwrap_or("");
            let title = c.get("title").and_then(|v| v.as_str()).unwrap_or("");
            if del_all
                || cid.eq_ignore_ascii_case(target)
                || aid.eq_ignore_ascii_case(target)
                || aname.eq_ignore_ascii_case(target)
                || title.eq_ignore_ascii_case(target)
            {
                if !cid.is_empty() && to_delete_chat_ids.insert(cid.to_string()) {
                    let lbl = if !aid.is_empty() { aid } else if !title.is_empty() { title } else { cid };
                    deleted_labels.push(lbl.to_string());
                }
            }
        }
        let mut deleted_agent_ids: Vec<String> = Vec::new();
        let notify_opt = {
            let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut("head-assistant") {
                for sa in &mut st.sub_agents {
                    let matches = del_all
                        || sa.id.eq_ignore_ascii_case(target)
                        || sa.name.eq_ignore_ascii_case(target)
                        || sa.chat_id.as_deref().map(|c| c.eq_ignore_ascii_case(target) || to_delete_chat_ids.contains(c)).unwrap_or(false);
                    if matches {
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
                        if let Some(acid) = sa.chat_id.take() {
                            if to_delete_chat_ids.insert(acid) {
                                deleted_labels.push(sa.id.clone());
                            }
                        }
                        sa.status = "stopped".to_string();
                        if sa.finished_at.is_none() {
                            sa.finished_at = Some(now_lbl.clone());
                        }
                        let _ = tx.send(("sub_agent".to_string(), sa.to_json()));
                        deleted_agent_ids.push(sa.id.clone());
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
        let mut actually_deleted: Vec<String> = Vec::new();
        for cid in &to_delete_chat_ids {
            if self.db.delete_chat(cid).unwrap_or(false) {
                actually_deleted.push(cid.clone());
            }
        }
        if !actually_deleted.is_empty() {
            self.broadcast_chats_updated();
        }
        let _ = (actually_deleted.len(), deleted_agent_ids.len());
        if actually_deleted.is_empty() && deleted_agent_ids.is_empty() {
            return (
                json!({ "ok": false, "error": format!("No agent chat found matching '{target}'. Call `list_agents` to view current agents.") }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Delete agent chat: {target}"),
                    "detail": "Not found",
                    "duration": "0ms"
                }),
            );
        }
        let joined = if deleted_labels.is_empty() {
            deleted_agent_ids.join(", ")
        } else {
            deleted_labels.join(", ")
        };
        let res = json!({
            "ok": true,
            "deletedChatIds": actually_deleted,
            "deletedAgentIds": deleted_agent_ids
        });
        let step = json!({
            "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
            "kind": "tool",
            "label": if del_all { "Deleted all agent chats".to_string() } else { format!("Deleted agent chat: {joined}") },
            "detail": format!("{} deleted", actually_deleted.len()),
            "duration": "0ms"
        });
        (res, step)
    }

}
