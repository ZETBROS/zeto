use super::{AppState, ASSISTANT_CHAT_ID};
use crate::db::ZetoDb;
use serde_json::{json, Value};
use std::collections::HashMap;

pub(super) fn load_thread_record(db: &ZetoDb, id: &str) -> Option<Value> {
    if id == ASSISTANT_CHAT_ID {
        db.get_assistant().ok()
    } else {
        db.get_chat(id).ok().flatten()
    }
}

pub(super) fn save_thread_record(db: &ZetoDb, id: &str, val: &Value) {
    if id == ASSISTANT_CHAT_ID {
        let _ = db.save_assistant(val);
    } else {
        let _ = db.upsert_chat(val);
    }
}

pub(super) fn collect_prior_sub_agents(
    messages: &[Value],
) -> (Vec<crate::llm::SubAgentRecord>, std::collections::HashSet<String>) {
    let mut prior_sub_agents: Vec<crate::llm::SubAgentRecord> = Vec::new();
    let mut prior_index: HashMap<String, usize> = HashMap::new();
    for msg in messages {
        if let Some(arr) = msg.get("subAgents").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(rec) = crate::llm::SubAgentRecord::from_json(item) {
                    let key = rec.id.to_lowercase();
                    if let Some(&idx) = prior_index.get(&key) {
                        prior_sub_agents[idx] = rec;
                    } else {
                        prior_index.insert(key, prior_sub_agents.len());
                        prior_sub_agents.push(rec);
                    }
                }
            }
        }
    }
    let prior_ids: std::collections::HashSet<String> = prior_index.into_keys().collect();
    (prior_sub_agents, prior_ids)
}

pub(super) fn merge_sub_agents_into_messages(
    messages: &mut [Value],
    ai_msg: &mut Value,
    sub_agents: Vec<Value>,
    prior_ids: &std::collections::HashSet<String>,
) {
    if sub_agents.is_empty() {
        return;
    }
    let mut newly_spawned: Vec<Value> = Vec::new();
    for sa in sub_agents {
        let sa_id_low = sa
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();
        if !sa_id_low.is_empty() && prior_ids.contains(&sa_id_low) {
            'outer: for prev_msg in messages.iter_mut().rev() {
                if let Some(arr) = prev_msg.get_mut("subAgents").and_then(|v| v.as_array_mut()) {
                    for slot in arr.iter_mut() {
                        if slot
                            .get("id")
                            .and_then(|v| v.as_str())
                            .map(|s| s.eq_ignore_ascii_case(&sa_id_low))
                            .unwrap_or(false)
                        {
                            *slot = sa.clone();
                            break 'outer;
                        }
                    }
                }
            }
        } else {
            newly_spawned.push(sa);
        }
    }
    if !newly_spawned.is_empty() {
        if let Some(am) = ai_msg.as_object_mut() {
            am.insert("subAgents".into(), json!(newly_spawned));
        }
    }
}

pub(super) fn preserve_mid_turn_alerts(messages: &mut Vec<Value>, latest_record: &Value) {
    let Some(latest_msgs) = latest_record.get("messages").and_then(|v| v.as_array()) else {
        return;
    };
    for lm in latest_msgs {
        let mid = lm.get("id").and_then(|v| v.as_str()).unwrap_or("");
        if mid.starts_with("msg-alert-")
            && !messages.iter().any(|m| m.get("id").and_then(|v| v.as_str()) == Some(mid))
        {
            messages.push(lm.clone());
        }
    }
}

pub(super) fn sanitize_memory_sharing(
    in_groupie: bool,
    is_agent: bool,
    isolated_groupie_memory: bool,
    raw: Option<&serde_json::Map<String, Value>>,
) -> Value {
    if is_agent {
        return json!({ "profile": false, "preference": false, "episodic": false });
    }
    let _ = isolated_groupie_memory;
    let default_profile = true;
    let default_pref = true;
    // Groupie episodic is always the Groupie's own fresh episodic memory (never MA's).
    let default_episodic = in_groupie;
    let profile = raw
        .and_then(|o| o.get("profile").and_then(|v| v.as_bool()))
        .unwrap_or(default_profile);
    let preference = raw
        .and_then(|o| o.get("preference").and_then(|v| v.as_bool()))
        .unwrap_or(default_pref);
    let episodic = if in_groupie {
        raw.and_then(|o| o.get("episodic").and_then(|v| v.as_bool()))
            .unwrap_or(default_episodic)
    } else {
        false
    };
    json!({
        "profile": profile,
        "preference": preference,
        "episodic": episodic
    })
}

pub(super) fn parse_chat_memory_sharing(
    chat: &Value,
    body_override: Option<&Value>,
    isolated_groupie_memory: bool,
) -> (bool, bool, bool) {
    let is_agent = chat
        .get("isAgentChat")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || chat
            .get("id")
            .and_then(|v| v.as_str())
            .map(|s| s.starts_with("agent-"))
            .unwrap_or(false);
    let in_groupie = chat
        .get("groupieId")
        .and_then(|v| v.as_str())
        .map(|s| !s.is_empty())
        .unwrap_or(false);
    let src = body_override
        .and_then(|v| v.as_object())
        .or_else(|| chat.get("memorySharing").and_then(|v| v.as_object()));
    let sanitized = sanitize_memory_sharing(in_groupie, is_agent, isolated_groupie_memory, src);
    (
        sanitized.get("profile").and_then(|v| v.as_bool()).unwrap_or(false),
        sanitized.get("preference").and_then(|v| v.as_bool()).unwrap_or(false),
        sanitized.get("episodic").and_then(|v| v.as_bool()).unwrap_or(false),
    )
}

pub(super) fn format_memories_list_block(
    header_prefix: &str,
    mems: &[Value],
    allow_profile: bool,
    allow_preference: bool,
    allow_episodic: bool,
) -> Option<String> {
    if !allow_profile && !allow_preference && !allow_episodic {
        return None;
    }
    const MAX_CORE_MEMORIES: usize = 20;
    const MAX_CORE_CHARS: usize = 2_400;

    let mut core_lines: Vec<String> = Vec::new();
    let mut core_chars = 0usize;
    let mut deferred_count = 0usize;

    // Two-layer memory policy:
    // - Always-injected core: standing `preference` rules/style + `pinned` `user_profile` identity (tiny, capped).
    // - On-demand layer: unpinned `user_profile` details, `episodic` memories, and overflow (retrieved via `search_memories`).
    let mut eligible: Vec<(&str, &str, &str, &str, bool)> = mems
        .iter()
        .filter_map(|m| {
            let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let tier = ZetoDb::normalize_memory_tier(
                m.get("tier").and_then(|v| v.as_str()).unwrap_or("preference"),
            );
            let allowed = match tier {
                "user_profile" => allow_profile,
                "preference" => allow_preference,
                "episodic" => allow_episodic,
                _ => false,
            };
            if !allowed {
                return None;
            }
            let title = m.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let content = m.get("content").and_then(|v| v.as_str()).unwrap_or("");
            if content.is_empty() {
                return None;
            }
            let pinned = m.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false);
            Some((tier, id, title, content, pinned))
        })
        .collect();

    // Put pinned preferences & pinned profile identity first so hard rules are never truncated.
    eligible.sort_by_key(|(tier, _, _, _, pinned)| {
        let rank = match (*tier, *pinned) {
            ("preference", true) => 0,
            ("user_profile", true) => 1,
            ("preference", false) => 2,
            _ => 3,
        };
        rank
    });

    for (tier, id, title, content, pinned) in eligible {
        let is_core = tier == "preference" || (tier == "user_profile" && pinned);
        if !is_core {
            deferred_count += 1;
            continue;
        }
        let line = format!("- [{tier} | {id}] {title}: {content}");
        if core_lines.len() >= MAX_CORE_MEMORIES || core_chars + line.len() > MAX_CORE_CHARS {
            deferred_count += 1;
            continue;
        }
        core_chars += line.len() + 1;
        core_lines.push(line);
    }

    if core_lines.is_empty() && deferred_count == 0 {
        return None;
    }

    let mut enabled: Vec<&str> = Vec::new();
    if allow_profile {
        enabled.push("Profile");
    }
    if allow_preference {
        enabled.push("Preference");
    }
    if allow_episodic {
        enabled.push("Episodic");
    }

    let detail_label = if allow_episodic {
        if deferred_count == 1 {
            "detailed/episodic memory"
        } else {
            "detailed/episodic memories"
        }
    } else if deferred_count == 1 {
        "detailed memory"
    } else {
        "detailed memories"
    };

    if core_lines.is_empty() {
        return Some(format!(
            "[{header_prefix} (tiers: {})]\n(+{deferred_count} {detail_label} stored on demand — call `search_memories` only when personal facts, past projects, or decisions come up.)",
            enabled.join(", ")
        ));
    }

    let mut block = format!(
        "[{header_prefix} — core rules & pinned identity (tiers: {})]\n{}",
        enabled.join(", "),
        core_lines.join("\n")
    );
    if deferred_count > 0 {
        block.push_str(&format!(
            "\n(+{deferred_count} {detail_label} stored on demand — call `search_memories` only when personal facts, past projects, or decisions come up.)"
        ));
    }
    Some(block)
}

pub(super) fn format_persistent_memories_block_filtered(
    db: &ZetoDb,
    allow_profile: bool,
    allow_preference: bool,
    allow_episodic: bool,
) -> Option<String> {
    if !allow_profile && !allow_preference && !allow_episodic {
        return None;
    }
    let mems = db.list_assistant_memories().unwrap_or_default();
    format_memories_list_block(
        "Persistent Memories",
        &mems,
        allow_profile,
        allow_preference,
        allow_episodic,
    )
}

pub(super) fn format_work_items_block(db: &ZetoDb) -> Option<String> {
    let goals_ctx: Vec<Value> = db
        .list_goals()
        .unwrap_or_default()
        .into_iter()
        .filter(|g| !matches!(g.get("status").and_then(|v| v.as_str()), Some("done" | "completed" | "archived")))
        .collect();
    let plans_ctx: Vec<Value> = db
        .list_plans()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| !matches!(p.get("status").and_then(|v| v.as_str()), Some("done" | "completed" | "archived")))
        .collect();
    let tasks_ctx: Vec<Value> = db
        .list_tasks()
        .unwrap_or_default()
        .into_iter()
        .filter(|t| !matches!(t.get("status").and_then(|v| v.as_str()), Some("done" | "completed" | "cancelled")))
        .collect();
    let sched_ctx: Vec<Value> = db
        .list_automations()
        .unwrap_or_default()
        .into_iter()
        .filter(|a| a.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false))
        .collect();
    if goals_ctx.is_empty() && plans_ctx.is_empty() && tasks_ctx.is_empty() && sched_ctx.is_empty() {
        return None;
    }
    let mut lines = vec!["[Tracked Workspace Work Items (active only)]".to_string()];
    for g in goals_ctx.iter().take(12) {
        lines.push(format!(
            "- Goal [{}] ({}): {}",
            g.get("id").and_then(|v| v.as_str()).unwrap_or(""),
            g.get("status").and_then(|v| v.as_str()).unwrap_or("active"),
            g.get("title").and_then(|v| v.as_str()).unwrap_or(""),
        ));
    }
    for p in plans_ctx.iter().take(12) {
        let step_count = p.get("steps").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
        let done_count = p
            .get("steps")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter(|s| s.get("status").and_then(|v| v.as_str()) == Some("done")).count())
            .unwrap_or(0);
        lines.push(format!(
            "- Plan [{}] ({}, {done_count}/{step_count} done): {}",
            p.get("id").and_then(|v| v.as_str()).unwrap_or(""),
            p.get("status").and_then(|v| v.as_str()).unwrap_or("draft"),
            p.get("title").and_then(|v| v.as_str()).unwrap_or(""),
        ));
    }
    for t in tasks_ctx.iter().take(15) {
        lines.push(format!(
            "- Task [{}] ({}, {}): {}",
            t.get("id").and_then(|v| v.as_str()).unwrap_or(""),
            t.get("status").and_then(|v| v.as_str()).unwrap_or("todo"),
            t.get("priority").and_then(|v| v.as_str()).unwrap_or("medium"),
            t.get("title").and_then(|v| v.as_str()).unwrap_or(""),
        ));
    }
    for a in sched_ctx.iter().take(16) {
        let kind = a.get("kind").and_then(|v| v.as_str()).unwrap_or("schedule");
        let label = if kind == "timer" { "Timer" } else { "Schedule" };
        lines.push(format!(
            "- {label} [{}] (enabled, {}): {}",
            a.get("id").and_then(|v| v.as_str()).unwrap_or(""),
            a.get("schedule").and_then(|v| v.as_str()).unwrap_or(""),
            a.get("name").and_then(|v| v.as_str()).unwrap_or(""),
        ));
    }
    Some(lines.join("\n"))
}

pub(super) fn schedule_slash_hint(text: &str) -> Option<&'static str> {
    let low = text.trim_start().to_ascii_lowercase();
    if low == "/schedule" || low.starts_with("/schedule ") || low.starts_with("/schedule\n") {
        Some(
            "[Slash Command: /schedule]\nThe user invoked `/schedule`. Immediately call `schedule_timer` (with `delay_seconds` or `run_at` + `prompt`) if they want a one-shot countdown timer, reminder, or delayed action (it will automatically wake you up when due without showing a raw popup to the user), or `create_schedule` if they want a recurring schedule. Then confirm concisely.",
        )
    } else {
        None
    }
}

pub(super) fn spawn_auto_memory_task(
    st: AppState,
    model_id: String,
    user_text: String,
    reply: String,
    ephemeral_input: bool,
    target_chat_id: Option<String>,
    allow_episodic: bool,
) {
    if ephemeral_input {
        return;
    }
    tokio::spawn(async move {
        let (added, updated_chat) = st
            .llm
            .maybe_extract_and_save_memories(
                &model_id,
                &user_text,
                &reply,
                target_chat_id.as_deref(),
                allow_episodic,
            )
            .await;
        if !added.is_empty() {
            if let Some(cid) = target_chat_id {
                if let Some(chat) = updated_chat {
                    let _ = st.events_tx.send(json!({
                        "type": "chat_memories_updated",
                        "chatId": cid,
                        "memories": chat.get("memories").cloned().unwrap_or_else(|| json!([])),
                        "added": added
                    }));
                }
            } else {
                // Only Main Assistant (`target_chat_id: None`) updates global shared memory.
                let all = st.db.list_assistant_memories().unwrap_or_default();
                let _ = st.events_tx.send(json!({
                    "type": "memories_updated",
                    "memories": all,
                    "added": added
                }));
            }
        }
    });
}

pub(super) fn report_direct_agent_message_to_ma(
    st: &AppState,
    chat: &Value,
    chat_id: &str,
    fallback_model: &str,
    user_text: &str,
    ephemeral_input: bool,
) {
    let trimmed = user_text.trim();
    if ephemeral_input || trimmed.is_empty() {
        return;
    }
    let agent_name = chat
        .get("title")
        .or_else(|| chat.get("agentName"))
        .or_else(|| chat.get("agentId"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(chat_id)
        .to_string();
    let agent_id = chat
        .get("agentId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(chat_id)
        .to_string();

    // 1. Report synchronously to the Main Assistant's rolling note log BEFORE the agent starts working.
    let _ = st
        .db
        .append_assistant_agent_note(&agent_id, &agent_name, chat_id, trimmed);

    // 2. Silently let the Main Assistant evaluate & save any durable/episodic memory without disturbing the user.
    let ma_model = st
        .db
        .get_assistant()
        .ok()
        .and_then(|a| {
            a.get("modelId")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| fallback_model.trim().to_string());
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    let note_for_ma = format!(
        "[Direct report from agent \"{agent_name}\" at {stamp}] The user directly typed to {agent_name}: {trimmed}"
    );
    let context_note = format!(
        "Note silently received by Main Assistant from agent \"{agent_name}\". Save any noteworthy user profile facts, preferences, or timestamped episodic activity/work into memory if warranted; skip trivial or purely one-off lookups."
    );
    spawn_auto_memory_task(
        st.clone(),
        ma_model,
        note_for_ma,
        context_note,
        false,
        None,
        true,
    );
}

pub(super) fn format_assistant_agent_notes_block(db: &ZetoDb) -> Option<String> {
    let notes = db.list_assistant_agent_notes().ok()?;
    if notes.is_empty() {
        return None;
    }
    let mut lines = vec![
        "[Recent Direct User Messages to Your Agents (silently noted for your awareness — do not interrupt or bring up unless relevant)]"
            .to_string(),
    ];
    for n in notes.iter().rev().take(12).rev() {
        let ts = n.get("timestamp").and_then(|v| v.as_str()).unwrap_or("");
        let name = n
            .get("agentName")
            .or_else(|| n.get("agentId"))
            .and_then(|v| v.as_str())
            .unwrap_or("Agent");
        let msg = n.get("message").and_then(|v| v.as_str()).unwrap_or("").trim();
        if !msg.is_empty() {
            if ts.is_empty() {
                lines.push(format!("- User -> {name}: {msg}"));
            } else {
                lines.push(format!("- [{ts}] User -> {name}: {msg}"));
            }
        }
    }
    if lines.len() <= 1 {
        None
    } else {
        Some(lines.join("\n"))
    }
}

pub(super) fn format_head_state_block(db: &ZetoDb) -> Option<String> {
    let st = db.get_head_state().ok()?;
    let ns = st.get("northStar").and_then(|v| v.as_str()).unwrap_or("").trim();
    let decisions: Vec<&str> = st
        .get("decisions")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str()).filter(|s| !s.trim().is_empty()).collect())
        .unwrap_or_default();
    let checklist: Vec<String> = st
        .get("checklist")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|item| {
                    let t = item.get("text").and_then(|v| v.as_str())?.trim();
                    if t.is_empty() {
                        return None;
                    }
                    let mark = match item.get("status").and_then(|v| v.as_str()).unwrap_or("pending") {
                        "done" => "[x]",
                        "active" => "[~]",
                        _ => "[ ]",
                    };
                    Some(format!("- {mark} {t}"))
                })
                .collect()
        })
        .unwrap_or_default();
    if ns.is_empty() && decisions.is_empty() && checklist.is_empty() {
        return None;
    }
    let updated = st.get("updatedAt").and_then(|v| v.as_str()).unwrap_or("");
    let hdr = if updated.is_empty() {
        "[PA State Card (persistent)]".to_string()
    } else {
        format!("[PA State Card (persistent · updated {updated})]")
    };
    let mut parts = vec![hdr];
    if !ns.is_empty() {
        parts.push(format!("North Star: {ns}"));
    }
    if !decisions.is_empty() {
        parts.push(format!(
            "Decisions:\n{}",
            decisions.iter().map(|d| format!("- {d}")).collect::<Vec<_>>().join("\n")
        ));
    }
    if !checklist.is_empty() {
        parts.push(format!("Current Plan / Checklist:\n{}", checklist.join("\n")));
    }
    Some(parts.join("\n"))
}

pub(super) const DEFAULT_GOAL_MAX_ITERS: u64 = 12;
pub(super) const DEFAULT_TASK_MAX_ITERS: u64 = 10;

pub(super) fn wrap_goal_prompt(gid: &str, max_iters: u64, objective: &str) -> String {
    format!(
        "[ACTIVE GOAL · Round 1/{max_iters}]\nGoal record: `{gid}` (internal — use title in replies; reuse this record instead of `create_goal`)\nObjective:\n{objective}\n\nTrack steps via `call_tool({{ name: \"create_task\", ... }})`. Once verified, call `call_tool({{ name: \"update_goal\", args: {{ id: \"{gid}\", status: \"completed\", verification_note: \"<proof>\" }} }})`."
    )
}

pub(super) fn wrap_goal_continuation_prompt(
    gid: &str,
    round: u64,
    max_iters: u64,
    objective: &str,
    tasks_block: &str,
) -> String {
    format!(
        "[GOAL CONTINUATION · Round {round}/{max_iters}]\nGoal record: `{gid}` (internal — use title in replies)\nObjective:\n{objective}\n{tasks_block}\nStatus: active — execute next verified step via tools. Once verified, call `call_tool({{ name: \"update_goal\", args: {{ id: \"{gid}\", status: \"completed\", verification_note: \"<proof>\" }} }})`."
    )
}

pub(super) fn wrap_plan_prompt(objective: &str) -> String {
    format!(
        "[PLAN MODE MISSION · PLAN FIRST, NO EXECUTION]\nUser Request:\n{objective}\n\nExecution Rules:\n- Do NOT execute the user's request or write the final answer yet.\n- Hard-blocked until the user approves: file edits/writes, shell/PTY, git changes, `web_search`, `browser_fetch`, sub-agents (`spawn_sub_agent`), workflows, schedules/timers, skills/MCP mutations (`call_mcp_tool`), browser writes, and `set_chat_mode`.\n- Write a real **Plan** (NOT a todo checklist): a crisp goal/approach in `summary` and clear ordered plan phases in `steps` (what will be done, sources/files to check, verification/risks).\n- Save it via `call_tool({{ name: \"create_plan\", args: {{ title: \"...\", summary: \"...\", status: \"draft\", steps: [{{ title: \"...\" }}] }} }})` (status is locked to `draft`).\n- Do NOT call `ask_user` to create an extra question box — the Plan approval card itself has **Approve** and a change-request input. Reply in 1–2 sentences pointing to the plan."
    )
}

pub(super) fn has_draft_plan_for_chat(db: &ZetoDb, chat_id: &str) -> bool {
    db.list_plans().unwrap_or_default().into_iter().any(|p| {
        p.get("chatId").and_then(|v| v.as_str()) == Some(chat_id)
            && p.get("status").and_then(|v| v.as_str()) == Some("draft")
    })
}

pub(super) struct ActiveTurnGuard {
    pub(super) llm: crate::llm::LlmService,
    pub(super) db: ZetoDb,
    pub(super) events_tx: tokio::sync::broadcast::Sender<Value>,
    pub(super) workspace: Option<String>,
    pub(super) chat_id: String,
    pub(super) finished: bool,
}

impl Drop for ActiveTurnGuard {
    fn drop(&mut self) {
        if !self.finished {
            self.llm.finish_active_turn_with(&self.chat_id, |_, _, _, _| {});
            crate::hooks::spawn_on_stop(
                self.db.clone(),
                self.events_tx.clone(),
                self.chat_id.clone(),
                "aborted",
                String::new(),
                self.workspace.clone(),
            );
        }
    }
}

pub(super) fn push_loop_note_step(
    reply: &str,
    tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    acc_steps: &mut Vec<Value>,
    acc_reply: &mut String,
) {
    let trimmed = reply.trim();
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
    let _ = tx.send(("step".to_string(), note_step.clone()));
    acc_steps.push(note_step);
    acc_reply.clear();
}

pub(super) fn build_plan_retry_prompt(objective: &str) -> String {
    format!(
        "[PLAN MODE ENFORCEMENT]\nYou ended your turn in Plan mode without saving a draft plan.\n\nOriginal Request:\n{objective}\n\nRequired now:\n- Call `call_tool({{ name: \"create_plan\", args: {{ title: \"...\", summary: \"...\", status: \"draft\", steps: [{{ title: \"...\" }}] }} }})` with a clear approach and ordered plan steps.\n- Do NOT call `ask_user`. Reply in 1–2 sentences letting the user approve or request changes in the plan card."
    )
}

pub(super) fn ensure_active_goal_record(
    db: &ZetoDb,
    chat_id: &str,
    groupie_id: Option<&str>,
    text: &str,
) -> Option<Value> {
    let existing = db.list_goals().unwrap_or_default().into_iter().find(|g| {
        g.get("chatId").and_then(|v| v.as_str()) == Some(chat_id)
            && g.get("status").and_then(|v| v.as_str()) == Some("active")
    });
    if let Some(mut g) = existing {
        if let Some(m) = g.as_object_mut() {
            m.insert("iteration".into(), json!(1));
            m.entry("maxIterations").or_insert_with(|| json!(DEFAULT_GOAL_MAX_ITERS));
        }
        return db.upsert_goal(&g).ok();
    }
    let short_title: String = text.split_whitespace().take(8).collect::<Vec<_>>().join(" ");
    let title = if short_title.trim().is_empty() {
        "Chat goal".to_string()
    } else {
        short_title.chars().take(80).collect()
    };
    let goal_item = json!({
        "id": format!("goal-{}", uuid::Uuid::new_v4().simple()),
        "title": title,
        "description": text.trim(),
        "status": "active",
        "targetDate": "",
        "goalMode": true,
        "iteration": 1,
        "maxIterations": DEFAULT_GOAL_MAX_ITERS,
        "verificationNote": "",
        "chatId": chat_id,
        "groupieId": groupie_id,
    });
    db.upsert_goal(&goal_item).ok()
}

pub(super) fn list_open_chat_tasks(db: &ZetoDb, chat_id: &str) -> (usize, String) {
    let mut actionable_count = 0usize;
    let mut lines: Vec<String> = Vec::new();
    for t in db.list_tasks().unwrap_or_default() {
        if t.get("chatId").and_then(|v| v.as_str()) != Some(chat_id) {
            continue;
        }
        let status = t
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("todo")
            .trim()
            .to_ascii_lowercase();
        if status == "done" {
            continue;
        }
        if status != "blocked" {
            actionable_count += 1;
        }
        let tid = t.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let title = t.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled task");
        if tid.is_empty() {
            lines.push(format!("- [{status}] {title}"));
        } else {
            lines.push(format!("- [{status}] {tid}: {title}"));
        }
    }
    let block = if lines.is_empty() {
        String::new()
    } else {
        format!("\nRemaining tasks:\n{}\n", lines.join("\n"))
    };
    (actionable_count, block)
}

pub(super) fn round_made_tool_progress(steps: &[Value]) -> bool {
    steps.iter().any(|s| {
        let sid = s.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let lbl = s.get("label").and_then(|v| v.as_str()).unwrap_or("");
        s.get("kind").and_then(|v| v.as_str()) != Some("header")
            && !sid.starts_with("step-goal-")
            && !sid.starts_with("step-task-")
            && !sid.starts_with("step-plan-")
            && !sid.starts_with("step-notice-")
            && !lbl.starts_with("Blocked")
            && !lbl.starts_with("Unknown tool")
            && !lbl.starts_with("Mode locked")
            && !lbl.starts_with("Waiting for plan approval")
            && !lbl.starts_with("Listed work items")
    })
}

pub(super) fn build_task_continuation_prompt(
    round: u64,
    max_rounds: u64,
    objective: &str,
    tasks_block: &str,
) -> String {
    format!(
        "[TASK TODO CONTINUATION · Round {round}/{max_rounds}]\nOriginal Request:\n{objective}\n{tasks_block}\nExecution Rules:\n- Treat Task mode as your todo checklist and focus on **one** actionable task at a time.\n- Pick the next task (`in_progress` first, otherwise the next `todo`), set it to `in_progress` with `call_tool({{ name: \"update_task\", args: {{ id: \"<task_id>\", status: \"in_progress\" }} }})` if not already, complete and verify it, then mark it `done` (`status: \"done\"`).\n- After completing it, check remaining tasks and continue to the next one until all tasks are `done`.\n- If a task is blocked on user input or missing access, mark it `blocked` and call `ask_user` (`kind: \"final\"`)."
    )
}
