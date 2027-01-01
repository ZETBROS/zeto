use super::*;

impl LlmService {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn execute_harness_tool(
        &self,
        name: &str,
        args: &Value,
        chat_id: &str,
        groupie_id: Option<&str>,
        workspace_path: Option<&str>,
        permission_level: &str,
        browser_enabled: bool,
        computer_enabled: bool,
    ) -> (Value, Value) {
        let started = Instant::now();
        let step_id = format!("step-{}", uuid::Uuid::new_v4().simple());
        let perm = crate::permissions::PermissionLevel::parse(permission_level);
        let default_ws = crate::db::default_home_dir();
        let ws_effective = workspace_path
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_ws.as_str());

        let is_org_chat = self
            .db
            .get_chat(chat_id)
            .ok()
            .flatten()
            .map(|c| crate::server::org_governance::is_org_chat_record(&c))
            .unwrap_or(false);
        if is_org_chat && tools_policy::is_org_chat_blocked_tool(name) {
            let reason = format!("Tool '{name}' is not available inside My Org.");
            return (
                json!({ "ok": false, "blocked": true, "error": reason }),
                json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Blocked in My Org: {name}"),
                    "detail": reason,
                    "duration": "0ms"
                }),
            );
        }

        if is_org_chat
            && matches!(
                name,
                "list_files"
                    | "glob_files"
                    | "read_file"
                    | "grep_search"
                    | "write_file"
                    | "edit_file"
                    | "delete_file"
                    | "apply_patch"
                    | "create_document"
                    | "find_symbols"
                    | "goto_definition"
                    | "find_references"
                    | "lsp_diagnostics"
            )
        {
            let is_write = matches!(
                name,
                "write_file" | "edit_file" | "delete_file" | "apply_patch" | "create_document"
            );
            let rel = args
                .get("path")
                .or_else(|| args.get("file_path"))
                .or_else(|| args.get("filePath"))
                .or_else(|| args.get("dir"))
                .or_else(|| args.get("output_path"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let target_path = resolve_ws_path(workspace_path, rel);
            if let Err(reason) =
                crate::server::org_workspace::check_org_fs_access(&self.db, chat_id, &target_path, is_write)
            {
                return (
                    json!({ "ok": false, "blocked": true, "error": reason }),
                    json!({
                        "id": step_id,
                        "kind": "tool",
                        "label": format!("Blocked folder access: {name}"),
                        "detail": reason,
                        "duration": "0ms"
                    }),
                );
            }
        }

        if let Err(reason) = crate::permissions::check_tool(name, perm) {
            let result = json!({
                "ok": false,
                "blocked": true,
                "permissionLevel": perm.as_str(),
                "error": reason
            });
            let step = json!({
                "id": step_id,
                "kind": "tool",
                "label": format!("Blocked: {name}"),
                "detail": reason,
                "duration": "0ms"
            });
            return (result, step);
        }

        if name.starts_with("browser_") && !self.browser.is_agent_control_enabled() {
            let result = json!({
                "ok": false,
                "userTookControl": true,
                "error": "The user took manual control of the browser. Pause all browser actions immediately and wait for the user's next instruction."
            });
            let step = json!({
                "id": step_id,
                "kind": "browser",
                "label": "User took browser control",
                "detail": "Browser actions paused",
                "duration": "0ms"
            });
            return (result, step);
        }
        match name {
            "list_files"
            | "glob_files"
            | "read_file"
            | "write_file"
            | "edit_file"
            | "delete_file"
            | "grep_search"
            | "run_powershell"
            | "create_document"
            | "read_screen_elements"
            | "list_windows"
            | "capture_desktop_screenshot"
            | "computer_action"
            | "web_search" => {
                self.execute_fs_and_system_tool(
                    name,
                    args,
                    workspace_path,
                    ws_effective,
                    perm,
                    permission_level,
                    browser_enabled,
                    computer_enabled,
                    &step_id,
                    started,
                )
                .await
            }
            "apply_patch"
            | "find_symbols"
            | "goto_definition"
            | "find_references"
            | "lsp_diagnostics"
            | "git_checkpoint"
            | "git_list_checkpoints"
            | "git_rewind"
            | "pty_start"
            | "pty_write"
            | "pty_read"
            | "pty_list"
            | "pty_close" => {
                self.execute_coding_and_pty_tool(
                    name,
                    args,
                    workspace_path,
                    ws_effective,
                    perm,
                    &step_id,
                    started,
                )
                .await
            }
            "list_skills"
            | "create_skill_from_file"
            | "create_skill"
            | "use_skill"
            | "delete_skill"
            | "list_mcp_servers"
            | "list_mcp_tools"
            | "create_mcp_server"
            | "delete_mcp_server"
            | "call_mcp_tool"
            | "browser_fetch"
            | "session_search"
            | "get_session_messages"
            | "toolbox"
            | "render_preview" => {
                self.execute_skills_mcp_and_meta_tool(
                    name,
                    args,
                    chat_id,
                    groupie_id,
                    workspace_path,
                    permission_level,
                    browser_enabled,
                    computer_enabled,
                    &step_id,
                    started,
                )
                .await
            }
            "browser_screenshot"
            | "browser_navigate"
            | "browser_read"
            | "browser_snapshot"
            | "browser_network"
            | "browser_select"
            | "browser_drag"
            | "browser_wait"
            | "browser_click"
            | "browser_type"
            | "browser_close" => {
                self.execute_browser_tool(name, args, browser_enabled, &step_id, started)
                    .await
            }
            "set_chat_mode"
            | "list_work_items"
            | "create_goal"
            | "update_goal"
            | "delete_goal"
            | "create_plan"
            | "update_plan"
            | "delete_plan"
            | "create_task"
            | "update_task"
            | "delete_task"
            | "schedule_timer"
            | "create_schedule"
            | "update_schedule"
            | "delete_schedule"
            | "list_workflows"
            | "get_workflow"
            | "create_workflow"
            | "update_workflow"
            | "delete_workflow"
            | "run_workflow"
            | "list_credentials" => {
                self.execute_planning_and_workflow_tool(
                    name,
                    args,
                    chat_id,
                    groupie_id,
                    &step_id,
                    started,
                )
                .await
            }
            "org_get_status" | "org_get_finance" | "org_record_finance" | "org_request_employee" | "org_review_employee_request" | "org_propose_action" | "org_delegate_plugin_mcp" | "org_assign_task" | "org_list_tasks" | "org_update_task" => {
                self.execute_org_tool(name, args, chat_id, &step_id, started)
                    .await
            }
            "save_memory"
            | "update_memory"
            | "list_memories"
            | "search_memories"
            | "delete_memory"
            | "memory_list_pending"
            | "memory_promote_or_merge"
            | "memory_split_skill"
            | "memory_compact" => {
                self.execute_memory_tool(name, args, chat_id, &step_id, started)
                    .await
            }
            _ => {
                let result = json!({ "ok": false, "error": format!("Unknown tool: {name}") });
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Unknown tool: {name}"),
                    "detail": "",
                    "duration": "0ms"
                });
                (result, step)
            }
        }
    }

}
