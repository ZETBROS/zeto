use super::*;

pub(super) fn pick_task_reasoning_effort(
    task_text: &str,
    supported: &[String],
    default_eff: &str,
) -> String {
    let pick_first = |prefs: &[&str]| -> Option<String> {
        for p in prefs {
            if let Some(found) = supported.iter().find(|s| s.eq_ignore_ascii_case(p)) {
                return Some(found.clone());
            }
        }
        None
    };
    let low = task_text.to_lowercase();
    let is_deep = [
        "debug", "architect", "refactor", "audit", "security", "algorithm", "optimize",
        "analyze", "analyse", "compare", "design", "root cause", "migrate", "plan",
        "research", "deep", "investigate", "complex", "review",
    ]
    .iter()
    .any(|kw| low.contains(kw));
    let is_quick = [
        "weather", "price", "time", "date", "lookup", "search", "find", "check",
        "status", "list", "quick", "short", "brief", "summarize", "summary",
        "translate", "convert", "spot", "draft", "reply", "ping",
    ]
    .iter()
    .any(|kw| low.contains(kw));
    if is_deep && !is_quick {
        if let Some(v) = pick_first(&["high", "xhigh", "max", "medium"]) {
            return v;
        }
    } else if is_quick {
        if let Some(v) = pick_first(&["low", "minimal", "none", "off", "medium"]) {
            return v;
        }
    } else if let Some(v) = pick_first(&["medium", "default", "low", "high"]) {
        return v;
    }
    if !default_eff.is_empty() && supported.iter().any(|s| s == default_eff) {
        default_eff.to_string()
    } else {
        supported.first().cloned().unwrap_or_default()
    }
}

impl LlmService {
    pub(super) fn collect_used_agent_emojis(&self, chat_id: &str, ignore_approval_id: Option<&str>) -> Vec<String> {
        let mut used: Vec<String> = Vec::new();
        let live_chat_ids_opt = self.live_chat_ids_if_assistant(chat_id);
        {
            let map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get(chat_id) {
                for sa in &st.sub_agents {
                    let is_live = match &live_chat_ids_opt {
                        Some(live) => sa.chat_id.as_deref().map(|cid| live.contains(cid)).unwrap_or(false),
                        None => true,
                    };
                    if is_live && !sa.emoji.trim().is_empty() {
                        used.push(sa.emoji.clone());
                    }
                }
                if chat_id == "head-assistant" {
                    for apr in &st.pending_approvals {
                        let aid = apr.get("id").and_then(|v| v.as_str());
                        if apr.get("status").and_then(|v| v.as_str()) == Some("pending")
                            && (ignore_approval_id.is_none() || aid != ignore_approval_id)
                        {
                            if let Some(em) = apr.pointer("/agentRequest/emoji").and_then(|v| v.as_str()) {
                                if !em.trim().is_empty() {
                                    used.push(em.trim().to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
        if chat_id == "head-assistant" {
            let mut live_agent_chat_ids: HashSet<String> = HashSet::new();
            if let Ok(chats) = self.db.list_chats() {
                for c in chats {
                    let is_agent = c.get("isAgentChat").and_then(|v| v.as_bool()).unwrap_or(false)
                        || c.get("id").and_then(|v| v.as_str()).map(|s| s.starts_with("agent-")).unwrap_or(false);
                    if !is_agent || c.get("archived").and_then(|v| v.as_bool()).unwrap_or(false) {
                        continue;
                    }
                    if let Some(cid) = c.get("id").and_then(|v| v.as_str()) {
                        live_agent_chat_ids.insert(cid.to_string());
                    }
                    if let Some(em) = c.get("agentEmoji").and_then(|v| v.as_str()) {
                        if !em.trim().is_empty() {
                            used.push(em.trim().to_string());
                        }
                    }
                }
            }
            if let Ok(asst) = self.db.get_assistant() {
                if let Some(msgs) = asst.get("messages").and_then(|v| v.as_array()) {
                    for m in msgs {
                        if let Some(subs) = m.get("subAgents").and_then(|v| v.as_array()) {
                            for sa in subs {
                                let is_live = sa
                                    .get("chatId")
                                    .and_then(|v| v.as_str())
                                    .map(|cid| live_agent_chat_ids.contains(cid))
                                    .unwrap_or(false);
                                if !is_live {
                                    continue;
                                }
                                if let Some(em) = sa.get("emoji").and_then(|v| v.as_str()) {
                                    if !em.trim().is_empty() {
                                        used.push(em.trim().to_string());
                                    }
                                }
                            }
                        }
                        if let Some(aprs) = m.get("approvals").and_then(|v| v.as_array()) {
                            for apr in aprs {
                                let aid = apr.get("id").and_then(|v| v.as_str());
                                if apr.get("status").and_then(|v| v.as_str()) == Some("pending")
                                    && (ignore_approval_id.is_none() || aid != ignore_approval_id)
                                {
                                    if let Some(em) = apr.pointer("/agentRequest/emoji").and_then(|v| v.as_str()) {
                                        if !em.trim().is_empty() {
                                            used.push(em.trim().to_string());
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut seen: HashSet<String> = HashSet::new();
        used.retain(|e| {
            let k = normalize_emoji_key(e);
            !k.is_empty() && seen.insert(k)
        });
        used
    }

    pub(super) fn list_available_models_tool(&self, chat_id: &str, parent_permission: &str) -> (Value, Value) {
        let caps = self.model_capabilities();
        let models: Vec<Value> = caps
            .into_iter()
            .map(|c| {
                let levels = c.get("reasoningLevels").cloned().unwrap_or_else(|| json!([]));
                json!({
                    "id": c.get("id").cloned().unwrap_or(json!("")),
                    "label": c.get("label").cloned().unwrap_or(json!("")),
                    "provider": c.get("provider").cloned().unwrap_or(json!("")),
                    "reasoningLevels": levels,
                    "defaultReasoning": c.get("defaultReasoning").cloned().unwrap_or(Value::Null),
                    "supportsVision": c.get("supportsVision").cloned().unwrap_or(Value::Null)
                })
            })
            .collect();
        let live_ids = self.live_chat_ids_if_assistant(chat_id);
        let (max_sa, spawned) = {
            let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut(chat_id) {
                st.listed_models = true;
                let active_n = Self::count_active_sub_agents_with(&st.sub_agents, live_ids.as_ref());
                (st.max_sub_agents, active_n)
            } else {
                (0, 0)
            }
        };
        let is_assistant = chat_id == "head-assistant";
        let used_emojis = self.collect_used_agent_emojis(chat_id, None);
        let remaining = if is_assistant { usize::MAX } else { max_sa.saturating_sub(spawned) };
        let count = models.len();
        let max_perm = crate::permissions::PermissionLevel::parse(parent_permission).as_str();
        let allowed_perms: Vec<&str> = match max_perm {
            "full" => vec!["sandbox", "standard", "full"],
            "standard" => vec!["sandbox", "standard"],
            _ => vec!["sandbox"],
        };
        let res = if is_assistant {
            json!({
                "ok": true,
                "models": models,
                "modelGuideUrl": super::providers::MODEL_GUIDE_URL,
                "modelGuideRawUrl": super::providers::MODEL_GUIDE_RAW_URL,
                "unlimited": true,
                "maxSubAgents": Value::Null,
                "spawnedSoFar": spawned,
                "remaining": Value::Null,
                "maxPermissionLevel": max_perm,
                "allowedPermissionLevels": allowed_perms,
                "requiresUserApproval": true,
                "usedEmojis": used_emojis,
                "note": "No fixed agent limit — create dedicated, purpose-built agents (e.g. one for Gmail, one for Google Drive) and reuse matching existing ones. Select an exact model `id`, a supported `reasoningLevels` value (if any), the lowest `permission_level` needed, a fitting `emoji` NOT in `usedEmojis`, and a clear `purpose` stating what the agent is for, then call `spawn_sub_agent` to request user approval."
            })
        } else {
            json!({
                "ok": true,
                "models": models,
                "modelGuideUrl": super::providers::MODEL_GUIDE_URL,
                "modelGuideRawUrl": super::providers::MODEL_GUIDE_RAW_URL,
                "maxSubAgents": max_sa,
                "spawnedSoFar": spawned,
                "remaining": remaining,
                "maxPermissionLevel": max_perm,
                "allowedPermissionLevels": allowed_perms,
                "usedEmojis": used_emojis,
                "note": "Select an exact model `id`, a supported value from its `reasoningLevels` (if any), the lowest `permission_level` from `allowedPermissionLevels` needed for the task, and a fitting `emoji` NOT in `usedEmojis`, then call `spawn_sub_agent`."
            })
        };
        let detail = if is_assistant {
            format!("{count} configured model{} · {spawned} active agent{} (no limit)", if count == 1 { "" } else { "s" }, if spawned == 1 { "" } else { "s" })
        } else {
            format!("{count} configured model{} · {remaining}/{max_sa} sub-agent slot{} left", if count == 1 { "" } else { "s" }, if remaining == 1 { "" } else { "s" })
        };
        let step = json!({
            "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
            "kind": "tool",
            "label": "Listed available models",
            "detail": detail,
            "duration": "0ms"
        });
        (res, step)
    }

    pub(super) async fn spawn_sub_agent_tool(
        &self,
        chat_id: &str,
        groupie_id: Option<&str>,
        active_chat_model: &str,
        workspace_path: Option<&str>,
        permission_level: &str,
        args: &Value,
        tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    ) -> (Value, Value) {
        let name: String = args
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .chars()
            .take(40)
            .collect();
        let model_id = args
            .get("model_id")
            .or_else(|| args.get("modelId"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let reasoning_effort = args
            .get("reasoning_effort")
            .or_else(|| args.get("reasoningEffort"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let role: String = args
            .get("role")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .chars()
            .take(160)
            .collect();
        let purpose: String = args
            .get("purpose")
            .or_else(|| args.get("description"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .chars()
            .take(280)
            .collect();
        let requested_emoji: String = args
            .get("emoji")
            .or_else(|| args.get("icon"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let requested_perm_raw = args
            .get("permission_level")
            .or_else(|| args.get("permissionLevel"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let raw_question = args
            .get("question")
            .or_else(|| args.get("prompt"))
            .or_else(|| args.get("task"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let scope = args
            .get("scope")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let constraints = args
            .get("constraints")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let mut question = raw_question;
        if !scope.is_empty() {
            question.push_str(&format!("\n\nScope: {scope}"));
        }
        if !constraints.is_empty() {
            question.push_str(&format!("\n\nConstraints: {constraints}"));
        }
        let allow_tools = args
            .get("allow_tools")
            .or_else(|| args.get("allowTools"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let assigned_skills: Vec<String> = args
            .get("skills")
            .or_else(|| args.get("assignedSkills"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|i| i.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let assigned_mcp_servers: Vec<String> = args
            .get("mcp_servers")
            .or_else(|| args.get("mcpServers"))
            .or_else(|| args.get("assignedMcpServers"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|i| i.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let background = args
            .get("background")
            .or_else(|| args.get("detach"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let err_out = |label: &str, msg: &str| {
            (
                json!({ "ok": false, "error": msg }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": label,
                    "detail": msg,
                    "duration": "0ms"
                }),
            )
        };

        if name.is_empty() {
            return err_out("Sub-agent spawn failed", "Provide a non-empty descriptive `name` for the sub-agent.");
        }
        if question.is_empty() {
            return err_out("Sub-agent spawn failed", "`question` is required.");
        }
        let parent_perm = crate::permissions::PermissionLevel::parse(permission_level);
        let requested_perm = if requested_perm_raw.is_empty() {
            crate::permissions::PermissionLevel::Sandbox
        } else {
            crate::permissions::PermissionLevel::parse(requested_perm_raw)
        };
        if permission_rank(requested_perm) > permission_rank(parent_perm) {
            return err_out(
                "Sub-agent permission too high",
                &format!(
                    "Cannot assign permission_level '{}' because this chat's active permission is '{}'. Choose '{}' or lower.",
                    requested_perm.as_str(),
                    parent_perm.as_str(),
                    parent_perm.as_str()
                ),
            );
        }
        let sub_perm_str = requested_perm.as_str().to_string();

        let is_assistant = chat_id == "head-assistant";
        let resolved_purpose = if !purpose.is_empty() {
            purpose.clone()
        } else if !role.is_empty() {
            role.clone()
        } else {
            String::new()
        };
        if is_assistant && resolved_purpose.is_empty() {
            return err_out(
                "Agent purpose required",
                "Provide a clear `purpose` describing what this dedicated agent is for (e.g. 'Gmail — read, organize, and draft emails' or 'Google Drive — search and organize files') so the user can review and approve it.",
            );
        }
        let live_ids = self.live_chat_ids_if_assistant(chat_id);
        let (max_sa, active_count, listed) = {
            let map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            map.get(chat_id)
                .map(|st| {
                    let active_n = Self::count_active_sub_agents_with(&st.sub_agents, live_ids.as_ref());
                    let cap = if is_assistant { usize::MAX } else { st.max_sub_agents };
                    (cap, active_n, st.listed_models)
                })
                .unwrap_or((0, 0, false))
        };
        if !is_assistant {
            if max_sa == 0 {
                return err_out(
                    "Sub-agents disabled",
                    "Sub-agents are disabled for this chat (max is 0). Ask the user to raise Max Sub-Agents in Chat Settings at the top right.",
                );
            }
            if active_count >= max_sa {
                return err_out(
                    "Sub-agent limit reached",
                    &format!("Sub-agent limit reached ({active_count}/{max_sa} active). Stop an existing sub-agent with `stop_sub_agent` to free a slot, reuse one via `ask_agent`, or ask the user to raise the limit in Chat Settings."),
                );
            }
        }
        if !listed {
            return err_out(
                "Sub-agent spawn requires model check",
                "Call `list_available_models` first so you can inspect the user's configured models and supported reasoning levels before spawning a sub-agent.",
            );
        }

        let providers = match self.db.list_providers(true) {
            Ok(p) => p,
            Err(e) => return err_out("Sub-agent spawn failed", &e),
        };
        let Some((prov, resolved_model)) = find_exact_provider_model(&providers, &model_id) else {
            return err_out(
                "Sub-agent spawn failed",
                &format!("Model '{model_id}' is not in the user's configured provider models. Pick an exact `id` from `list_available_models`."),
            );
        };

        // Validate reasoning_effort against live API capabilities when provided
        let mut normalized_effort = reasoning_effort.to_lowercase();
        let caps = self.model_capabilities();
        if let Some(cap) = caps.iter().find(|c| {
            c.get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.eq_ignore_ascii_case(&resolved_model))
                .unwrap_or(false)
        }) {
            let supported: Vec<String> = cap
                .get("reasoningLevels")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| {
                            v.as_str()
                                .or_else(|| v.get("value").and_then(|x| x.as_str()))
                                .or_else(|| v.get("id").and_then(|x| x.as_str()))
                                .map(|s| s.trim().to_lowercase())
                        })
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            if !supported.is_empty() && !normalized_effort.is_empty() && normalized_effort != "auto" {
                if !supported.iter().any(|s| s == &normalized_effort)
                    && !(normalized_effort == "none" && supported.iter().any(|s| s == "off"))
                    && !(normalized_effort == "off" && supported.iter().any(|s| s == "none"))
                {
                    return err_out(
                        "Unsupported reasoning level",
                        &format!(
                            "Model '{resolved_model}' does not support reasoning_effort '{normalized_effort}'. Supported levels: {}",
                            supported.join(", ")
                        ),
                    );
                }
            } else if !supported.is_empty() {
                let default_eff = cap
                    .get("defaultReasoning")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_lowercase();
                normalized_effort = pick_task_reasoning_effort(
                    &format!("{name} {role} {resolved_purpose}"),
                    &supported,
                    &default_eff,
                );
            } else if supported.is_empty() {
                normalized_effort.clear();
            }
        }

        let used_emojis = self.collect_used_agent_emojis(chat_id, None);
        let chosen_emoji = pick_unique_agent_emoji(&requested_emoji, &name, &role, &resolved_purpose, &used_emojis);

        if is_assistant {
            let approval_id = format!("apr-{}", uuid::Uuid::new_v4().simple());
            let approval = json!({
                "id": approval_id,
                "kind": "spawn_sub_agent",
                "command": format!("Create agent: {name}"),
                "target": resolved_purpose,
                "status": "pending",
                "agentRequest": {
                    "name": name,
                    "role": role,
                    "purpose": resolved_purpose,
                    "emoji": chosen_emoji,
                    "modelId": resolved_model,
                    "reasoningEffort": normalized_effort,
                    "permissionLevel": sub_perm_str,
                    "question": question,
                    "allowTools": allow_tools,
                    "assignedSkills": assigned_skills,
                    "assignedMcpServers": assigned_mcp_servers,
                    "background": true,
                    "workspacePath": workspace_path.unwrap_or(""),
                    "activeChatModel": active_chat_model
                }
            });
            {
                let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(st) = map.get_mut(chat_id) {
                    st.pending_approvals.push(approval.clone());
                }
            }
            let _ = tx.send(("approval".to_string(), approval));
            let _ = tx.send((
                "activity".to_string(),
                json!({ "kind": "question", "label": format!("Waiting for approval: {name}") }),
            ));
            let eff_tag = if normalized_effort.is_empty() {
                String::new()
            } else {
                format!(" · {normalized_effort}")
            };
            return (
                json!({
                    "ok": true,
                    "pendingApproval": true,
                    "approvalId": approval_id,
                    "name": name,
                    "role": role,
                    "purpose": resolved_purpose,
                    "emoji": chosen_emoji,
                    "modelId": resolved_model,
                    "reasoningEffort": if normalized_effort.is_empty() { Value::Null } else { json!(normalized_effort) },
                    "permissionLevel": sub_perm_str,
                    "note": format!("Approval card posted to the user to create dedicated agent '{name}' for: \"{resolved_purpose}\". The agent has NOT been created or launched yet. Briefly explain what it is for and ask the user to click Approve or Deny on the card — do NOT claim it was created or is running.")
                }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Requested approval for agent: {name}"),
                    "detail": format!("{resolved_purpose} · {resolved_model}{eff_tag} · {sub_perm_str}"),
                    "duration": "0ms"
                }),
            );
        }

        let (agent_id, known_peers) = {
            let map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            let existing_ids: Vec<String> = map
                .get(chat_id)
                .map(|st| st.sub_agents.iter().map(|s| s.id.clone()).collect())
                .unwrap_or_default();
            let gen_id = generate_sub_agent_id(&name, &role, &existing_ids);
            let known_peers = if is_assistant {
                "- `main` — Main Assistant".to_string()
            } else {
                let mut lines = vec!["- `main` — Main Agent".to_string()];
                if let Some(st) = map.get(chat_id) {
                    for s in &st.sub_agents {
                        if s.status != "stopped" {
                            lines.push(format!("- `{}` ({})", s.id, s.status));
                        }
                    }
                }
                lines.join("\n")
            };
            (gen_id, known_peers)
        };
        let display_name = if role.trim().is_empty() && name.eq_ignore_ascii_case(agent_id.split(" - ").nth(1).unwrap_or("")) {
            agent_id.clone()
        } else {
            name.clone()
        };
        let sub_browser_enabled = if is_assistant {
            self.db
                .get_ui_settings()
                .ok()
                .and_then(|s| s.get("browserSkillEnabled").and_then(|v| v.as_bool()))
                .unwrap_or(true)
        } else {
            false
        };
        let mut system_prompt = build_sub_agent_system_prompt(
            &display_name,
            &agent_id,
            &role,
            workspace_path,
            &sub_perm_str,
            allow_tools,
            &known_peers,
            is_assistant,
            sub_browser_enabled,
        );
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
        let now_lbl = now_time_label();
        let now_stamp = now_local_stamp();
        let agent_chat_id: Option<String> = if is_assistant {
            let acid = format!("agent-{}", &uuid::Uuid::new_v4().simple().to_string()[..16]);
            let asst_name = self
                .db
                .get_assistant()
                .ok()
                .and_then(|a| a.get("name").and_then(|v| v.as_str()).map(ToString::to_string))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Zeto".to_string());
            let default_ws = crate::db::default_home_dir();
            let ws_str = workspace_path
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or(default_ws.as_str());
            let ws_name = std::path::Path::new(ws_str)
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Workspace")
                .to_string();
            let role_sys = if role.trim().is_empty() {
                format!("You are {display_name} ({agent_id}), an agent created by {asst_name}.")
            } else {
                format!(
                    "You are {display_name} ({agent_id}), an agent created by {asst_name}. Role: {}",
                    role.trim()
                )
            };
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
                "managedByAssistant": true,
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
            Some(acid)
        } else {
            None
        };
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
                    "author": "Main Agent",
                    "text": question,
                    "timestamp": now_lbl,
                    "sentAt": now_stamp
                }),
            ],
            started_at: now_lbl,
            finished_at: None,
            duration_ms: None,
            background,
            chat_id: agent_chat_id.clone(),
            compact_summary: None,
            assigned_skills: assigned_skills.clone(),
            assigned_mcp_servers: assigned_mcp_servers.clone(),
        };
        let snap = rec.to_json();
        let peers_roster: Vec<Value> = {
            let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut(chat_id) {
                st.sub_agents.push(rec);
                let mut list = vec![json!({ "id": "main", "name": "Main Agent", "status": "running" })];
                for s in &st.sub_agents {
                    list.push(json!({ "id": s.id, "name": s.name, "status": s.status }));
                }
                list
            } else {
                vec![json!({ "id": "main", "name": "Main Agent", "status": "running" })]
            }
        };
        let _ = tx.send(("sub_agent".to_string(), snap));

        let llm_clone = self.clone();
        let cid = chat_id.to_string();
        let gid = groupie_id.map(|s| s.to_string());
        let aid = agent_id.clone();
        let aname = display_name.clone();
        let rmodel = resolved_model.clone();
        let reff = normalized_effort.clone();
        let ws = workspace_path
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .or_else(|| Some(crate::db::default_home_dir()));
        let perm = sub_perm_str.clone();
        let main_model = active_chat_model.to_string();
        let tx_clone = tx.clone();
        let acid_clone = agent_chat_id.clone();

        let join_handle = tokio::spawn(async move {
            llm_clone
                .run_sub_agent_loop(
                    &cid,
                    gid.as_deref(),
                    &aid,
                    &aname,
                    acid_clone.as_deref(),
                    prov,
                    &rmodel,
                    &reff,
                    &system_prompt,
                    &question,
                    allow_tools,
                    ws.as_deref(),
                    &perm,
                    &main_model,
                    tx_clone,
                )
                .await;
        });
        {
            let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut(chat_id) {
                st.sub_agent_handles.insert(agent_id.clone(), join_handle.abort_handle());
            }
        }

        let eff_tag = if normalized_effort.is_empty() {
            String::new()
        } else {
            format!(" · {normalized_effort}")
        };
        if !background && !is_assistant {
            let wait_started = Instant::now();
            self.wait_for_sub_agents(chat_id, Some(&agent_id), 120).await;
            let (finished, fresh_roster) = {
                let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
                let snap_sa = map.get_mut(chat_id).and_then(|st| {
                    let s = st.sub_agents.iter().find(|x| x.id == agent_id).cloned();
                    if let Some(ref sa) = s {
                        if sa.status != "running" {
                            st.queued_agent_updates.retain(|msg| {
                                !msg.starts_with(&format!("[Sub-Agent Completed: {} (", sa.id))
                                    && !msg.starts_with(&format!("[Sub-Agent Failed: {} (", sa.id))
                            });
                        }
                    }
                    s
                });
                let roster = if let Some(st) = map.get(chat_id) {
                    let mut list = vec![json!({ "id": "main", "name": "Main Agent", "status": "running" })];
                    for sa in &st.sub_agents {
                        list.push(json!({ "id": sa.id, "name": sa.name, "status": sa.status }));
                    }
                    list
                } else {
                    peers_roster.clone()
                };
                (snap_sa, roster)
            };
            let dur_ms = wait_started.elapsed().as_millis();
            let dur = if dur_ms >= 1000 {
                format!("{:.1}s", dur_ms as f64 / 1000.0)
            } else {
                format!("{dur_ms}ms")
            };
            let (status, reply, error, step_count, sa_dur) = match finished {
                Some(sa) => (sa.status, sa.reply, sa.error, sa.steps.len(), sa.duration_ms),
                None => ("running".to_string(), String::new(), None, 0, None),
            };
            let res = json!({
                "ok": true,
                "agentId": agent_id,
                "agentChatId": agent_chat_id,
                "name": display_name,
                "emoji": chosen_emoji,
                "modelId": resolved_model,
                "reasoningEffort": if normalized_effort.is_empty() { Value::Null } else { json!(normalized_effort) },
                "permissionLevel": sub_perm_str,
                "status": status,
                "background": false,
                "reply": reply,
                "error": error,
                "stepCount": step_count,
                "durationMs": sa_dur.unwrap_or(dur_ms as u64),
                "agents": fresh_roster,
            });
            let step = json!({
                "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                "kind": "tool",
                "label": if status == "running" {
                    format!("Spawned sub-agent: {agent_id} (still running)")
                } else {
                    format!("Sub-agent finished: {agent_id}")
                },
                "detail": format!("{resolved_model}{eff_tag} · {sub_perm_str}"),
                "subAgentId": agent_id,
                "subAgentName": agent_id,
                "subAgentChatId": agent_chat_id,
                "duration": dur
            });
            return (res, step);
        }
        let res = json!({
            "ok": true,
            "agentId": agent_id,
            "agentChatId": agent_chat_id,
            "name": display_name,
            "emoji": chosen_emoji,
            "modelId": resolved_model,
            "reasoningEffort": if normalized_effort.is_empty() { Value::Null } else { json!(normalized_effort) },
            "permissionLevel": sub_perm_str,
            "status": "running",
            "background": background,
            "agents": peers_roster,
            "note": if is_assistant && background {
                "Agent created as a directly-chattable chat under Agents (running in detached background mode). You can end your turn now (go to sleep) — Zeto will automatically wake you up with its final reply when it finishes. Use `stop_sub_agent` to stop it or `delete_agent_chat` to delete its chat."
            } else if is_assistant {
                "Agent created as a directly-chattable chat under Agents in the sidebar. Use its exact `agentId` with `ask_agent` (or `list_agents`), `get_sub_agent_status` to check/wait, `stop_sub_agent` to stop it, or `delete_agent_chat` to delete its chat."
            } else if background {
                "Sub-agent started in detached background mode. You can end your turn now (go to sleep, costing 0 tokens) — Zeto will automatically wake you up with its final reply when it finishes. Use `stop_sub_agent` to stop it."
            } else {
                "Sub-agent started in the background. Use its exact `agentId` with `ask_agent` (or pass IDs to other agents / call `list_agents`) to transfer messages without interrupting. Use `get_sub_agent_status` to check or wait, or `stop_sub_agent` to stop it."
            }
        });
        let step = json!({
            "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
            "kind": "tool",
            "label": format!("Spawned sub-agent: {agent_id}"),
            "detail": format!("{resolved_model}{eff_tag} · {sub_perm_str}"),
            "subAgentId": agent_id,
            "subAgentName": agent_id,
            "subAgentChatId": agent_chat_id,
            "duration": "0ms"
        });
        (res, step)
    }

}
