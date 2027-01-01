use crate::browser::BrowserService;
use crate::db::{now_date_label, now_local_stamp, now_time_label, ZetoDb};
use crate::{credentials, docs, hooks, powershell, skills, workflows};
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod agent_assistant;
mod agent_comm;
mod agent_spawn;
mod background_runs;
mod context_hygiene;
mod ephemeral;
mod helpers;
pub(crate) mod model_catalog;
mod output_limits;
mod project_instructions;
mod prompts;
mod provider_stream;
mod providers;
mod questions;
mod retry;
mod round_policy;
mod stream_filters;
mod sub_agent_dispatch;
mod sub_agent_loop;
mod tool_browser;
mod tool_coding;
mod tool_exec;
mod tool_fs;
mod tool_memory;
mod tool_org;
mod tool_planning;
mod tool_skills_mcp;
mod tools_defs;
mod tools_policy;
mod tools_providers;
mod tools_spec;
mod transcript_repair;
mod turn_runner;
mod turn_recovery;
mod turn_state;
mod turn_stream;
mod turn_stream_providers;
mod turn_support;

pub(crate) use helpers::stamp_episodic_if_needed;
pub use questions::format_user_question_reply;

pub fn prompt_size_report() -> Value {
    let assistant_bytes = ASSISTANT_PA_INSTRUCTIONS.len();
    let harness_bytes = HARNESS_INSTRUCTIONS.len();
    let mem_rules_bytes = MEMORY_TIER_RULES.len();
    let mem_rules_no_ep_bytes = MEMORY_TIER_RULES_NO_EPISODIC.len();
    let primary_spec = openai_tools_spec(true, true, true, true, true, true, false);
    let primary_bytes = primary_spec.to_string().len();
    let primary_count = primary_spec.as_array().map(|a| a.len()).unwrap_or(0);
    let ma_spec = openai_tools_spec(false, false, true, true, true, true, true);
    let ma_bytes = ma_spec.to_string().len();
    let ma_count = ma_spec.as_array().map(|a| a.len()).unwrap_or(0);
    let sub_spec = sub_agent_openai_tools_spec(true, true, true, true);
    let sub_bytes = sub_spec.to_string().len();
    let sub_count = sub_spec.as_array().map(|a| a.len()).unwrap_or(0);
    let approx_tok = |b: usize| (b + 3) / 4;
    json!({
        "ok": true,
        "prompts": {
            "assistantPa": { "bytes": assistant_bytes, "approxTokens": approx_tok(assistant_bytes) },
            "harness": { "bytes": harness_bytes, "approxTokens": approx_tok(harness_bytes) },
            "memoryTierRules": { "bytes": mem_rules_bytes, "approxTokens": approx_tok(mem_rules_bytes) },
            "memoryTierRulesNoEpisodic": { "bytes": mem_rules_no_ep_bytes, "approxTokens": approx_tok(mem_rules_no_ep_bytes) }
        },
        "toolSchemasOpenAi": {
            "chatPrimary": { "count": primary_count, "bytes": primary_bytes, "approxTokens": approx_tok(primary_bytes) },
            "assistantMain": { "count": ma_count, "bytes": ma_bytes, "approxTokens": approx_tok(ma_bytes) },
            "subAgent": { "count": sub_count, "bytes": sub_bytes, "approxTokens": approx_tok(sub_bytes) }
        },
        "totals": {
            "chatFixedApproxTokens": approx_tok(harness_bytes + mem_rules_no_ep_bytes + primary_bytes),
            "assistantFixedApproxTokens": approx_tok(assistant_bytes + mem_rules_bytes + ma_bytes)
        }
    })
}

use helpers::*;
use prompts::*;
use questions::*;
use stream_filters::*;
use tools_spec::*;

#[derive(Clone, Debug, PartialEq, Eq)]
enum ChatMemoryScope {
    Blocked,
    Assistant,
    NormalChat,
    GroupieDefault(String),
    GroupieIndividual(String),
}

#[derive(Default, Clone, Copy)]
pub struct StreamMetrics {
    pub thinking_duration_ms: u64,
    pub answer_duration_ms: u64,
    pub thinking_tokens: u64,
    pub answer_tokens: u64,
    /// The turn failed part-way: the reply holds the partial work and the error.
    pub interrupted: bool,
}

#[derive(Clone)]
pub struct PendingOAuth {
    pub connection_id: String,
    pub verifier: String,
    pub callback_url: String,
}

#[derive(Clone)]
pub struct QueuedQuestionReply {
    pub question_id: String,
    pub status: String,
    pub answers: Value,
    pub formatted_block: String,
    pub summary: String,
}

#[derive(Clone)]
pub struct SubAgentRecord {
    pub id: String,
    pub name: String,
    pub emoji: String,
    pub model_id: String,
    pub reasoning_effort: String,
    pub permission_level: String,
    pub status: String,
    pub system_prompt: String,
    pub question: String,
    pub reply: String,
    pub error: Option<String>,
    pub steps: Vec<Value>,
    pub messages: Vec<Value>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub duration_ms: Option<u64>,
    pub background: bool,
    pub chat_id: Option<String>,
    pub compact_summary: Option<Value>,
    pub assigned_skills: Vec<String>,
    pub assigned_mcp_servers: Vec<String>,
}

impl SubAgentRecord {
    pub fn from_json(v: &Value) -> Option<Self> {
        let id = v.get("id").and_then(|x| x.as_str())?.trim().to_string();
        if id.is_empty() {
            return None;
        }
        let name = v
            .get("name")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| id.clone());
        let raw_status = v.get("status").and_then(|x| x.as_str()).unwrap_or("done");
        let background = v.get("background").and_then(|x| x.as_bool()).unwrap_or(false);
        let status = raw_status.to_string();
        Some(Self {
            id,
            name,
            emoji: v.get("emoji").and_then(|x| x.as_str()).unwrap_or("").trim().to_string(),
            model_id: v.get("modelId").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            reasoning_effort: v.get("reasoningEffort").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            permission_level: v.get("permissionLevel").and_then(|x| x.as_str()).unwrap_or("sandbox").to_string(),
            status,
            system_prompt: v.get("systemPrompt").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            question: v.get("question").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            reply: v.get("reply").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            error: v.get("error").and_then(|x| x.as_str()).map(|s| s.to_string()),
            steps: v.get("steps").and_then(|x| x.as_array()).cloned().unwrap_or_default(),
            messages: v.get("messages").and_then(|x| x.as_array()).cloned().unwrap_or_default(),
            started_at: v.get("startedAt").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            finished_at: v.get("finishedAt").and_then(|x| x.as_str()).map(|s| s.to_string()),
            duration_ms: v.get("durationMs").and_then(|x| x.as_u64()),
            background,
            chat_id: v
                .get("chatId")
                .and_then(|x| x.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            compact_summary: v
                .get("compactSummary")
                .filter(|x| x.is_object())
                .cloned(),
            assigned_skills: v
                .get("assignedSkills")
                .and_then(|x| x.as_array())
                .map(|arr| arr.iter().filter_map(|i| i.as_str().map(ToString::to_string)).collect())
                .unwrap_or_default(),
            assigned_mcp_servers: v
                .get("assignedMcpServers")
                .and_then(|x| x.as_array())
                .map(|arr| arr.iter().filter_map(|i| i.as_str().map(ToString::to_string)).collect())
                .unwrap_or_default(),
        })
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "emoji": if self.emoji.is_empty() { Value::Null } else { json!(self.emoji) },
            "modelId": self.model_id,
            "reasoningEffort": if self.reasoning_effort.is_empty() { Value::Null } else { json!(self.reasoning_effort) },
            "permissionLevel": self.permission_level,
            "status": self.status,
            "systemPrompt": self.system_prompt,
            "question": self.question,
            "reply": self.reply,
            "error": self.error,
            "steps": self.steps,
            "messages": self.messages,
            "startedAt": self.started_at,
            "finishedAt": self.finished_at,
            "durationMs": self.duration_ms,
            "background": self.background,
            "chatId": self.chat_id,
            "compactSummary": self.compact_summary,
            "assignedSkills": self.assigned_skills,
            "assignedMcpServers": self.assigned_mcp_servers,
        })
    }
}

#[derive(Clone)]
pub struct BackgroundRun {
    pub id: String,
    pub chat_id: String,
    pub name: String,
    pub command: String,
    pub cwd: String,
    pub log_path: String,
    pub on_complete: String,
    pub wake_on_complete: bool,
    pub status: String,
    pub exit_code: Option<i32>,
    pub pid: Option<u32>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub duration_ms: Option<u64>,
    pub output_tail: String,
    pub abort_handle: Option<tokio::task::AbortHandle>,
}

impl BackgroundRun {
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "chatId": self.chat_id,
            "name": self.name,
            "command": self.command,
            "cwd": self.cwd,
            "logPath": self.log_path,
            "onComplete": self.on_complete,
            "wakeOnComplete": self.wake_on_complete,
            "status": self.status,
            "exitCode": self.exit_code,
            "startedAt": self.started_at,
            "finishedAt": self.finished_at,
            "durationMs": self.duration_ms,
            "outputTail": self.output_tail
        })
    }
}

#[derive(Clone)]
pub struct ActiveTurnState {
    pub user_prompt: String,
    pub max_sub_agents: usize,
    pub compact_size_tokens: u64,
    pub agent_character: String,
    pub listed_models: bool,
    pub recent_steps: Vec<String>,
    pub partial_reply_tail: String,
    pub btw_entries: Vec<Value>,
    pub user_questions: Vec<Value>,
    pub pending_approvals: Vec<Value>,
    pub queued_question_replies: Vec<QueuedQuestionReply>,
    pub queued_btw: Vec<String>,
    pub active_question_summary: Option<String>,
    pub sub_agents: Vec<SubAgentRecord>,
    pub sub_agent_handles: HashMap<String, tokio::task::AbortHandle>,
    pub queued_agent_updates: Vec<String>,
    pub sub_agent_notify: Arc<tokio::sync::Notify>,
    pub pending_compaction: Option<(usize, Value)>,
}

#[derive(Clone)]
pub struct LlmService {
    pub db: ZetoDb,
    pub browser: BrowserService,
    pub http: Client,
    /// For non-streamed Claude requests with large output limits.
    http_patient: Client,
    pub events_tx: tokio::sync::broadcast::Sender<Value>,
    pub pending_oauth: Arc<Mutex<HashMap<String, PendingOAuth>>>,
    pub active_turns: Arc<Mutex<HashMap<String, ActiveTurnState>>>,
    pub detached_sub_agents: Arc<Mutex<HashMap<String, tokio::task::AbortHandle>>>,
    pub background_runs: Arc<Mutex<HashMap<String, BackgroundRun>>>,
    pub pending_wakes: Arc<Mutex<Vec<Value>>>,
    pub pty: crate::pty_sessions::PtyManager,
    retry_policy: retry::RetryPolicy,
}

impl LlmService {
    pub fn new(
        db: ZetoDb,
        browser: BrowserService,
        events_tx: tokio::sync::broadcast::Sender<Value>,
    ) -> Self {
        let client = |read_timeout_secs: u64| {
            Client::builder()
                .connect_timeout(Duration::from_secs(20))
                .read_timeout(Duration::from_secs(read_timeout_secs))
                .pool_idle_timeout(Duration::from_secs(20))
                .tcp_keepalive(Duration::from_secs(30))
                .http1_only()
                .build()
                .unwrap_or_else(|_| Client::new())
        };
        let http = client(120);
        // A non-streamed reply is silent until it is fully generated.
        let http_patient = client(600);
        Self {
            db,
            browser,
            http,
            http_patient,
            events_tx,
            pending_oauth: Arc::new(Mutex::new(HashMap::new())),
            active_turns: Arc::new(Mutex::new(HashMap::new())),
            detached_sub_agents: Arc::new(Mutex::new(HashMap::new())),
            background_runs: Arc::new(Mutex::new(HashMap::new())),
            pending_wakes: Arc::new(Mutex::new(Vec::new())),
            pty: crate::pty_sessions::PtyManager::default(),
            retry_policy: retry::RetryPolicy::default(),
        }
    }
}

#[cfg(test)]
mod agent_loop_tests;
#[cfg(test)]
mod tests;
