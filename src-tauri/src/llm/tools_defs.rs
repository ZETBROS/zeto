use serde_json::{json, Value};

pub(super) fn head_state_tools() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        (
            "read_head_state",
            "Read the persistent PA State Card (North Star goal, settled decisions, and current plan/checklist).",
            json!({ "type": "object", "properties": {} }),
        ),
        (
            "update_head_state",
            "Update the persistent PA State Card injected on every turn. Pass only the fields to replace (north_star, decisions, checklist). Keep it compact and high-signal.",
            json!({
                "type": "object",
                "properties": {
                    "north_star": { "type": "string", "description": "1–2 sentences describing the current overall goal and key constraints." },
                    "decisions": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Concise list of settled decisions and why (up to 15)."
                    },
                    "checklist": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "text": { "type": "string" },
                                "status": { "type": "string", "enum": ["pending", "active", "done"] }
                            },
                            "required": ["text"]
                        },
                        "description": "Current plan/checklist items (up to 15)."
                    }
                }
            }),
        ),
        (
            "set_assistant_voice",
            "Change your own spoken voice (Phonon 31M local TTS). Available voices: Juniper, Marlowe, Everly (female); Trevor, Russell, Preston (male).",
            json!({
                "type": "object",
                "properties": {
                    "voice": {
                        "type": "string",
                        "enum": ["juniper", "marlowe", "everly", "trevor", "russell", "preston"],
                        "description": "Voice ID or name to switch to."
                    },
                    "reason": {
                        "type": "string",
                        "description": "Optional brief reason for switching voice."
                    }
                },
                "required": ["voice"]
            }),
        ),
        (
            "start_voice_call",
            "Start a live streaming voice phone call with the user (opens the live call screen with the orb and full-duplex mic).",
            json!({
                "type": "object",
                "properties": {
                    "reason": {
                        "type": "string",
                        "description": "Optional brief reason for starting the call."
                    }
                }
            }),
        ),
        (
            "end_voice_call",
            "End the active live voice phone call with the user and generate a Call summary card in the main chat.",
            json!({
                "type": "object",
                "properties": {
                    "reason": {
                        "type": "string",
                        "description": "Optional brief reason for ending the call."
                    }
                }
            }),
        ),
    ]
}


pub(super) fn planning_and_schedule_tools() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        (
            "set_chat_mode",
            "Switch and persist the active chat execution mode between 'task', 'plan', 'goal', and 'compact'.",
            json!({
                "type": "object",
                "properties": {
                    "mode": { "type": "string", "enum": ["task", "plan", "goal", "compact"], "description": "Target execution mode." },
                    "reason": { "type": "string", "description": "Optional brief reason for switching mode." }
                },
                "required": ["mode"]
            }),
        ),
        (
            "list_work_items",
            "List persistent goals, plans, tasks, and scheduled automations stored in Zeto. Regular chats see only their own chat's items; Main Assistant sees all.",
            json!({
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["all", "goals", "plans", "tasks", "schedules"], "description": "Which item type to list (default: all)." },
                    "scope": { "type": "string", "enum": ["chat", "all"], "description": "Optional scope override (Main Assistant only; regular chats are always scoped to the current chat)." }
                }
            }),
        ),
        (
            "create_goal",
            "Create a persistent Goal tracked in Zeto.",
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Short goal title." },
                    "description": { "type": "string", "description": "Optional detailed outcome or acceptance criteria." },
                    "target_date": { "type": "string", "description": "Optional target date (e.g. YYYY-MM-DD)." },
                    "status": { "type": "string", "enum": ["active", "completed", "paused"] },
                    "verification_note": { "type": "string", "description": "Concrete proof/checks confirming completion (or reason when paused)." }
                },
                "required": ["title"]
            }),
        ),
        (
            "update_goal",
            "Update an existing persistent Goal by ID.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Goal ID (e.g. goal-...)." },
                    "title": { "type": "string" },
                    "description": { "type": "string" },
                    "target_date": { "type": "string" },
                    "status": { "type": "string", "enum": ["active", "completed", "paused"] },
                    "verification_note": { "type": "string", "description": "Concrete proof/checks confirming completion (or reason when paused)." }
                },
                "required": ["id"]
            }),
        ),
        (
            "delete_goal",
            "Permanently delete a persistent Goal by ID.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Goal ID (e.g. goal-...)." }
                },
                "required": ["id"]
            }),
        ),
        (
            "create_plan",
            "Create a persistent structured Plan with ordered checklist steps tracked in Zeto.",
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Plan title." },
                    "summary": { "type": "string", "description": "Optional brief overview of the approach." },
                    "goal_id": { "type": "string", "description": "Optional linked Goal ID." },
                    "status": { "type": "string", "enum": ["draft", "approved", "in_progress", "completed"] },
                    "steps": {
                        "type": "array",
                        "description": "Ordered list of plan steps.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "title": { "type": "string" },
                                "status": { "type": "string", "enum": ["pending", "in_progress", "done", "skipped"] }
                            },
                            "required": ["title"]
                        }
                    }
                },
                "required": ["title", "steps"]
            }),
        ),
        (
            "update_plan",
            "Update an existing persistent Plan's title, summary, status, or steps by ID.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Plan ID (e.g. plan-...)." },
                    "title": { "type": "string" },
                    "summary": { "type": "string" },
                    "status": { "type": "string", "enum": ["draft", "approved", "in_progress", "completed"] },
                    "steps": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "title": { "type": "string" },
                                "status": { "type": "string", "enum": ["pending", "in_progress", "done", "skipped"] }
                            },
                            "required": ["title"]
                        }
                    }
                },
                "required": ["id"]
            }),
        ),
        (
            "delete_plan",
            "Permanently delete a persistent Plan by ID.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Plan ID (e.g. plan-...)." }
                },
                "required": ["id"]
            }),
        ),
        (
            "create_task",
            "Create a persistent actionable Task tracked in Zeto.",
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "Task title." },
                    "description": { "type": "string", "description": "Optional task notes." },
                    "priority": { "type": "string", "enum": ["low", "medium", "high"] },
                    "status": { "type": "string", "enum": ["todo", "in_progress", "done", "blocked"] },
                    "goal_id": { "type": "string" },
                    "plan_id": { "type": "string" },
                    "due_date": { "type": "string", "description": "Optional due date (e.g. YYYY-MM-DD)." }
                },
                "required": ["title"]
            }),
        ),
        (
            "update_task",
            "Update an existing persistent Task by ID.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Task ID (e.g. task-...)." },
                    "title": { "type": "string" },
                    "description": { "type": "string" },
                    "priority": { "type": "string", "enum": ["low", "medium", "high"] },
                    "status": { "type": "string", "enum": ["todo", "in_progress", "done", "blocked"] },
                    "due_date": { "type": "string" }
                },
                "required": ["id"]
            }),
        ),
        (
            "delete_task",
            "Permanently delete a persistent Task by ID.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Task ID (e.g. task-...)." }
                },
                "required": ["id"]
            }),
        ),
        (
            "start_background_run",
            "Start a long-running Windows PowerShell command (build, test suite, training script, download, dataset job, etc.) detached in the background so you can go to sleep without blocking or timing out at 30s. Enforces the active permission level and streams full output to a log file. End your turn after starting it — once it finishes (or times out), Zeto automatically wakes you up with the exit code, duration, log path, and output tail.",
            json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "PowerShell command to run in the background." },
                    "name": { "type": "string", "description": "Short descriptive name (e.g. 'Release build', 'Train model')." },
                    "cwd": { "type": "string", "description": "Optional working directory (defaults to active workspace)." },
                    "on_complete": { "type": "string", "description": "Optional reminder/instruction for yourself when woken up after the run completes." },
                    "timeout_seconds": { "type": "integer", "description": "Maximum runtime in seconds (default 14400 = 4h, max 86400 = 24h)." },
                    "wake_on_complete": { "type": "boolean", "description": "Whether to wake you automatically when the run finishes (default true)." }
                },
                "required": ["command"]
            }),
        ),
        (
            "get_background_run",
            "Check status, exit code, duration, log path, and recent output tail of a background run by `run_id`, or omit `run_id` to list all background runs in this chat.",
            json!({
                "type": "object",
                "properties": {
                    "run_id": { "type": "string", "description": "Optional background run ID (e.g. run-...)." }
                }
            }),
        ),
        (
            "stop_background_run",
            "Stop/kill a running background command (and its child process tree) by `run_id`, or pass 'all' to stop all running background commands in this chat.",
            json!({
                "type": "object",
                "properties": {
                    "run_id": { "type": "string", "description": "Background run ID (e.g. run-...) or 'all'." }
                },
                "required": ["run_id"]
            }),
        ),
        (
            "schedule_timer",
            "Schedule a one-shot countdown or wall-clock timer that automatically wakes you up in this chat when due (works in ALL permission levels, including Sandbox). The timer alert is sent directly to you and is NOT shown to the user — when it fires, a new turn starts automatically so you can execute the instruction (e.g. call tools, ask a sub-agent, or reply to the user). Use this for timers, reminders, delayed actions, or '/schedule in N seconds/minutes/hours ...'.",
            json!({
                "type": "object",
                "properties": {
                    "prompt": { "type": "string", "description": "Instruction or reminder delivered to you when the timer wakes you up (not shown to the user)." },
                    "title": { "type": "string", "description": "Optional short label (e.g. '1-minute check', 'Follow up on report')." },
                    "delay_seconds": { "type": "integer", "description": "Delay in seconds from now (e.g. 20 for 20 seconds, 60 for 1 minute)." },
                    "run_at": { "type": "string", "description": "Optional target local time (RFC3339, 'YYYY-MM-DD HH:MM:SS', 'YYYY-MM-DD HH:MM', or 'HH:MM'). Used when delay_seconds is omitted." }
                },
                "required": ["prompt"]
            }),
        ),
        (
            "create_schedule",
            "Create a recurring scheduled automation in Zeto (requires Standard or Full access). Supports 5-field cron (e.g. '0 9 * * *', '*/30 * * * *') or readable schedules ('Daily at 09:00', 'Every 15 minutes', 'Hourly'). For one-shot countdown timers or reminders, use `schedule_timer` instead.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Short schedule name." },
                    "schedule": { "type": "string", "description": "Cron expression or human schedule (e.g. '0 9 * * *', 'Daily at 09:00', 'Every 30 minutes')." },
                    "prompt": { "type": "string", "description": "Instruction/prompt Zeto executes when the schedule fires." },
                    "summary": { "type": "string", "description": "Optional short description." },
                    "target_groupie": { "type": "string", "description": "Optional target Groupie/workspace name." },
                    "enabled": { "type": "boolean", "description": "Whether the schedule starts enabled (default: true)." }
                },
                "required": ["name", "schedule", "prompt"]
            }),
        ),
        (
            "update_schedule",
            "Update or toggle an existing scheduled automation by ID (requires Standard or Full access).",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Schedule ID (e.g. auto-...)." },
                    "name": { "type": "string" },
                    "schedule": { "type": "string" },
                    "prompt": { "type": "string" },
                    "summary": { "type": "string" },
                    "enabled": { "type": "boolean" }
                },
                "required": ["id"]
            }),
        ),
        (
            "delete_schedule",
            "Delete a scheduled automation by ID (requires Standard or Full access).",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Schedule ID (e.g. auto-...)." }
                },
                "required": ["id"]
            }),
        ),
        (
            "list_workflows",
            "List all visual node-based workflow automations in Zeto's Automations Studio, including ID, name, active/paused status, trigger type, node/edge counts, and last run status.",
            json!({ "type": "object", "properties": {} }),
        ),
        (
            "get_workflow",
            "Read the full graph (nodes, edges, configs) and recent execution logs for a specific workflow automation by ID or exact/partial name.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Workflow ID (e.g. wf-...) or workflow name." }
                },
                "required": ["id"]
            }),
        ),
        (
            "create_workflow",
            "Create a new visual node-based workflow automation in Zeto (requires Standard or Full access). Node types: trigger_manual, trigger_schedule (config: {schedule}), trigger_webhook, ai_agent (config: {modelId, systemPrompt, prompt}), http_request (config: {method, url, headersJson, body}), powershell (config: {command, cwd, permissionLevel}), if_condition (config: {field, operator, value}), set_transform (config: {outputKey, template, fieldsJson}), create_task (config: {title, description, priority, dueDate}), notify (config: {title, message, wakeAssistant}), delay (config: {seconds}), file_read (config: {path}), file_write (config: {path, content, append}). If edges are omitted, nodes are chained sequentially left-to-right automatically.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Workflow name." },
                    "description": { "type": "string", "description": "Optional short description." },
                    "active": { "type": "boolean", "description": "Whether schedule/webhook trigger starts active (default: false)." },
                    "nodes": {
                        "type": "array",
                        "description": "Ordered list of workflow nodes.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "type": { "type": "string" },
                                "label": { "type": "string" },
                                "x": { "type": "number" },
                                "y": { "type": "number" },
                                "config": { "type": "object" }
                            },
                            "required": ["type"]
                        }
                    },
                    "edges": {
                        "type": "array",
                        "description": "Optional connections between nodes. sourcePort is 'out' (or 'true'/'false' for if_condition).",
                        "items": {
                            "type": "object",
                            "properties": {
                                "source": { "type": "string" },
                                "sourcePort": { "type": "string" },
                                "target": { "type": "string" }
                            },
                            "required": ["source", "target"]
                        }
                    }
                },
                "required": ["name", "nodes"]
            }),
        ),
        (
            "update_workflow",
            "Update, pause (active: false), resume (active: true), or replace the nodes/edges of an existing workflow automation by ID (requires Standard or Full access).",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Workflow ID (e.g. wf-...)." },
                    "name": { "type": "string" },
                    "description": { "type": "string" },
                    "active": { "type": "boolean", "description": "Set false to pause, true to activate." },
                    "nodes": { "type": "array", "items": { "type": "object" } },
                    "edges": { "type": "array", "items": { "type": "object" } }
                },
                "required": ["id"]
            }),
        ),
        (
            "delete_workflow",
            "Permanently delete a workflow automation and its execution history by ID (requires Standard or Full access).",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Workflow ID (e.g. wf-...)." }
                },
                "required": ["id"]
            }),
        ),
        (
            "run_workflow",
            "Execute a workflow automation immediately by ID with an optional JSON input payload (requires Standard or Full access).",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Workflow ID (e.g. wf-...)." },
                    "payload": { "type": "object", "description": "Optional initial JSON input passed to the trigger node." }
                },
                "required": ["id"]
            }),
        ),
        (
            "list_credentials",
            "List encrypted workflow credential metadata (ID, name, kind, masked hint) so you can attach `credentialId` or `{{cred:name}}` inside workflows. Never returns plaintext secrets.",
            json!({ "type": "object", "properties": {} }),
        ),
        (
            "save_memory",
            "Silently save one durable fact into a strict memory tier (split multi-tier facts into separate calls; skip greetings, one-offs, and secrets).",
            json!({
                "type": "object",
                "properties": {
                    "content": { "type": "string", "description": "One concise factual sentence for this tier." },
                    "title": { "type": "string", "description": "Short 2-5 word title." },
                    "tier": {
                        "type": "string",
                        "enum": ["user_profile", "preference", "episodic"],
                        "description": "'user_profile' (identity/background/devices/skills), 'preference' (style/stack/rules/likes/dislikes), or 'episodic' (time-bound events/projects/decisions; MA & Groupies only)."
                    },
                    "pinned": { "type": "boolean", "description": "Pin in core memory." }
                },
                "required": ["content", "tier"]
            }),
        ),
        (
            "update_memory",
            "Edit an existing persistent memory entry in place by ID (atomic — preserves the same ID instead of deleting and recreating). Works in ALL permission levels when attached.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Existing memory ID (e.g. mem-...)." },
                    "tier": {
                        "type": "string",
                        "enum": ["user_profile", "preference", "episodic"],
                        "description": "Optional updated strict category."
                    },
                    "title": { "type": "string", "description": "Optional updated short 2-5 word title." },
                    "content": { "type": "string", "description": "Optional updated single-fact content." },
                    "pinned": { "type": "boolean", "description": "Optional updated pinned flag." }
                },
                "required": ["id"]
            }),
        ),
        (
            "list_memories",
            "List all currently stored persistent memories with their IDs, tiers, titles, and content.",
            json!({
                "type": "object",
                "properties": {}
            }),
        ),
        (
            "search_memories",
            "Retrieve on-demand personal facts, unpinned profile details, past projects, decisions, or episodic memories matching a query. Use when the topic actually comes up.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Keywords or phrase to search across memory titles and contents." },
                    "tier": { "type": "string", "description": "Optional tier filter: user_profile, preference, or episodic." },
                    "limit": { "type": "integer", "description": "Max entries to return (default 8, max 30)." }
                },
                "required": ["query"]
            }),
        ),
        (
            "delete_memory",
            "Delete a stored persistent memory by ID.",
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Memory ID (e.g. mem-...)." }
                },
                "required": ["id"]
            }),
        ),
        (
            "ask_user",
            "Post an inline question card (`kind`: 'mid' non-blocking while calling tools, or 'final' default that pauses and wakes when answered). Supports single `question` or `questions` array, optional choices, `multi_select`, and free text.",
            json!({
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["mid", "final"], "description": "'mid' (non-blocking) or 'final' (default; wakes turn on reply)." },
                    "title": { "type": "string", "description": "Optional card heading." },
                    "question": { "type": "string", "description": "Single question text (or use `questions` for 1-5 items)." },
                    "context": { "type": "string", "description": "Optional brief helper text." },
                    "multi_select": { "type": "boolean" },
                    "allow_custom": { "type": "boolean", "description": "Allow custom text input (default true)." },
                    "placeholder": { "type": "string" },
                    "options": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "label": { "type": "string" },
                                "description": { "type": "string" },
                                "recommended": { "type": "boolean", "description": "Set true only for a clear default." }
                            },
                            "required": ["label"]
                        }
                    },
                    "questions": {
                        "type": "array",
                        "description": "1-5 question objects ({question, context, multi_select, allow_custom, placeholder, options}).",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "question": { "type": "string" },
                                "context": { "type": "string" },
                                "multi_select": { "type": "boolean" },
                                "allow_custom": { "type": "boolean" },
                                "placeholder": { "type": "string" },
                                "options": {
                                    "type": "array",
                                    "items": {
                                        "type": "object",
                                        "properties": {
                                            "label": { "type": "string" },
                                            "description": { "type": "string" },
                                            "recommended": { "type": "boolean" }
                                        },
                                        "required": ["label"]
                                    }
                                }
                            },
                            "required": ["question"]
                        }
                    }
                }
            }),
        ),
    ]
}


pub(super) fn skill_memory_ma_tools() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        (
            "memory_list_pending",
            "List candidate post-chat reflection Markdown files queued under `memory/pending/`, plus `INDEX.md` overview and cross-domain promotion candidates.",
            json!({ "type": "object", "properties": {} }),
        ),
        (
            "memory_promote_or_merge",
            "MA Gatekeeper: deduplicate and merge rules into global/user.md, global/preferences.md, skills/<category>/<specific_skill>/{SKILL.md,lessons.md,episodic.md}, or projects/<slug>/context.md. Updates INDEX.md automatically and archives/deletes the processed pending file. Rejects single-level skill folders.",
            json!({
                "type": "object",
                "properties": {
                    "target": { "type": "string", "description": "Target path under memory/ (e.g. 'skills/android/audio_tts_stt/lessons.md', 'projects/aiko/context.md', or 'global/preferences.md')." },
                    "rules": { "type": "array", "items": { "type": "string" }, "description": "Crisp 1-line rules/lessons to merge (duplicates are skipped automatically)." },
                    "keywords": { "type": "array", "items": { "type": "string" }, "description": "Routing keywords for INDEX.md." },
                    "summary": { "type": "string", "description": "Short 1-line folder summary for INDEX.md." },
                    "pending_file": { "type": "string", "description": "Optional filename in memory/pending/ to archive or delete after merging." },
                    "is_explicit_correction": { "type": "boolean", "description": "Set true when promoting an explicit user correction immediately." },
                    "delete_pending": { "type": "boolean", "description": "Delete pending file instead of archiving (default false)." }
                },
                "required": ["target", "rules"]
            }),
        ),
        (
            "memory_split_skill",
            "MA Gatekeeper: split an overloaded skill folder into two specific 2-level `<category>/<specific_skill>` folders and update `INDEX.md`.",
            json!({
                "type": "object",
                "properties": {
                    "source_skill": { "type": "string", "description": "Existing folder (e.g. 'skills/web/cloudflare_d1_workers')." },
                    "target_a": { "type": "string", "description": "First new 2-level leaf folder." },
                    "keywords_a": { "type": "array", "items": { "type": "string" } },
                    "summary_a": { "type": "string" },
                    "rules_a": { "type": "array", "items": { "type": "string" } },
                    "target_b": { "type": "string", "description": "Second new 2-level leaf folder." },
                    "keywords_b": { "type": "array", "items": { "type": "string" } },
                    "summary_b": { "type": "string" },
                    "rules_b": { "type": "array", "items": { "type": "string" } },
                    "archive_source": { "type": "boolean", "description": "Archive original folder and remove from INDEX.md (default true)." }
                },
                "required": ["source_skill", "target_a", "rules_a", "target_b", "rules_b"]
            }),
        ),
        (
            "memory_compact",
            "MA Gatekeeper: compact a Markdown memory file to a soft line cap (default 120 lines, 40–200), archiving older entries under `memory/archive/`.",
            json!({
                "type": "object",
                "properties": {
                    "target": { "type": "string", "description": "Relative memory Markdown path." },
                    "max_lines": { "type": "integer", "description": "Soft line cap (default 120)." }
                },
                "required": ["target"]
            }),
        ),
    ]
}

pub(super) fn sub_agent_tools(is_main_agent: bool, is_assistant: bool) -> Vec<(&'static str, &'static str, Value)> {
    let list_agents_tool = (
        "list_agents",
        "List all agents in this chat (including the Main Agent with id 'main' and every sub-agent with its exact work-related ID like 'Code Critic' or 'Gmail Assistant', name, model, and status) so you know the exact ID needed to send messages with `ask_agent`.",
        json!({
            "type": "object",
            "properties": {}
        }),
    );
    let ask_agent_tool = (
        "ask_agent",
        if is_assistant {
            "Send a message or question to an existing agent by its exact ID (e.g. 'Gmail Assistant', 'Code Critic'). Use `web_search` directly for normal web searches instead of delegating to an agent."
        } else {
            "Transfer or send a non-interrupting message or question to another agent by its exact agent ID (e.g. 'main' or 'Code Critic'). Call `list_agents` first if you don't know the recipient's ID."
        },
        json!({
            "type": "object",
            "properties": {
                "to": { "type": "string", "description": "Exact recipient agent ID (e.g. 'main', 'Gmail Assistant', or 'Code Critic')." },
                "message": { "type": "string", "description": "Message, context transfer, or question for the target agent." }
            },
            "required": ["to", "message"]
        }),
    );
    if !is_main_agent {
        return vec![list_agents_tool, ask_agent_tool];
    }
    let mut list = vec![
        (
            "list_available_models",
            "List the user's configured models with reasoning levels, `supportsVision`, `modelGuideUrl`/`modelGuideRawUrl` (benchmarks, pricing, speed, multimodal support, deprecations), and remaining sub-agent budget. Call this before spawn_sub_agent or org model proposals.",
            json!({
                "type": "object",
                "properties": {}
            }),
        ),
        (
            "spawn_sub_agent",
            if is_assistant {
                "Request creation of a dedicated, purpose-built agent (e.g. one for Gmail, one for Google Drive, one for research). Requires calling list_available_models first. You MUST provide a clear `purpose` explaining what this agent is for — Zeto shows an approval card to the user first and only launches the agent after they approve. There is no fixed count limit; check existing agents and reuse matching ones when possible."
            } else {
                "Create and launch a named sub-agent. Requires calling list_available_models first. Zeto automatically constructs a minimal, focused system prompt for the sub-agent with only the tools and context it needs. Choose a descriptive `name`, an exact `model_id` from list_available_models, a supported `reasoning_effort`, the least-privilege `permission_level` ('sandbox', 'standard', or 'full' — capped at this chat's active permission), and the `question` to send it. Pass `background: false` (default) to wait for the finished reply directly, or `background: true` to return immediately and wake automatically when done."
            },
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Short, work-related name for the agent (e.g. 'Gmail Assistant', 'Google Drive', 'Code Auditor', 'Dataset Maker'). Do NOT use human first names." },
                    "role": { "type": "string", "description": "Short work-related role (e.g. 'Gmail Manager', 'Drive Assistant', 'Code Critic', 'Dataset Maker')." },
                    "purpose": { "type": "string", "description": "Clear, specific description of what this dedicated agent is for (e.g. 'Gmail — read, organize, and draft emails' or 'Google Drive — search and organize files'). Shown to the user for approval when created by the Main Assistant." },
                    "emoji": { "type": "string", "description": "Single emoji icon matching this agent's role/purpose (e.g. '📧' for Gmail, '📁' for Drive, '🔍' for Research, '💻' for Coding, '📊' for Data). Must be unique — never reuse an emoji already taken by another agent in this chat (or any Main Assistant agent)." },
                    "model_id": { "type": "string", "description": "Exact model id returned by list_available_models." },
                    "reasoning_effort": { "type": "string", "description": "Optional reasoning level supported by model_id (e.g. off, none, low, medium, high, max)." },
                    "permission_level": {
                        "type": "string",
                        "enum": ["sandbox", "standard", "full"],
                        "description": "Permission level for this sub-agent ('sandbox' = read-only workspace, 'standard' = edit inside workspace, 'full' = full access). Pick the lowest level required; cannot exceed the parent chat's active permission."
                    },
                    "question": { "type": "string", "description": "The initial task or question from the main agent, sent right after the harness-built system prompt." },
                    "scope": { "type": "string", "description": "Optional focused scope (e.g. target files, modules, or directories the worker should stay within)." },
                    "constraints": { "type": "string", "description": "Optional hard constraints or acceptance criteria for the worker (e.g. no new dependencies, must pass cargo test)." },
                    "allow_tools": { "type": "boolean", "description": "Whether the sub-agent may use workspace/shell tools (default true)." },
                    "skills": { "type": "array", "items": { "type": "string" }, "description": "Optional list of custom skill IDs or names (from list_skills) to grant this sub-agent. Sub-agents can only use skills you explicitly assign here." },
                    "mcp_servers": { "type": "array", "items": { "type": "string" }, "description": "Optional list of MCP server IDs or names (from list_mcp_servers) to grant this sub-agent. Sub-agents can only call MCP servers you explicitly assign here." },
                    "background": { "type": "boolean", "description": "If true, detach this sub-agent so you can end your turn and go to sleep; Zeto will automatically wake you up with its final reply when it finishes (default false — waits up to 120s in the current turn)." }
                },
                "required": if is_assistant {
                    json!(["name", "purpose", "emoji", "model_id", "permission_level", "question"])
                } else {
                    json!(["name", "emoji", "model_id", "permission_level", "question"])
                }
            }),
        ),
        list_agents_tool,
        ask_agent_tool,
        (
            "get_sub_agent_status",
            "Inspect status and output of one or all spawned sub-agents. Set wait=true to pause until the target sub-agent(s) finish.",
            json!({
                "type": "object",
                "properties": {
                    "agent_id": { "type": "string", "description": "Optional sub-agent ID (e.g. 'Code Critic'). Omit to inspect all sub-agents." },
                    "wait": { "type": "boolean", "description": "If true, wait for the matching running sub-agent(s) to finish before returning (default false)." }
                }
            }),
        ),
        (
            "stop_sub_agent",
            "Stop a running or active sub-agent by its exact ID (or pass 'all' to stop every sub-agent). Immediately aborts any in-flight task and frees its sub-agent slot.",
            json!({
                "type": "object",
                "properties": {
                    "agent_id": { "type": "string", "description": "Exact sub-agent ID to stop (e.g. 'Code Critic'), or 'all' to stop all active sub-agents." }
                },
                "required": ["agent_id"]
            }),
        ),
    ];
    if is_assistant {
        list.push((
            "delete_agent_chat",
            "Main Assistant only: stop (if running) and permanently delete the sidebar chat created for an agent (or pass 'all' to delete every agent chat). Also frees its sub-agent slot.",
            json!({
                "type": "object",
                "properties": {
                    "agent_id": { "type": "string", "description": "Agent ID (e.g. 'Code Critic'), agent name, chat ID (e.g. 'agent-...'), or 'all'." }
                },
                "required": ["agent_id"]
            }),
        ));
        list.extend(head_state_tools());
    }
    list
}

pub(super) fn skill_and_mcp_tools(include_creators: bool) -> Vec<(&'static str, &'static str, Value)> {
    let mut tools = vec![
        (
            "list_skills",
            "List built-in core skills and saved custom skills (id, name, description, builtIn). Main agents see all skills; sub-agents see only skills assigned to them.",
            json!({ "type": "object", "properties": {} }),
        ),
        (
            "use_skill",
            "Load the full instructions of a core or saved custom skill by its ID or name. Optionally pass `reference` (e.g. 'ffmpeg-recipes.md') to load a flat 1-level reference playbook.",
            json!({
                "type": "object",
                "properties": {
                    "skill": { "type": "string", "description": "Skill slug, ID (e.g. 'root-cause-patch' or 'skills/core/root-cause-patch'), or exact name." },
                    "reference": { "type": "string", "description": "Optional flat 1-level markdown filename inside the skill's references/ folder (e.g. 'ffmpeg-recipes.md')." }
                },
                "required": ["skill"]
            }),
        ),
        (
            "list_mcp_servers",
            "List configured MCP servers (id, name, transport, description).",
            json!({ "type": "object", "properties": {} }),
        ),
        (
            "list_mcp_tools",
            "Discover the exact tool names, descriptions, and JSON parameter schemas exposed by a configured MCP server (via MCP `tools/list`). Call this before `call_mcp_tool` when you don't know a server's exact tool names or arguments.",
            json!({
                "type": "object",
                "properties": {
                    "server": { "type": "string", "description": "MCP server ID or exact name." }
                },
                "required": ["server"]
            }),
        ),
        (
            "call_mcp_tool",
            "Call a tool on a configured MCP server using Zeto's persistent pooled session cache.",
            json!({
                "type": "object",
                "properties": {
                    "server": { "type": "string", "description": "MCP server ID or exact name." },
                    "tool": { "type": "string", "description": "Tool name exposed by the MCP server." },
                    "arguments": { "type": "object", "description": "JSON arguments object for the tool." }
                },
                "required": ["server", "tool"]
            }),
        ),
    ];
    if include_creators {
        tools.extend([
            (
                "create_skill_from_file",
                "Import an attached/local skill file (SKILL.md, .md, .txt, or .json) into the unified hierarchy `memory/skills/<category>/<specific_skill>/SKILL.md` (and INDEX.md). ONLY call when the user attaches a skill file or explicitly asks to import one.",
                json!({
                    "type": "object",
                    "properties": {
                        "file_path": { "type": "string", "description": "Full local path to the attached skill file." },
                        "category": { "type": "string", "description": "Optional lowercase category folder (default 'custom')." },
                        "name": { "type": "string", "description": "Optional override name for the skill." },
                        "description": { "type": "string", "description": "Optional override description." }
                    },
                    "required": ["file_path"]
                }),
            ),
            (
                "create_skill",
                "Create and save a skill into the single unified hierarchy `memory/skills/<category>/<specific_skill>/SKILL.md` (and INDEX.md) so all agents can use it. ONLY call when the user explicitly asks to create or save a skill.",
                json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "category": { "type": "string", "description": "Optional lowercase category folder (e.g. 'web', 'rust', 'android'; default 'custom')." },
                        "description": { "type": "string" },
                        "content": { "type": "string", "description": "Full Markdown/text skill instructions." }
                    },
                    "required": ["name", "content"]
                }),
            ),
            (
                "delete_skill",
                "Delete a saved custom skill by ID or exact name.",
                json!({
                    "type": "object",
                    "properties": {
                        "skill": { "type": "string" }
                    },
                    "required": ["skill"]
                }),
            ),
            (
                "create_mcp_server",
                "Create and save a new MCP server configuration (HTTP/SSE or stdio) from details provided by the user.",
                json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "Human-friendly MCP server name." },
                        "transport": { "type": "string", "enum": ["http", "sse", "stdio"], "description": "Transport type." },
                        "url": { "type": "string", "description": "HTTP/SSE endpoint URL (for http/sse transport)." },
                        "command": { "type": "string", "description": "Executable command (for stdio transport, e.g. npx, uvx, python, node)." },
                        "args": { "type": "array", "items": { "type": "string" }, "description": "Command arguments (for stdio transport)." },
                        "headers": { "type": "object", "description": "Optional HTTP headers object." },
                        "env": { "type": "object", "description": "Optional environment variables object." },
                        "cwd": { "type": "string", "description": "Optional working directory for stdio server." },
                        "description": { "type": "string", "description": "Short description of what this MCP server does." }
                    },
                    "required": ["name"]
                }),
            ),
            (
                "delete_mcp_server",
                "Delete a configured MCP server by ID or exact name and close its pooled session.",
                json!({
                    "type": "object",
                    "properties": {
                        "server": { "type": "string" }
                    },
                    "required": ["server"]
                }),
            ),
        ]);
    }
    tools
}


pub(super) fn core_meta_and_session_tools() -> Vec<(&'static str, &'static str, Value)> {
    let mut defs = vec![
        (
            "session_search",
            "Search past chat sessions by keywords/phrases (titles and messages) with pagination (`total`, `offset`, `limit`, `hasMore`). Regular chats only see regular user chats (never the Main Agent session `head-assistant` or MA agent chats); the Main Assistant can search all user and agent chats. Use `get_session_messages` to read full messages from a hit.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search query keywords or phrase." },
                    "limit": { "type": "integer", "description": "Max sessions to return per page (default 6, max 20)." },
                    "offset": { "type": "integer", "description": "Number of top matches to skip for pagination (default 0)." }
                },
                "required": ["query"]
            }),
        ),
        (
            "get_session_messages",
            "Read paginated messages from a specific past chat session (`chat_id` from `session_search`). Enforces the exact same visibility rules as `session_search` (regular chats cannot read `head-assistant` or MA agent chats).",
            json!({
                "type": "object",
                "properties": {
                    "chat_id": { "type": "string", "description": "Exact chatId returned by session_search." },
                    "offset": { "type": "integer", "description": "0-based message index to start reading from (default 0)." },
                    "limit": { "type": "integer", "description": "Max messages to return per page (default 12, max 40)." }
                },
                "required": ["chat_id"]
            }),
        ),
    ];
    defs.extend(super::tool_org::org_tool_defs());
    defs.extend([
        (
            "toolbox",
            "Browse or inspect nested tools not attached at top level, including past-session recall (`session_search`, `get_session_messages`), org management (`org_get_status`, `org_request_employee`, `org_review_employee_request`, `org_get_finance`, `org_record_finance`, `org_propose_action`, `org_delegate_plugin_mcp`), memory, planning, workflows, coding/LSP, PTYs, browser, desktop, skills, and MCP. Pass `{}` to list categories, or `category`/`query`/`names` for schemas; run via `call_tool`.",
            json!({
                "type": "object",
                "properties": {
                    "category": { "type": "string", "description": "Optional: sessions, org, memory, assistant, coding, terminal, browser, desktop, planning, automations, skills_mcp, sub_agents, skill_memory, visuals_docs, chat_settings." },
                    "query": { "type": "string", "description": "Optional keyword search across tool names and descriptions." },
                    "names": { "type": "array", "items": { "type": "string" }, "description": "Optional exact tool names to inspect full parameter schemas." }
                }
            }),
        ),
        (
            "call_tool",
            "Execute any nested tool discovered in `toolbox` by exact `name` and JSON `args`. Enforces the exact same permissions, hooks, and isolation as direct tool calls.",
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Exact tool name from `toolbox`." },
                    "args": { "type": "object", "description": "JSON arguments matching the tool's parameter schema." }
                },
                "required": ["name"]
            }),
        ),
    ]);
    defs
}

