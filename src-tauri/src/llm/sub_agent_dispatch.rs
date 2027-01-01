use super::tools_policy::{is_blocked_in_plan_mode, is_chat_in_plan_mode};
use super::*;

impl LlmService {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn dispatch_main_tool(
        &self,
        name: &str,
        args: &Value,
        chat_id: &str,
        groupie_id: Option<&str>,
        active_chat_model: &str,
        workspace_path: Option<&str>,
        permission_level: &str,
        browser_enabled: bool,
        computer_enabled: bool,
        tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    ) -> (Value, Value) {
        if chat_id == "head-assistant" && !is_assistant_tool_allowed(name) {
            let reason = format!(
                "Main Assistant is a Personal Assistant/coordinator and cannot call '{name}' (no direct code, file, write, shell, browser, or desktop access). Delegate this work to a sub-agent using `spawn_sub_agent`."
            );
            return (
                json!({ "ok": false, "blocked": true, "error": reason }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Blocked: {name}"),
                    "detail": reason,
                    "duration": "0ms"
                }),
            );
        }
        if chat_id != "head-assistant" && self.is_agent_chat_id(chat_id) && !is_agent_chat_tool_allowed(name) {
            let reason = if is_computer_control_tool(name) {
                format!("Blocked: computer control tool '{name}' is not available to this agent.")
            } else if is_agent_creation_tool(name) {
                format!("Blocked: this agent cannot create or manage other agents ('{name}').")
            } else if is_memory_tool(name) || matches!(name, "read_head_state" | "update_head_state") {
                format!("Blocked: this agent cannot access persistent memory ('{name}').")
            } else {
                format!("Blocked: tool '{name}' is not available to this agent.")
            };
            return (
                json!({ "ok": false, "blocked": true, "error": reason }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Blocked: {name}"),
                    "detail": reason,
                    "duration": "0ms"
                }),
            );
        }
        // Hard-gate mutating/bypass tools while in Plan mode so the AI always presents a draft plan
        // and waits for user approval before editing files, delegating writes, or running commands.
        if is_blocked_in_plan_mode(name) && is_chat_in_plan_mode(&self.db, chat_id) {
            let reason = format!(
                "Blocked in Plan mode: '{name}' is disabled until the user approves your plan. Do NOT execute or answer the task yet — save a structured draft plan via `call_tool({{ name: \"create_plan\", args: {{ title, summary, status: \"draft\", steps: [{{ title }}] }} }})`, then write a short summary telling the user they can click Approve or type changes in the plan card. Do NOT call `ask_user` for plan approval."
            );
            return (
                json!({ "ok": false, "blocked": true, "planMode": true, "error": reason }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Waiting for plan approval ({name})"),
                    "detail": "Plan mode blocks execution until approved",
                    "duration": "0ms"
                }),
            );
        }
        if name == "ask_user" && is_chat_in_plan_mode(&self.db, chat_id) {
            let has_draft = self.db.list_plans().unwrap_or_default().into_iter().any(|p| {
                p.get("chatId").and_then(|v| v.as_str()) == Some(chat_id)
                    && p.get("status").and_then(|v| v.as_str()) == Some("draft")
            });
            if has_draft {
                let reason = "Blocked in Plan mode: do NOT open an extra `ask_user` question box after saving a draft plan. The plan approval card already includes Approve and a change-request input.".to_string();
                return (
                    json!({ "ok": false, "blocked": true, "planMode": true, "error": reason }),
                    json!({
                        "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                        "kind": "tool",
                        "label": "Skipped duplicate question card",
                        "detail": "Plan card handles approval & feedback",
                        "duration": "0ms"
                    }),
                );
            }
        }
        let hook_started = Instant::now();
        let pre = hooks::run_pre_tool_use(
            &self.db,
            &self.events_tx,
            chat_id,
            None,
            name,
            args,
            workspace_path,
            permission_level,
        )
        .await;
        if pre.blocked {
            let reason = pre
                .reason
                .unwrap_or_else(|| format!("Blocked by PreToolUse hook for '{name}'."));
            let hname = pre.hook_name.unwrap_or_else(|| "PreToolUse".to_string());
            return (
                json!({ "ok": false, "blocked": true, "blockedByHook": hname, "error": reason }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Blocked by hook ({hname}): {name}"),
                    "detail": reason,
                    "duration": format!("{}ms", hook_started.elapsed().as_millis())
                }),
            );
        }
        let args = pre.updated_args.as_ref().unwrap_or(args);
        let is_org_chat = self
            .db
            .get_chat(chat_id)
            .ok()
            .flatten()
            .map(|c| crate::server::org_governance::is_org_chat_record(&c))
            .unwrap_or(false);
        if is_org_chat && tools_policy::is_org_chat_blocked_tool(name) {
            return (
                json!({ "ok": false, "blocked": true, "error": format!("Tool '{name}' is not available inside My Org.") }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Blocked in My Org: {name}"),
                    "detail": "Disabled for org roles",
                    "duration": "0ms"
                }),
            );
        }
        let (mut res, mut step) = match name {
            "call_tool" => {
                let started = Instant::now();
                let step_id = format!("step-{}", uuid::Uuid::new_v4().simple());
                let target_name = args
                    .get("name")
                    .or_else(|| args.get("tool"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let target_args = args
                    .get("args")
                    .or_else(|| args.get("arguments"))
                    .filter(|v| v.is_object())
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                if target_name.is_empty() {
                    (
                        json!({ "ok": false, "error": "Provide `name` (exact tool name from `toolbox`)." }),
                        json!({ "id": step_id, "kind": "tool", "label": "call_tool failed", "detail": "Missing name", "duration": "0ms" }),
                    )
                } else if target_name == "toolbox" || target_name == "call_tool" {
                    (
                        json!({ "ok": false, "error": "Recursive call_tool / toolbox calls are not allowed." }),
                        json!({ "id": step_id, "kind": "tool", "label": "call_tool blocked", "detail": target_name, "duration": "0ms" }),
                    )
                } else {
                    let is_assistant = chat_id == "head-assistant";
                    let allow_memory = !chat_id.starts_with("agent-");
                    let allow_episodic = allow_memory
                        && matches!(
                            self.resolve_chat_memory_scope(chat_id),
                            ChatMemoryScope::Assistant
                                | ChatMemoryScope::GroupieDefault(_)
                                | ChatMemoryScope::GroupieIndividual(_)
                        );
                    let include_sub_agents = is_assistant
                        || (allow_memory
                            && self
                                .db
                                .get_chat(chat_id)
                                .ok()
                                .flatten()
                                .and_then(|c| c.get("maxSubAgents").and_then(|v| v.as_u64()))
                                .unwrap_or(0)
                                > 0);
                    let all_allowed = openai_tools_spec(
                        browser_enabled,
                        computer_enabled,
                        include_sub_agents,
                        is_assistant,
                        allow_memory,
                        allow_episodic,
                        true,
                    );
                    let found_schema = all_allowed.as_array().and_then(|arr| {
                        arr.iter()
                            .filter_map(|t| t.get("function"))
                            .find(|f| f.get("name").and_then(|v| v.as_str()) == Some(target_name.as_str()))
                            .cloned()
                    });
                    if let Some(schema) = found_schema {
                        // Route through dispatch_main_tool so sub-agent, head-state, ask_user,
                        // and background-run tools work identically to direct tool calls.
                        let (mut inner_res, inner_step) = Box::pin(self.dispatch_main_tool(
                            &target_name,
                            &target_args,
                            chat_id,
                            groupie_id,
                            active_chat_model,
                            workspace_path,
                            permission_level,
                            browser_enabled,
                            computer_enabled,
                            tx,
                        ))
                        .await;
                        if inner_res.get("ok").and_then(|v| v.as_bool()) == Some(false) {
                            let err_low = inner_res
                                .get("error")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_ascii_lowercase();
                            let is_arg_err = err_low.contains("missing")
                                || err_low.contains("required")
                                || err_low.contains("invalid")
                                || err_low.contains("provide ")
                                || err_low.contains("parameter")
                                || err_low.contains("argument");
                            if is_arg_err {
                                if let Some(obj) = inner_res.as_object_mut() {
                                    obj.entry("expectedParameters").or_insert_with(|| {
                                        schema.get("parameters").cloned().unwrap_or_else(|| json!({}))
                                    });
                                }
                            }
                        }
                        if matches!(
                            target_name.as_str(),
                            "capture_desktop_screenshot"
                                | "browser_screenshot"
                                | "render_preview"
                                | "browser_navigate"
                                | "browser_click"
                        ) {
                            if let Some(obj) = inner_res.as_object_mut() {
                                obj.insert("_calledTool".into(), json!(target_name));
                            }
                        }
                        (inner_res, inner_step)
                    } else {
                        (
                            json!({
                                "ok": false,
                                "error": format!("Tool '{target_name}' is not available in this session (check `toolbox({{}})` for allowed tools)."),
                            }),
                            json!({
                                "id": step_id,
                                "kind": "tool",
                                "label": format!("Blocked tool: {target_name}"),
                                "detail": "Not allowed",
                                "duration": format!("{}ms", started.elapsed().as_millis()),
                            }),
                        )
                    }
                }
            }
            "ask_user" => self.post_user_question(chat_id, args, tx),
            "read_head_state" => self.read_head_state_tool(chat_id),
            "update_head_state" => self.update_head_state_tool(chat_id, args),
            "set_assistant_voice" => self.set_assistant_voice_tool(chat_id, args),
            "start_voice_call" => self.voice_call_control_tool(chat_id, "start", args),
            "end_voice_call" => self.voice_call_control_tool(chat_id, "end", args),
            "list_available_models" => self.list_available_models_tool(chat_id, permission_level),
            "list_agents" => self.list_agents_tool(chat_id, "main", "Main Agent"),
            "spawn_sub_agent" => self.spawn_sub_agent_tool(
                chat_id,
                groupie_id,
                active_chat_model,
                workspace_path,
                permission_level,
                args,
                tx,
            ).await,
            "ask_agent" => {
                self.ask_agent_tool(chat_id, "Main Agent", None, args, tx, active_chat_model)
                    .await
            }
            "get_sub_agent_status" => self.get_sub_agent_status_tool(chat_id, args).await,
            "stop_sub_agent" => self.stop_sub_agent_tool(chat_id, args, tx),
            "delete_agent_chat" => self.delete_agent_chat_tool(chat_id, args, tx),
            "start_background_run" => self.start_background_run_tool(chat_id, args, workspace_path, permission_level),
            "get_background_run" => self.get_background_run_tool(chat_id, args),
            "stop_background_run" => self.stop_background_run_tool(chat_id, args),
            _ => {
                self.execute_harness_tool(
                    name,
                    args,
                    chat_id,
                    groupie_id,
                    workspace_path,
                    permission_level,
                    browser_enabled,
                    computer_enabled,
                )
                .await
            }
        };
        let post_notes = hooks::run_post_tool_use(
            &self.db,
            &self.events_tx,
            chat_id,
            None,
            name,
            args,
            &res,
            hook_started.elapsed().as_millis() as u64,
            workspace_path,
        )
        .await;
        if !post_notes.is_empty() {
            let note_vals: Vec<Value> = post_notes
                .iter()
                .map(|n| json!({ "hook": n.hook, "ok": n.ok, "message": n.message }))
                .collect();
            if let Some(obj) = res.as_object_mut() {
                obj.insert("_hookNotes".into(), json!(note_vals));
            }
            if let Some(so) = step.as_object_mut() {
                let summary: String = post_notes
                    .iter()
                    .map(|n| format!("[hook:{}] {}", n.hook, n.message))
                    .collect::<Vec<_>>()
                    .join(" · ");
                let prev = so.get("detail").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let combined = if prev.is_empty() { summary } else { format!("{prev} · {summary}") };
                so.insert("detail".into(), json!(combined.chars().take(400).collect::<String>()));
            }
        }
        let res = crate::tool_cache::maybe_offload_tool_result(&self.db.data_dir, name, res);
        (res, step)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn execute_sub_agent_tool(
        &self,
        tool_name: &str,
        args: &Value,
        chat_id: &str,
        groupie_id: Option<&str>,
        agent_id: &str,
        agent_name: &str,
        agent_chat_id: Option<&str>,
        workspace_path: Option<&str>,
        permission_level: &str,
        allow_tools: bool,
        can_write: bool,
        browser_enabled: bool,
        main_model: &str,
        tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    ) -> (Value, Value) {
        let is_ma_agent = chat_id == "head-assistant";
        let permitted = if is_ma_agent {
            is_ma_agent_tool_allowed(tool_name, allow_tools, can_write, browser_enabled)
        } else {
            is_sub_agent_tool_allowed(tool_name, allow_tools, can_write)
        };
        if !permitted {
            let reason = match tool_name {
                t if is_agent_creation_tool(t) => {
                    format!("Blocked: agents cannot call '{t}'.")
                }
                "ask_user" => "Blocked: cannot ask the user directly during an autonomous run. Use ask_agent to message 'main' instead.".to_string(),
                t if t.starts_with("browser_") => {
                    if is_ma_agent {
                        format!("Blocked: browser skill is disabled for '{t}'.")
                    } else {
                        format!("Blocked: browser tool '{t}' is not available to sub-agents.")
                    }
                }
                t if is_computer_control_tool(t) => {
                    format!("Blocked: computer control tool '{t}' is not available to this agent.")
                }
                t if is_memory_tool(t) || matches!(t, "read_head_state" | "update_head_state") => {
                    format!("Blocked: persistent memory tool '{t}' is not available to this agent.")
                }
                "write_file" | "edit_file" | "delete_file" if !can_write => {
                    format!("Blocked: {tool_name} is not allowed under Sandbox permission.")
                }
                _ => format!("Blocked: tool '{tool_name}' is not permitted for this agent."),
            };
            return (
                json!({ "ok": false, "blocked": true, "error": reason }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Blocked: {tool_name}"),
                    "detail": reason,
                    "duration": "0ms"
                }),
            );
        }
        let exec_chat_id = if is_ma_agent {
            agent_chat_id.unwrap_or(chat_id)
        } else {
            chat_id
        };
        if is_blocked_in_plan_mode(tool_name) && is_chat_in_plan_mode(&self.db, chat_id) {
            let reason = format!(
                "Blocked in Plan mode: '{tool_name}' is disabled while the parent chat awaits plan approval."
            );
            return (
                json!({ "ok": false, "blocked": true, "planMode": true, "error": reason }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Waiting for plan approval ({tool_name})"),
                    "detail": "Parent chat is in Plan mode",
                    "duration": "0ms"
                }),
            );
        }
        let hook_started = Instant::now();
        let pre = hooks::run_pre_tool_use(
            &self.db,
            &self.events_tx,
            exec_chat_id,
            Some(agent_id),
            tool_name,
            args,
            workspace_path,
            permission_level,
        )
        .await;
        if pre.blocked {
            let reason = pre
                .reason
                .unwrap_or_else(|| format!("Blocked by PreToolUse hook for '{tool_name}'."));
            let hname = pre.hook_name.unwrap_or_else(|| "PreToolUse".to_string());
            return (
                json!({ "ok": false, "blocked": true, "blockedByHook": hname, "error": reason }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Blocked by hook ({hname}): {tool_name}"),
                    "detail": reason,
                    "duration": format!("{}ms", hook_started.elapsed().as_millis())
                }),
            );
        }
        let args = pre.updated_args.as_ref().unwrap_or(args);
        let (mut res, mut step) = match tool_name {
            "list_agents" => self.list_agents_tool(chat_id, agent_id, agent_name),
            "ask_agent" => {
                self.ask_agent_tool(chat_id, agent_name, Some(agent_id), args, tx, main_model)
                    .await
            }
            "start_background_run" => {
                self.start_background_run_tool(exec_chat_id, args, workspace_path, permission_level)
            }
            "get_background_run" => self.get_background_run_tool(exec_chat_id, args),
            "stop_background_run" => self.stop_background_run_tool(exec_chat_id, args),
            "list_skills" | "use_skill" | "list_mcp_servers" | "list_mcp_tools" | "call_mcp_tool" => {
                let (assigned_skills, assigned_mcps) = {
                    let mut sk = Vec::new();
                    let mut mc = Vec::new();
                    let map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(st) = map.get(chat_id) {
                        if let Some(sa) = st.sub_agents.iter().find(|s| s.id == agent_id) {
                            sk = sa.assigned_skills.clone();
                            mc = sa.assigned_mcp_servers.clone();
                        }
                    }
                    (sk, mc)
                };
                match tool_name {
                    "list_skills" => {
                        let filtered: Vec<Value> = skills::list_all_skills_summary(&self.db)
                            .into_iter()
                            .filter(|s| skills::is_ref_in_list(&assigned_skills, s, ""))
                            .collect();
                        (
                            json!({ "ok": true, "skills": filtered }),
                            json!({ "id": format!("step-{}", uuid::Uuid::new_v4().simple()), "kind": "tool", "label": "Listed assigned skills", "detail": format!("{} skill(s)", filtered.len()), "duration": "0ms" }),
                        )
                    }
                    "use_skill" => {
                        let needle = args.get("skill").or_else(|| args.get("name")).or_else(|| args.get("id")).and_then(|v| v.as_str()).unwrap_or("").trim();
                        let Some(found) = skills::get_any_skill(&self.db, needle) else {
                            return (
                                json!({ "ok": false, "error": format!("Skill '{needle}' not found.") }),
                                json!({ "id": format!("step-{}", uuid::Uuid::new_v4().simple()), "kind": "tool", "label": format!("Skill missing: {needle}"), "detail": "", "duration": "0ms" }),
                            );
                        };
                        if !skills::is_ref_in_list(&assigned_skills, &found, needle) {
                            return (
                                json!({ "ok": false, "blocked": true, "error": format!("Skill '{needle}' is not assigned to this agent by the main agent.") }),
                                json!({ "id": format!("step-{}", uuid::Uuid::new_v4().simple()), "kind": "tool", "label": format!("Blocked skill: {needle}"), "detail": "Not assigned", "duration": "0ms" }),
                            );
                        }
                        self.execute_harness_tool(tool_name, args, exec_chat_id, groupie_id, workspace_path, permission_level, false, false).await
                    }
                    "list_mcp_servers" => {
                        let active_keys = crate::mcp_pool::active_keys().await;
                        let filtered: Vec<Value> = skills::enrich_mcp_servers_with_pool(
                            skills::list_mcp_servers_summary(&self.db)
                                .into_iter()
                                .filter(|s| skills::is_ref_in_list(&assigned_mcps, s, ""))
                                .collect(),
                            &active_keys,
                        );
                        (
                            json!({ "ok": true, "servers": filtered }),
                            json!({ "id": format!("step-{}", uuid::Uuid::new_v4().simple()), "kind": "tool", "label": "Listed assigned MCP servers", "detail": format!("{} server(s)", filtered.len()), "duration": "0ms" }),
                        )
                    }
                    "list_mcp_tools" => {
                        let sref = args.get("server").or_else(|| args.get("server_id")).and_then(|v| v.as_str()).unwrap_or("").trim();
                        let Some(found) = skills::resolve_mcp_server(&self.db, sref) else {
                            return (
                                json!({ "ok": false, "error": format!("MCP server '{sref}' not found.") }),
                                json!({ "id": format!("step-{}", uuid::Uuid::new_v4().simple()), "kind": "tool", "label": format!("MCP missing: {sref}"), "detail": "", "duration": "0ms" }),
                            );
                        };
                        if !skills::is_ref_in_list(&assigned_mcps, &found, sref) {
                            return (
                                json!({ "ok": false, "blocked": true, "error": format!("MCP server '{sref}' is not assigned to this agent by the main agent.") }),
                                json!({ "id": format!("step-{}", uuid::Uuid::new_v4().simple()), "kind": "tool", "label": format!("Blocked MCP: {sref}"), "detail": "Not assigned", "duration": "0ms" }),
                            );
                        }
                        self.execute_harness_tool(tool_name, args, exec_chat_id, groupie_id, workspace_path, permission_level, false, false).await
                    }
                    "call_mcp_tool" => {
                        let sref = args.get("server").or_else(|| args.get("server_id")).and_then(|v| v.as_str()).unwrap_or("").trim();
                        let Some(found) = skills::resolve_mcp_server(&self.db, sref) else {
                            return (
                                json!({ "ok": false, "error": format!("MCP server '{sref}' not found.") }),
                                json!({ "id": format!("step-{}", uuid::Uuid::new_v4().simple()), "kind": "tool", "label": format!("MCP missing: {sref}"), "detail": "", "duration": "0ms" }),
                            );
                        };
                        if !skills::is_ref_in_list(&assigned_mcps, &found, sref) {
                            return (
                                json!({ "ok": false, "blocked": true, "error": format!("MCP server '{sref}' is not assigned to this agent by the main agent.") }),
                                json!({ "id": format!("step-{}", uuid::Uuid::new_v4().simple()), "kind": "tool", "label": format!("Blocked MCP: {sref}"), "detail": "Not assigned", "duration": "0ms" }),
                            );
                        }
                        self.execute_harness_tool(tool_name, args, exec_chat_id, groupie_id, workspace_path, permission_level, false, false).await
                    }
                    _ => unreachable!(),
                }
            }
            _ => {
                self.execute_harness_tool(
                    tool_name,
                    args,
                    exec_chat_id,
                    groupie_id,
                    workspace_path,
                    permission_level,
                    is_ma_agent && browser_enabled,
                    false,
                )
                .await
            }
        };
        let post_notes = hooks::run_post_tool_use(
            &self.db,
            &self.events_tx,
            exec_chat_id,
            Some(agent_id),
            tool_name,
            args,
            &res,
            hook_started.elapsed().as_millis() as u64,
            workspace_path,
        )
        .await;
        if !post_notes.is_empty() {
            let note_vals: Vec<Value> = post_notes
                .iter()
                .map(|n| json!({ "hook": n.hook, "ok": n.ok, "message": n.message }))
                .collect();
            if let Some(obj) = res.as_object_mut() {
                obj.insert("_hookNotes".into(), json!(note_vals));
            }
            if let Some(so) = step.as_object_mut() {
                let summary: String = post_notes
                    .iter()
                    .map(|n| format!("[hook:{}] {}", n.hook, n.message))
                    .collect::<Vec<_>>()
                    .join(" · ");
                let prev = so.get("detail").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let combined = if prev.is_empty() { summary } else { format!("{prev} · {summary}") };
                so.insert("detail".into(), json!(combined.chars().take(400).collect::<String>()));
            }
        }
        if let Some(sync_kind) = step.get("sync").and_then(|v| v.as_str()) {
            let _ = self.events_tx.send(json!({
                "type": "work_sync",
                "sync": sync_kind
            }));
        }
        let res = crate::tool_cache::maybe_offload_tool_result(&self.db.data_dir, tool_name, res);
        (res, step)
    }

}
