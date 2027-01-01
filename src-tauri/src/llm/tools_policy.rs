use serde_json::{json, Value};

pub(super) fn is_assistant_tool_allowed(tool_name: &str) -> bool {
    matches!(
        tool_name,
        "list_available_models"
            | "spawn_sub_agent"
            | "get_sub_agent_status"
            | "ask_agent"
            | "list_agents"
            | "stop_sub_agent"
            | "delete_agent_chat"
            | "read_head_state"
            | "update_head_state"
            | "set_assistant_voice"
            | "start_voice_call"
            | "end_voice_call"
            | "ask_user"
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
            | "list_credentials"
            | "web_search"
            | "list_skills"
            | "create_skill_from_file"
            | "create_skill"
            | "use_skill"
            | "delete_skill"
            | "list_mcp_servers"
            | "list_mcp_tools"
            | "create_mcp_server"
            | "delete_mcp_server"
            | "call_mcp_tool"
            | "set_chat_mode"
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
            | "org_get_status"
            | "org_get_finance"
            | "org_record_finance"
            | "org_request_employee"
            | "org_review_employee_request"
            | "org_propose_action"
            | "org_delegate_plugin_mcp"
            | "save_memory"
            | "update_memory"
            | "list_memories"
            | "search_memories"
            | "delete_memory"
            | "memory_list_pending"
            | "memory_promote_or_merge"
            | "memory_split_skill"
            | "memory_compact"
            | "session_search"
            | "get_session_messages"
            | "toolbox"
            | "call_tool"
    )
}


pub(super) fn is_computer_control_tool(tool_name: &str) -> bool {
    matches!(
        tool_name,
        "computer_action" | "list_windows" | "capture_desktop_screenshot" | "read_screen_elements"
    ) || tool_name.starts_with("computer_")
        || tool_name.starts_with("desktop_")
        || tool_name.starts_with("screen_")
        || tool_name.starts_with("window_")
        || tool_name.starts_with("mouse_")
        || tool_name.starts_with("keyboard_")
}

pub(super) fn is_agent_creation_tool(tool_name: &str) -> bool {
    matches!(
        tool_name,
        "list_available_models"
            | "spawn_sub_agent"
            | "stop_sub_agent"
            | "get_sub_agent_status"
            | "delete_agent_chat"
    )
}

/// Blocks normal-chat sub-agent, desktop control, memory, head-state, voice, inline preview,
/// and `ask_user` tools inside My Org chats while keeping `list_available_models` accessible
/// for Manager hire reports (`org_request_employee`) and CEO proposals (`org_propose_action`).
pub(super) fn is_org_chat_blocked_tool(tool_name: &str) -> bool {
    is_computer_control_tool(tool_name)
        || is_memory_tool(tool_name)
        || matches!(
            tool_name,
            "spawn_sub_agent"
                | "stop_sub_agent"
                | "get_sub_agent_status"
                | "delete_agent_chat"
                | "list_agents"
                | "ask_agent"
                | "run_powershell"
                | "pty_start"
                | "pty_write"
                | "pty_read"
                | "pty_list"
                | "pty_close"
                | "read_head_state"
                | "update_head_state"
                | "set_assistant_voice"
                | "start_voice_call"
                | "end_voice_call"
                | "ask_user"
                | "render_preview"
        )
}

pub(super) fn is_browser_tool(tool_name: &str) -> bool {
    matches!(
        tool_name,
        "browser_navigate"
            | "browser_read"
            | "browser_snapshot"
            | "browser_network"
            | "browser_click"
            | "browser_type"
            | "browser_select"
            | "browser_drag"
            | "browser_wait"
            | "browser_fetch"
            | "browser_screenshot"
            | "browser_close"
    )
}

pub(super) fn is_sub_agent_tool_allowed(tool_name: &str, allow_tools: bool, can_write: bool) -> bool {
    match tool_name {
        "list_agents" | "ask_agent" | "web_search" | "list_skills" | "use_skill"
        | "list_mcp_servers" | "list_mcp_tools" | "call_mcp_tool"
        | "org_get_finance" | "org_record_finance" => true,
        "list_files" | "glob_files" | "read_file" | "grep_search" | "run_powershell"
        | "find_symbols" | "goto_definition" | "find_references" | "lsp_diagnostics"
        | "git_list_checkpoints" | "pty_list" | "pty_read" => allow_tools,
        "write_file" | "edit_file" | "delete_file" | "apply_patch" | "git_checkpoint" | "git_rewind"
        | "pty_start" | "pty_write" | "pty_close" => allow_tools && can_write,
        _ => false,
    }
}

/// Allowlist for autonomous agents created by the Main Assistant (PA).
/// Unlike regular chat sub-agents, MA-produced agents may use browser, timers/schedules/planning,
/// create_document, and background runs, while still blocking computer control, agent creation,
/// memory/head-state, and direct ask_user (and ask_agent is restricted strictly to `main`).
pub(super) fn is_ma_agent_tool_allowed(
    tool_name: &str,
    allow_tools: bool,
    can_write: bool,
    browser_enabled: bool,
) -> bool {
    if is_computer_control_tool(tool_name)
        || is_agent_creation_tool(tool_name)
        || is_memory_tool(tool_name)
        || matches!(tool_name, "read_head_state" | "update_head_state" | "set_assistant_voice" | "start_voice_call" | "end_voice_call" | "ask_user")
    {
        return false;
    }
    if is_browser_tool(tool_name) {
        return allow_tools && browser_enabled;
    }
    match tool_name {
        "list_agents" | "ask_agent" | "web_search" | "list_skills" | "use_skill"
        | "list_mcp_servers" | "list_mcp_tools" | "call_mcp_tool" => true,
        "list_files"
        | "glob_files"
        | "read_file"
        | "grep_search"
        | "run_powershell"
        | "find_symbols"
        | "goto_definition"
        | "find_references"
        | "lsp_diagnostics"
        | "git_list_checkpoints"
        | "pty_list"
        | "pty_read"
        | "create_document"
        | "start_background_run"
        | "get_background_run"
        | "stop_background_run" => allow_tools,
        "write_file" | "edit_file" | "delete_file" | "apply_patch" | "git_checkpoint" | "git_rewind"
        | "pty_start" | "pty_write" | "pty_close" => allow_tools && can_write,
        "schedule_timer"
        | "create_schedule"
        | "update_schedule"
        | "delete_schedule"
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
        | "org_get_status"
        | "org_get_finance"
        | "org_record_finance"
        | "org_request_employee"
        | "org_review_employee_request"
        | "org_propose_action"
        | "org_delegate_plugin_mcp"
        | "set_chat_mode" => true,
        _ => false,
    }
}

/// Allowlist check when the user chats directly inside an MA-produced `agent-...` chat.
pub(super) fn is_agent_chat_tool_allowed(tool_name: &str) -> bool {
    !(is_computer_control_tool(tool_name)
        || is_agent_creation_tool(tool_name)
        || is_memory_tool(tool_name)
        || matches!(
            tool_name,
            "ask_agent" | "list_agents" | "read_head_state" | "update_head_state" | "set_assistant_voice" | "start_voice_call" | "end_voice_call" | "session_search" | "get_session_messages"
        ))
}


pub(super) fn is_memory_tool(name: &str) -> bool {
    matches!(
        name,
        "save_memory"
            | "update_memory"
            | "list_memories"
            | "search_memories"
            | "delete_memory"
            | "memory_list_pending"
            | "memory_promote_or_merge"
            | "memory_split_skill"
            | "memory_compact"
    )
}

pub(super) fn is_chat_in_plan_mode(db: &crate::db::ZetoDb, chat_id: &str) -> bool {
    if chat_id == "head-assistant" {
        db.get_assistant()
            .ok()
            .and_then(|a| a.get("mode").and_then(|v| v.as_str()).map(|s| s.eq_ignore_ascii_case("plan")))
            .unwrap_or(false)
    } else {
        db.get_chat(chat_id)
            .ok()
            .flatten()
            .and_then(|c| c.get("mode").and_then(|v| v.as_str()).map(|s| s.eq_ignore_ascii_case("plan")))
            .unwrap_or(false)
    }
}

pub(super) fn is_blocked_in_plan_mode(tool_name: &str) -> bool {
    matches!(
        tool_name,
        "write_file"
            | "edit_file"
            | "delete_file"
            | "apply_patch"
            | "run_powershell"
            | "start_background_run"
            | "git_checkpoint"
            | "git_rewind"
            | "pty_start"
            | "pty_write"
            | "pty_close"
            | "computer_action"
            | "create_document"
            | "set_chat_mode"
            | "spawn_sub_agent"
            | "create_workflow"
            | "update_workflow"
            | "delete_workflow"
            | "run_workflow"
            | "create_schedule"
            | "update_schedule"
            | "delete_schedule"
            | "schedule_timer"
            | "create_skill"
            | "create_skill_from_file"
            | "delete_skill"
            | "create_mcp_server"
            | "delete_mcp_server"
            | "call_mcp_tool"
            | "org_record_finance"
            | "org_assign_task"
            | "org_update_task"
            | "browser_click"
            | "browser_type"
            | "browser_select"
            | "browser_drag"
            | "web_search"
            | "browser_fetch"
    )
}


pub(super) fn tool_category(name: &str) -> &'static str {
    match name {
        "browser_navigate" | "browser_read" | "browser_snapshot" | "browser_network"
        | "browser_click" | "browser_type" | "browser_select" | "browser_drag"
        | "browser_wait" | "browser_fetch" | "browser_screenshot" | "browser_close" => "browser",
        "list_windows" | "read_screen_elements" | "capture_desktop_screenshot"
        | "computer_action" => "desktop",
        "create_goal" | "update_goal" | "delete_goal" | "create_plan" | "update_plan"
        | "delete_plan" | "create_task" | "update_task" | "delete_task" | "list_work_items"
        | "schedule_timer"
        | "create_schedule" | "update_schedule" | "delete_schedule"
        | "start_background_run" | "get_background_run" | "stop_background_run" => "planning",
        "org_get_status" | "org_get_finance" | "org_record_finance" | "org_request_employee" | "org_review_employee_request" | "org_propose_action" | "org_delegate_plugin_mcp" | "org_assign_task" | "org_list_tasks" | "org_update_task" => "org",
        "session_search" | "get_session_messages" => "sessions",
        "list_memories" | "delete_memory" => "memory",
        "set_assistant_voice" => "assistant",
        "list_workflows" | "get_workflow" | "create_workflow" | "update_workflow"
        | "delete_workflow" | "run_workflow" | "list_credentials" => "automations",
        "list_skills" | "create_skill_from_file" | "create_skill" | "use_skill"
        | "delete_skill" | "list_mcp_servers" | "list_mcp_tools" | "create_mcp_server"
        | "delete_mcp_server" | "call_mcp_tool" => "skills_mcp",
        "list_available_models" | "list_agents" | "spawn_sub_agent" | "ask_agent"
        | "get_sub_agent_status" | "stop_sub_agent" | "delete_agent_chat" => "sub_agents",
        "memory_list_pending" | "memory_promote_or_merge" | "memory_split_skill"
        | "memory_compact" => "skill_memory",
        "render_preview" | "create_document" => "visuals_docs",
        "apply_patch"
        | "find_symbols"
        | "goto_definition"
        | "find_references"
        | "lsp_diagnostics"
        | "git_checkpoint"
        | "git_list_checkpoints"
        | "git_rewind" => "coding",
        "pty_start" | "pty_write" | "pty_read" | "pty_list" | "pty_close" => "terminal",
        "set_chat_mode" => "chat_settings",
        _ => "core",
    }
}

/// Decides which tools stay directly attached at top level vs. nested inside `toolbox`.
/// Top-level list is frozen for the entire chat so the LLM prefix cache never busts mid-session.
pub(super) fn is_primary_tool(name: &str, is_assistant: bool, allow_memory_tools: bool) -> bool {
    if matches!(name, "toolbox" | "call_tool" | "web_search" | "ask_user") {
        return true;
    }
    if is_assistant {
        return matches!(
            name,
            "list_available_models"
                | "list_agents"
                | "spawn_sub_agent"
                | "ask_agent"
                | "get_sub_agent_status"
                | "stop_sub_agent"
                | "read_head_state"
                | "update_head_state"
                | "start_voice_call"
                | "end_voice_call"
                | "search_memories"
                | "save_memory"
                | "update_memory"
        );
    }
    if !allow_memory_tools {
        // Spawned agent chats: lean worker core only
        return matches!(
            name,
            "list_files"
                | "glob_files"
                | "read_file"
                | "write_file"
                | "edit_file"
                | "delete_file"
                | "grep_search"
                | "run_powershell"
                | "use_skill"
        );
    }
    // Regular user chats: lean everyday coding/research/memory tools
    matches!(
        name,
        "list_files"
            | "glob_files"
            | "read_file"
            | "write_file"
            | "edit_file"
            | "delete_file"
            | "grep_search"
            | "run_powershell"
            | "use_skill"
            | "search_memories"
            | "save_memory"
            | "update_memory"
    )
}


pub(super) fn short_desc(desc: &str) -> String {
    let trimmed = desc.trim();
    let first_line = trimmed.split('\n').next().unwrap_or(trimmed).trim();
    // Split strictly on real sentence boundaries (". " followed by an uppercase letter)
    // so abbreviations like "e.g." and filenames like "SKILL.md" are never clipped.
    let bytes = first_line.as_bytes();
    let mut sentence_end = first_line.len();
    for i in 0..bytes.len().saturating_sub(2) {
        if bytes[i] == b'.' && bytes[i + 1] == b' ' && bytes[i + 2].is_ascii_uppercase() {
            let prefix_low = first_line[..i].to_ascii_lowercase();
            let is_abbrev = prefix_low.ends_with("e.g")
                || prefix_low.ends_with("i.e")
                || prefix_low.ends_with("etc")
                || prefix_low.ends_with("vs");
            if !is_abbrev {
                sentence_end = i;
                break;
            }
        }
    }
    let candidate = first_line[..sentence_end].trim();
    if candidate.chars().count() > 96 {
        let mut s: String = candidate.chars().take(95).collect();
        if let Some(sp) = s.rfind(' ') {
            if sp > 60 {
                s.truncate(sp);
            }
        }
        s.push('…');
        s
    } else {
        candidate.to_string()
    }
}

pub(super) fn apply_memory_episodic_policy(
    name: &str,
    desc: &str,
    params: &mut Value,
    allow_episodic: bool,
) -> String {
    if allow_episodic {
        return desc.to_string();
    }
    match name {
        "save_memory" => {
            if let Some(props) = params.get_mut("properties").and_then(|v| v.as_object_mut()) {
                if let Some(title_obj) = props.get_mut("title").and_then(|v| v.as_object_mut()) {
                    title_obj.insert("description".into(), json!("Short 2-5 word title."));
                }
                if let Some(tier_obj) = props.get_mut("tier").and_then(|v| v.as_object_mut()) {
                    tier_obj.insert("enum".into(), json!(["user_profile", "preference"]));
                    tier_obj.insert(
                        "description".into(),
                        json!("'user_profile' (identity/background/devices/skills) or 'preference' (style/stack/rules/likes/dislikes)."),
                    );
                }
            }
            desc.to_string()
        }
        "update_memory" => {
            if let Some(tier_obj) = params
                .pointer_mut("/properties/tier")
                .and_then(|v| v.as_object_mut())
            {
                tier_obj.insert("enum".into(), json!(["user_profile", "preference"]));
            }
            desc.to_string()
        }
        "search_memories" => {
            if let Some(tier_obj) = params
                .pointer_mut("/properties/tier")
                .and_then(|v| v.as_object_mut())
            {
                tier_obj.insert(
                    "description".into(),
                    json!("Optional tier filter: user_profile or preference."),
                );
            }
            "Retrieve on-demand personal facts, unpinned profile details, or saved preferences matching a query. Use when the topic actually comes up.".to_string()
        }
        _ => desc.to_string(),
    }
}

