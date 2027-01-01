use crate::db::ZetoDb;
use crate::skills;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashSet;

pub(super) fn has_iso_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() < 10 {
        return false;
    }
    for i in 0..=bytes.len() - 10 {
        if bytes[i].is_ascii_digit()
            && bytes[i + 1].is_ascii_digit()
            && bytes[i + 2].is_ascii_digit()
            && bytes[i + 3].is_ascii_digit()
            && bytes[i + 4] == b'-'
            && bytes[i + 5].is_ascii_digit()
            && bytes[i + 6].is_ascii_digit()
            && bytes[i + 7] == b'-'
            && bytes[i + 8].is_ascii_digit()
            && bytes[i + 9].is_ascii_digit()
        {
            return true;
        }
    }
    false
}

pub(crate) fn stamp_episodic_if_needed(tier: &str, content: &str) -> String {
    let trimmed = content.trim();
    if ZetoDb::normalize_memory_tier(tier) == "episodic" && !trimmed.is_empty() && !has_iso_date(trimmed) {
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M");
        format!("[{stamp}] {trimmed}")
    } else {
        trimmed.to_string()
    }
}

pub(super) fn permission_rank(level: crate::permissions::PermissionLevel) -> u8 {
    match level {
        crate::permissions::PermissionLevel::Sandbox => 0,
        crate::permissions::PermissionLevel::Standard => 1,
        crate::permissions::PermissionLevel::Full => 2,
    }
}

const AGENT_EMOJI_POOL: &[&str] = &[
    "🦊", "🦉", "🐝", "🐬", "🐙", "🦋", "🐢", "🦅", "🐼", "🦁", "🐧", "🦩",
    "🌟", "⚡", "🔥", "🌈", "🍀", "🌻", "💎", "🔮", "🧩", "🧭", "🎯", "🚀",
    "🛸", "⚓", "🔑", "💡", "🎈", "🎲", "🏆", "🎸", "📸", "🔭", "⚗️", "🧲",
    "🪁", "🪐", "🏔️", "🌊", "🌵", "🍄", "🍉", "☕", "🍵", "🧸", "🎀", "🪄",
];

const AGENT_EMOJI_KEYWORDS: &[(&[&str], &[&str])] = &[
    (&["gmail", "mail", "email", "inbox", "outlook", "newsletter"], &["📧", "✉️", "📬", "📩", "📮"]),
    (&["drive", "cloud", "storage", "dropbox", "onedrive", "folder", "files"], &["📁", "☁️", "🗂️", "🗄️", "📂"]),
    (&["calendar", "schedule", "meeting", "event", "reminder", "timer", "alarm"], &["📅", "🗓️", "⏰", "⏳", "⌚"]),
    (&["code", "coding", "dev", "developer", "rust", "typescript", "python", "repo", "git", "github", "engineer", "build", "debug", "bug"], &["💻", "🛠️", "⚙️", "🐛", "🧪", "🔧"]),
    (&["audit", "critic", "review", "security", "test", "qa", "verify", "check"], &["🔍", "🛡️", "🧐", "✅", "🔎"]),
    (&["research", "search", "web", "browser", "browse", "news", "internet", "scrape"], &["🔎", "🌐", "🧭", "📰", "📚"]),
    (&["write", "writer", "doc", "docs", "note", "notes", "notion", "blog", "essay", "draft", "copy", "story", "editor"], &["✍️", "📝", "📄", "📖", "🗒️"]),
    (&["data", "dataset", "csv", "sql", "database", "sheet", "sheets", "excel", "analytics", "chart", "stats"], &["📊", "📈", "🗃️", "📉", "🧮"]),
    (&["finance", "budget", "money", "tax", "invoice", "bank", "expense", "stock", "crypto", "trading"], &["💰", "💳", "💹", "🧾", "🏦"]),
    (&["math", "physics", "science", "chemistry", "bio", "quiz", "study", "tutor", "teacher", "learn", "school", "language"], &["🎓", "🔬", "🧠", "📐", "📚"]),
    (&["design", "ui", "ux", "art", "image", "photo", "video", "youtube", "media", "creative", "music", "audio"], &["🎨", "✨", "🎬", "🎵", "🖼️"]),
    (&["travel", "flight", "hotel", "trip", "vacation", "map", "route", "commute"], &["✈️", "🗺️", "🧳", "🚆", "🌍"]),
    (&["shop", "shopping", "order", "buy", "price", "amazon", "cart", "deal", "package", "delivery"], &["🛒", "📦", "🏷️", "🛍️", "🚚"]),
    (&["health", "fitness", "workout", "gym", "doctor", "sleep", "food", "cook", "recipe", "meal", "diet"], &["🏃", "🥗", "🍳", "💪", "🩺"]),
    (&["slack", "chat", "message", "discord", "whatsapp", "telegram", "social", "twitter", "linkedin", "support", "contact"], &["💬", "📣", "🤝", "📞", "🗣️"]),
    (&["task", "tasks", "todo", "plan", "planner", "project", "goal", "ops", "workflow", "automation"], &["📋", "🎯", "📌", "🚀", "⚡"]),
    (&["legal", "law", "contract", "policy", "compliance"], &["⚖️", "📜", "🏛️"]),
];

pub(super) fn normalize_emoji_key(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|&c| c != '\u{FE0F}' && c != '\u{FE0E}')
        .collect()
}

fn sanitize_requested_emoji(raw: &str) -> Option<String> {
    let token = raw.split_whitespace().next()?.trim();
    if token.is_empty() || token.len() > 28 {
        return None;
    }
    // Strip wrapping punctuation/quotes/backticks if a model emitted `📧`
    let cleaned = token.trim_matches(|c: char| matches!(c, '`' | '\'' | '"' | '[' | ']' | '(' | ')' | ',' | '.'));
    if cleaned.is_empty() {
        return None;
    }
    let has_emoji_scalar = cleaned.chars().any(|c| {
        let u = c as u32;
        (0x2300..=0x27BF).contains(&u)
            || (0x2B00..=0x2BFF).contains(&u)
            || (0x1F000..=0x1FAFF).contains(&u)
            || matches!(u, 0x00A9 | 0x00AE | 0x203C | 0x2049 | 0x2122 | 0x2139 | 0x3030 | 0x303D | 0x3297 | 0x3299)
    });
    if !has_emoji_scalar || cleaned.chars().any(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(cleaned.to_string())
}

pub(super) fn pick_unique_agent_emoji(
    requested: &str,
    name: &str,
    role: &str,
    purpose: &str,
    used_emojis: &[String],
) -> String {
    let used: HashSet<String> = used_emojis
        .iter()
        .map(|e| normalize_emoji_key(e))
        .filter(|e| !e.is_empty())
        .collect();
    let is_free = |cand: &str| {
        let k = normalize_emoji_key(cand);
        !k.is_empty() && !used.contains(&k)
    };
    if let Some(req) = sanitize_requested_emoji(requested) {
        if is_free(&req) {
            return req;
        }
    }
    let hay = format!("{name} {role} {purpose}").to_lowercase();
    for (kws, cands) in AGENT_EMOJI_KEYWORDS {
        if kws.iter().any(|kw| hay.contains(kw)) {
            for cand in *cands {
                if is_free(cand) {
                    return (*cand).to_string();
                }
            }
        }
    }
    for cand in AGENT_EMOJI_POOL {
        if is_free(cand) {
            return (*cand).to_string();
        }
    }
    "🤖".to_string()
}

pub(super) fn generate_sub_agent_id(requested_name: &str, role: &str, existing_ids: &[String]) -> String {
    let raw = if !requested_name.trim().is_empty() {
        requested_name.trim()
    } else if !role.trim().is_empty() {
        role.trim()
    } else {
        "Worker Agent"
    };
    let cleaned: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(40)
        .collect();
    let base = if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("main") {
        "Worker Agent".to_string()
    } else {
        cleaned
    };
    if !existing_ids.iter().any(|e| e.eq_ignore_ascii_case(&base)) {
        return base;
    }
    for n in 2..=99 {
        let candidate = format!("{base} {n}");
        if !existing_ids.iter().any(|e| e.eq_ignore_ascii_case(&candidate)) {
            return candidate;
        }
    }
    format!("{base}-{}", &uuid::Uuid::new_v4().simple().to_string()[..4])
}

pub(super) fn sub_agent_permission_summary(level: crate::permissions::PermissionLevel) -> &'static str {
    match level {
        crate::permissions::PermissionLevel::Sandbox => {
            "Permission: Sandbox — read files inside the workspace and run read-only PowerShell commands."
        }
        crate::permissions::PermissionLevel::Standard => {
            "Permission: Standard — read and write files inside the workspace and run workspace PowerShell commands."
        }
        crate::permissions::PermissionLevel::Full => {
            "Permission: Full — read and write files and run PowerShell commands with full system access."
        }
    }
}

pub(super) const FAST_TIER_TOKENS: &[&str] = &[
    "nano",
    "mini",
    "lite",
    "small",
    "fast",
];

pub(super) fn activity_for_tool(name: &str, args: &Value) -> Value {
    if name == "call_tool" {
        if let Some(inner_name) = args.get("name").or_else(|| args.get("tool")).and_then(|v| v.as_str()) {
            let inner_args = args
                .get("args")
                .or_else(|| args.get("arguments"))
                .filter(|v| v.is_object())
                .unwrap_or(args);
            return activity_for_tool(inner_name.trim(), inner_args);
        }
    }
    match name {
        "run_powershell" => {
            let cmd = args.get("command").and_then(|v| v.as_str()).unwrap_or("").trim();
            let cwd = args.get("cwd").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty());
            json!({
                "kind": "command",
                "label": "Running a command…",
                "command": cmd,
                "cwd": cwd
            })
        }
        "write_file" => {
            let p = args.get("path").and_then(|v| v.as_str()).unwrap_or("file");
            json!({ "kind": "edit", "label": format!("Writing {p}…"), "file": p })
        }
        "edit_file" => {
            let p = args.get("path").and_then(|v| v.as_str()).unwrap_or("file");
            json!({ "kind": "edit", "label": format!("Editing {p}…"), "file": p })
        }
        "delete_file" => {
            let p = args.get("path").and_then(|v| v.as_str()).unwrap_or("file");
            json!({ "kind": "edit", "label": format!("Deleting {p}…"), "file": p })
        }
        "grep_search" => {
            let q = args.get("query").and_then(|v| v.as_str()).unwrap_or("").trim();
            json!({ "kind": "tool", "label": format!("Searching for `{}`…", q.chars().take(60).collect::<String>()) })
        }
        "read_file" => {
            let p = args.get("path").and_then(|v| v.as_str()).unwrap_or("file");
            json!({ "kind": "tool", "label": format!("Reading {p}…") })
        }
        "list_files" => {
            let p = args.get("path").and_then(|v| v.as_str()).unwrap_or("workspace");
            json!({ "kind": "tool", "label": format!("Listing files in {p}…") })
        }
        "glob_files" => {
            let pat = args.get("pattern").and_then(|v| v.as_str()).unwrap_or("*");
            json!({ "kind": "tool", "label": format!("Finding files matching `{}`…", pat.chars().take(60).collect::<String>()) })
        }
        "browser_fetch" => {
            json!({ "kind": "browser", "label": "Surfing the web…", "headless": true, "openPanel": false })
        }
        "web_search" => {
            json!({ "kind": "browser", "label": "Surfing the web…", "headless": true, "openPanel": false })
        }
        "browser_navigate" => {
            let u = args.get("url").and_then(|v| v.as_str()).unwrap_or("page");
            let new_tab = args.get("new_tab").and_then(|v| v.as_bool()).unwrap_or(false);
            let headless = args.get("headless").and_then(|v| v.as_bool()).unwrap_or(false);
            json!({
                "kind": "browser",
                "label": "Surfing the web…",
                "url": u,
                "newTab": new_tab,
                "headless": headless,
                "openPanel": !headless
            })
        }
        "browser_open" | "browser_screenshot" => {
            json!({ "kind": "browser", "label": "Surfing the web…", "headless": false, "openPanel": true })
        }
        "browser_click" => {
            json!({
                "kind": "browser",
                "label": "Clicking in browser…",
                "headless": false,
                "openPanel": true,
                "cursor": {
                    "x": args.get("x"),
                    "y": args.get("y"),
                    "selector": args.get("selector"),
                    "text": args.get("text"),
                    "clicking": true
                }
            })
        }
        "browser_type" => {
            json!({
                "kind": "browser",
                "label": "Typing in browser…",
                "headless": false,
                "openPanel": true,
                "cursor": {
                    "selector": args.get("selector"),
                    "clicking": true
                }
            })
        }
        "browser_read" => {
            json!({
                "kind": "browser",
                "label": "Reading browser page…",
                "headless": false,
                "openPanel": true
            })
        }
        "browser_snapshot" => {
            json!({
                "kind": "browser",
                "label": "Capturing accessibility snapshot…",
                "headless": false,
                "openPanel": true
            })
        }
        "browser_network" => {
            json!({
                "kind": "browser",
                "label": "Inspecting network & console…",
                "headless": false,
                "openPanel": true
            })
        }
        "browser_select" => {
            json!({
                "kind": "browser",
                "label": "Selecting dropdown option…",
                "headless": false,
                "openPanel": true
            })
        }
        "browser_drag" => {
            json!({
                "kind": "browser",
                "label": "Dragging in browser…",
                "headless": false,
                "openPanel": true
            })
        }
        "browser_wait" => {
            json!({
                "kind": "browser",
                "label": "Waiting in browser…",
                "headless": false,
                "openPanel": true
            })
        }
        "browser_close" => {
            json!({
                "kind": "browser",
                "label": "Closing browser…",
                "closing": true
            })
        }
        "capture_desktop_screenshot" => json!({ "kind": "tool", "label": "Capturing desktop screenshot…" }),
        "list_windows" => json!({ "kind": "tool", "label": "Listing open desktop windows…" }),
        "read_screen_elements" => json!({ "kind": "tool", "label": "Reading screen elements…" }),
        "computer_action" => {
            let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("action");
            json!({ "kind": "tool", "label": format!("Running desktop action: {act}…") })
        }
        "set_chat_mode" => {
            let m = args.get("mode").and_then(|v| v.as_str()).unwrap_or("task");
            json!({ "kind": "tool", "label": format!("Switching chat mode to {m}…") })
        }
        "list_work_items" => json!({ "kind": "tool", "label": "Checking work items…" }),
        "org_get_status" => json!({ "kind": "tool", "label": "Checking org roster & spend…" }),
        "org_get_finance" => json!({ "kind": "tool", "label": "Checking revenue & spend ledger…" }),
        "org_record_finance" => json!({ "kind": "tool", "label": "Recording finance entry…" }),
        "org_propose_action" => json!({ "kind": "tool", "label": "Submitting org proposal for approval…" }),
        "org_delegate_plugin_mcp" => json!({ "kind": "tool", "label": "Updating org plugin/MCP access…" }),
        "create_goal" => json!({ "kind": "tool", "label": "Creating goal…" }),
        "update_goal" => json!({ "kind": "tool", "label": "Updating goal…" }),
        "create_plan" => json!({ "kind": "tool", "label": "Creating plan…" }),
        "update_plan" => json!({ "kind": "tool", "label": "Updating plan…" }),
        "create_task" => json!({ "kind": "tool", "label": "Creating task…" }),
        "update_task" => json!({ "kind": "tool", "label": "Updating task…" }),
        "start_background_run" => {
            json!({ "kind": "command", "label": "Running in background…" })
        }
        "get_background_run" => json!({ "kind": "command", "label": "Checking background run…" }),
        "stop_background_run" => json!({ "kind": "command", "label": "Stopping background run…" }),
        "schedule_timer" => {
            let t = args
                .get("title")
                .or_else(|| args.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("timer");
            json!({ "kind": "schedule", "label": format!("Setting timer: {t}…") })
        }
        "create_schedule" => json!({ "kind": "schedule", "label": "Adding schedule…" }),
        "update_schedule" => json!({ "kind": "schedule", "label": "Updating schedule…" }),
        "delete_schedule" => json!({ "kind": "schedule", "label": "Deleting schedule…" }),
        "delete_goal" => json!({ "kind": "tool", "label": "Deleting goal…" }),
        "delete_plan" => json!({ "kind": "tool", "label": "Deleting plan…" }),
        "delete_task" => json!({ "kind": "tool", "label": "Deleting task…" }),
        "list_workflows" => json!({ "kind": "schedule", "label": "Listing workflows…" }),
        "get_workflow" => json!({ "kind": "schedule", "label": "Reading workflow flow…" }),
        "create_workflow" => json!({ "kind": "schedule", "label": "Creating workflow…" }),
        "update_workflow" => json!({ "kind": "schedule", "label": "Updating workflow…" }),
        "delete_workflow" => json!({ "kind": "schedule", "label": "Deleting workflow…" }),
        "run_workflow" => json!({ "kind": "schedule", "label": "Running workflow…" }),
        "save_memory" => json!({ "kind": "memory", "label": "Saving memory…" }),
        "update_memory" => json!({ "kind": "memory", "label": "Updating memory…" }),
        "list_memories" => json!({ "kind": "memory", "label": "Reading memories…" }),
        "search_memories" => json!({ "kind": "memory", "label": "Searching memories…" }),
        "delete_memory" => json!({ "kind": "memory", "label": "Removing memory…" }),
        "memory_list_pending" => json!({ "kind": "memory", "label": "Checking pending reflections…" }),
        "memory_promote_or_merge" => json!({ "kind": "memory", "label": "Consolidating skill memory…" }),
        "memory_split_skill" => json!({ "kind": "memory", "label": "Splitting skill memory folder…" }),
        "memory_compact" => json!({ "kind": "memory", "label": "Compacting skill memory…" }),
        "ask_user" => json!({ "kind": "question", "label": "Posting question for you…" }),
        "list_available_models" => json!({ "kind": "subagent", "label": "Checking models…" }),
        "list_agents" => json!({ "kind": "subagent", "label": "Checking agents…" }),
        "spawn_sub_agent" => json!({ "kind": "subagent", "label": "Creating agent…" }),
        "ask_agent" => json!({ "kind": "subagent", "label": "Messaging agent…" }),
        "get_sub_agent_status" => json!({ "kind": "subagent", "label": "Checking agent…" }),
        "stop_sub_agent" => json!({ "kind": "subagent", "label": "Stopping agent…" }),
        "delete_agent_chat" => json!({ "kind": "subagent", "label": "Removing agent…" }),
        "read_head_state" => json!({ "kind": "tool", "label": "Reading state…" }),
        "update_head_state" => json!({ "kind": "tool", "label": "Updating state…" }),
        "set_assistant_voice" => json!({ "kind": "tool", "label": "Switching voice…" }),
        "start_voice_call" => json!({ "kind": "tool", "label": "Starting call…" }),
        "end_voice_call" => json!({ "kind": "tool", "label": "Ending call…" }),
        _ => json!({ "kind": "tool", "label": format!("Running {name}…") }),
    }
}

pub(super) fn push_round_thinking_step(round_thinking: &mut String, executed_steps: &mut Vec<Value>) {
    let trimmed = round_thinking.trim();
    if trimmed.is_empty() { round_thinking.clear(); return; }
    executed_steps.push(json!({ "id": format!("step-thought-{}", uuid::Uuid::new_v4().simple()), "kind": "thought", "label": "Thoughts", "detail": trimmed, "startedAtMs": chrono::Utc::now().timestamp_millis(), "duration": "" }));
    round_thinking.clear();
}

impl super::LlmService {
    pub(super) fn emit_round_note_step(
        &self,
        chat_id: &str,
        tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
        round_text: &str,
        executed_steps: &mut Vec<Value>,
    ) {
        let trimmed = round_text.trim();
        if trimmed.is_empty() {
            return;
        }
        let note_step = json!({
            "id": format!("step-note-{}", uuid::Uuid::new_v4().simple()),
            "kind": "header",
            "inlineNote": true,
            "label": trimmed,
            "detail": "",
            "startedAtMs": chrono::Utc::now().timestamp_millis(),
            "duration": ""
        });
        self.record_active_step(chat_id, &note_step);
        let _ = tx.send(("step".to_string(), note_step.clone()));
        executed_steps.push(note_step);
    }
}

pub(super) fn is_parallel_safe_tool(name: &str, args: &Value) -> bool {
    let effective = if name == "call_tool" {
        args.get("name")
            .or_else(|| args.get("tool"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
    } else {
        name
    };
    matches!(
        effective,
        "list_files"
            | "glob_files"
            | "read_file"
            | "grep_search"
            | "web_search"
            | "browser_fetch"
            | "session_search"
            | "get_session_messages"
            | "list_memories"
            | "search_memories"
            | "list_work_items"
            | "list_goals"
            | "list_plans"
            | "list_tasks"
            | "list_workflows"
            | "get_workflow"
            | "list_skills"
            | "use_skill"
            | "list_mcp_servers"
            | "list_mcp_tools"
            | "list_agents"
            | "list_available_models"
            | "list_windows"
            | "read_screen_elements"
            | "git_status"
            | "git_diff"
            | "git_log"
            | "git_list_checkpoints"
            | "find_symbols"
            | "goto_definition"
            | "find_references"
            | "lsp_diagnostics"
            | "toolbox"
    )
}

pub(super) fn build_anthropic_cached_request(
    model: &str,
    max_tokens: u32,
    stream: bool,
    full_system: &str,
    ant_msgs: &[Value],
    tools_spec: Option<&Value>,
) -> Value {
    let ephemeral = json!({ "type": "ephemeral" });

    // Breakpoint 1: static system prompt block (split before volatile active-agents tail if present).
    let system_blocks = if let Some(pos) = full_system.find(super::prompts::EXISTING_AGENTS_MARKER) {
        let static_part = &full_system[..pos];
        let volatile_part = full_system[pos..].trim_start_matches('\n');
        let mut blocks = Vec::new();
        if !static_part.is_empty() {
            blocks.push(json!({
                "type": "text",
                "text": static_part,
                "cache_control": ephemeral
            }));
        }
        if !volatile_part.is_empty() {
            blocks.push(json!({
                "type": "text",
                "text": volatile_part
            }));
        }
        blocks
    } else if !full_system.is_empty() {
        vec![json!({
            "type": "text",
            "text": full_system,
            "cache_control": ephemeral
        })]
    } else {
        Vec::new()
    };

    // Breakpoint 2: moving conversation-history breakpoint on the last message of the previous turn
    // (or previous tool round), so growing history hits cache on turns 3+ and multi-round tool loops.
    let mut cached_msgs: Vec<Value> = ant_msgs.to_vec();
    if cached_msgs.len() >= 2 {
        let target_idx = cached_msgs.len() - 2;
        if let Some(msg_obj) = cached_msgs[target_idx].as_object_mut() {
            if let Some(text) = msg_obj.get("content").and_then(|v| v.as_str()).map(ToString::to_string) {
                if !text.is_empty() {
                    msg_obj.insert(
                        "content".into(),
                        json!([{
                            "type": "text",
                            "text": text,
                            "cache_control": ephemeral
                        }]),
                    );
                }
            } else if let Some(blocks) = msg_obj.get_mut("content").and_then(|v| v.as_array_mut()) {
                if let Some(last_cacheable) = blocks.iter_mut().rev().find(|b| {
                    b.is_object()
                        && b.get("type").and_then(|t| t.as_str()) != Some("thinking")
                        && b.get("type").and_then(|t| t.as_str()) != Some("redacted_thinking")
                }) {
                    if let Some(bo) = last_cacheable.as_object_mut() {
                        bo.insert("cache_control".into(), ephemeral.clone());
                    }
                }
            }
        }
    }

    let mut req = json!({
        "model": model,
        "max_tokens": max_tokens,
        "stream": stream,
        "messages": cached_msgs
    });
    if let Some(obj) = req.as_object_mut() {
        if !system_blocks.is_empty() {
            obj.insert("system".into(), Value::Array(system_blocks));
        }
        // Breakpoint 3: final tool definition in the sorted tools array.
        if let Some(ts) = tools_spec {
            if let Some(arr) = ts.as_array() {
                if !arr.is_empty() {
                    let mut tools_clone = arr.clone();
                    if let Some(last_tool) = tools_clone.last_mut().and_then(|v| v.as_object_mut()) {
                        last_tool.insert("cache_control".into(), ephemeral);
                    }
                    obj.insert("tools".into(), Value::Array(tools_clone));
                }
            }
        }
    }
    req
}

pub(super) fn read_tool_screenshot_b64(tool_name: &str, tool_res: &Value) -> Option<String> {
    let effective_name = tool_res
        .get("_calledTool")
        .and_then(|v| v.as_str())
        .unwrap_or(tool_name);
    if !matches!(
        effective_name,
        "capture_desktop_screenshot" | "browser_screenshot" | "render_preview" | "browser_navigate" | "browser_click"
    ) {
        return None;
    }
    if !tool_res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        return None;
    }
    let fp = tool_res.get("filePath").and_then(|v| v.as_str())?;
    let bytes = std::fs::read(fp).ok()?;
    if bytes.is_empty() || bytes.len() > 6 * 1024 * 1024 {
        return None;
    }
    Some(base64::engine::general_purpose::STANDARD.encode(&bytes))
}

pub(super) const VISION_NOT_SUPPORTED_CODE: &str = "VISION_NOT_SUPPORTED";

pub(super) fn format_vision_not_supported(model_id: &str) -> String {
    format!(
        "{VISION_NOT_SUPPORTED_CODE}: Model '{model_id}' does not support image/vision inputs. Switch to a multimodal model with vision support or remove the attached image(s)."
    )
}

pub(super) fn classify_vision_error(
    model_id: &str,
    status: u16,
    raw_msg: &str,
    had_images: bool,
) -> Option<String> {
    if !had_images || !matches!(status, 400 | 415 | 422) {
        return None;
    }
    let lo = raw_msg.to_ascii_lowercase();
    const PATTERNS: &[&str] = &[
        "does not support image",
        "doesn't support image",
        "not support image",
        "not support vision",
        "does not support vision",
        "image input is not supported",
        "images are not supported",
        "image_url is only supported",
        "image_url",
        "multimodal is not supported",
        "does not support multimodal",
        "no image support",
        "cannot read image",
        "vision is not enabled",
        "missing vision",
        "mmproj",
        "unsupported content type",
        "invalid content type",
        "expected string",
        "inlinedata",
    ];
    let matched = PATTERNS.iter().any(|p| lo.contains(p));
    let image_ctx = lo.contains("image") || lo.contains("vision") || lo.contains("multimodal") || lo.contains("mmproj") || lo.contains("inlinedata");
    if matched && image_ctx {
        Some(format_vision_not_supported(model_id))
    } else {
        None
    }
}

pub(super) fn load_attachment_images(artifacts_dir: &std::path::Path, attachments: &[Value]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for att in attachments {
        let Some(raw) = att.as_str() else { continue };
        let trimmed = raw.trim();
        let path_opt = if let Some(fname) = trimmed.strip_prefix("/api/docs/") {
            std::path::Path::new(fname).file_name().map(|f| {
                let p = artifacts_dir.join(f);
                if p.exists() {
                    p
                } else {
                    skills::temp_screenshots_dir().join(f)
                }
            })
        } else {
            let p = std::path::PathBuf::from(trimmed);
            if p.exists() { Some(p) } else { None }
        };
        let Some(path) = path_opt else { continue };
        let lower = path.to_string_lossy().to_lowercase();
        let mime = if lower.ends_with(".png") {
            "image/png"
        } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
            "image/jpeg"
        } else if lower.ends_with(".webp") {
            "image/webp"
        } else if lower.ends_with(".gif") {
            "image/gif"
        } else {
            continue;
        };
        if let Ok(bytes) = std::fs::read(&path) {
            if !bytes.is_empty() && bytes.len() <= 8 * 1024 * 1024 {
                out.push((
                    mime.to_string(),
                    base64::engine::general_purpose::STANDARD.encode(&bytes),
                ));
            }
        }
    }
    out
}

pub(super) fn resolve_ws_path(workspace_path: Option<&str>, raw: &str) -> std::path::PathBuf {
    let default_base = crate::db::default_home_dir();
    let base = workspace_path
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(default_base.as_str());
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "." {
        return std::path::PathBuf::from(base);
    }
    let p = std::path::PathBuf::from(trimmed);
    if p.is_absolute() {
        p
    } else {
        std::path::PathBuf::from(base).join(p)
    }
}


pub(super) fn detached_sub_agent_key(chat_id: &str, agent_id: &str) -> String {
    format!("{chat_id}::{}", agent_id.to_lowercase())
}

pub(super) fn find_exact_provider_model(providers: &[Value], model_id: &str) -> Option<(Value, String)> {
    let target = model_id.trim();
    if target.is_empty() {
        return None;
    }
    for p in providers {
        if !p.get("hasKey").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        if let Some(models) = p.get("models").and_then(|v| v.as_array()) {
            if let Some(found) = models
                .iter()
                .filter_map(|m| m.as_str())
                .find(|m| m.eq_ignore_ascii_case(target))
            {
                return Some((p.clone(), found.to_string()));
            }
        }
    }
    None
}

pub(super) fn is_non_chat_or_heavy_tier(model_lower: &str) -> bool {
    const EXCLUDE: &[&str] = &[
        "thinking",
        "reasoner",
        "image",
        "audio",
        "tts",
        "embed",
        "speech",
        "transcribe",
        "realtime",
        "video",
        "vision-only",
        "moderation",
    ];
    EXCLUDE.iter().any(|k| model_lower.contains(k))
}


pub(super) fn format_reqwest_err(e: &reqwest::Error) -> String {
    let mut parts = Vec::new();
    if e.is_timeout() {
        parts.push("request timed out".to_string());
    } else if e.is_connect() {
        parts.push("connection failed".to_string());
    }
    let mut cur: Option<&(dyn std::error::Error + 'static)> = std::error::Error::source(e);
    while let Some(src) = cur {
        let s = src.to_string();
        if !s.is_empty() && !parts.contains(&s) {
            parts.push(s);
        }
        cur = src.source();
    }
    if parts.is_empty() {
        // Strip any query string from the error message so secrets are never shown
        let raw = e.to_string();
        if let Some(idx) = raw.find("?alt=") {
            format!("{})", &raw[..idx])
        } else if let Some(idx) = raw.find("key=") {
            format!("{}key=[redacted])", &raw[..idx])
        } else {
            raw
        }
    } else {
        parts.join(": ")
    }
}

pub(super) fn extract_first_json_object(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        if v.is_object() {
            return Some(v);
        }
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end <= start {
        return None;
    }
    serde_json::from_str::<Value>(&trimmed[start..=end])
        .ok()
        .filter(|v| v.is_object())
}

pub(super) fn format_short_duration(total_secs: i64) -> String {
    let s = total_secs.max(1);
    if s < 60 {
        format!("{s}s")
    } else if s % 3600 == 0 {
        format!("{}h", s / 3600)
    } else if s >= 3600 {
        let h = s / 3600;
        let m = (s % 3600) / 60;
        if m == 0 { format!("{h}h") } else { format!("{h}h {m}m") }
    } else if s % 60 == 0 {
        format!("{}m", s / 60)
    } else {
        format!("{}m {}s", s / 60, s % 60)
    }
}

pub(super) fn parse_run_at_ms(raw: &str) -> Option<i64> {
    use chrono::{Local, NaiveDateTime, NaiveTime, TimeZone};
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(dt.timestamp_millis());
    }
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M"] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(s, fmt) {
            if let Some(ldt) = Local.from_local_datetime(&ndt).earliest() {
                return Some(ldt.timestamp_millis());
            }
        }
    }
    for fmt in ["%H:%M:%S", "%H:%M", "%I:%M %p", "%I:%M:%S %p"] {
        if let Ok(nt) = NaiveTime::parse_from_str(&s.to_ascii_uppercase(), fmt) {
            let now = Local::now();
            let mut date = now.date_naive();
            let cand = Local.from_local_datetime(&date.and_time(nt)).earliest()?;
            if cand <= now {
                date = date.succ_opt()?;
                return Local
                    .from_local_datetime(&date.and_time(nt))
                    .earliest()
                    .map(|d| d.timestamp_millis());
            }
            return Some(cand.timestamp_millis());
        }
    }
    None
}

pub(super) fn push_merged_msg(msgs: &mut Vec<Value>, role: &str, content: &str) {
    if let Some(last) = msgs.last_mut() {
        if last.get("role").and_then(|v| v.as_str()) == Some(role) {
            if let Some(prev) = last.get("content").and_then(|v| v.as_str()) {
                let merged = format!("{prev}\n\n{content}");
                if let Some(obj) = last.as_object_mut() {
                    obj.insert("content".into(), json!(merged));
                }
                return;
            }
        }
    }
    msgs.push(json!({ "role": role, "content": content }));
}
