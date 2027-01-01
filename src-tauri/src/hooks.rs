use crate::db::ZetoDb;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

const KV_KEY: &str = "lifecycle_hooks";
const DEFAULT_TIMEOUT_MS: u64 = 5_000;
const MIN_TIMEOUT_MS: u64 = 250;
const MAX_TIMEOUT_MS: u64 = 30_000;
const MAX_OUTPUT_CHARS: usize = 1_500;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LifecycleHook {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub event: String,
    #[serde(default)]
    pub matcher: String,
    pub command: String,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_timeout_ms() -> u64 {
    DEFAULT_TIMEOUT_MS
}

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Default)]
pub struct PreToolOutcome {
    pub blocked: bool,
    pub reason: Option<String>,
    pub hook_name: Option<String>,
    pub updated_args: Option<Value>,
}

#[derive(Debug, Clone, Default)]
pub struct HookRunNote {
    pub hook: String,
    pub ok: bool,
    pub message: String,
}

pub fn normalize_event(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pretooluse" | "pre_tool_use" | "pre-tool-use" => Some("PreToolUse"),
        "posttooluse" | "post_tool_use" | "post-tool-use" => Some("PostToolUse"),
        "onstop" | "on_stop" | "on-stop" | "stop" => Some("OnStop"),
        _ => None,
    }
}

pub fn normalize_hook(raw: &Value) -> Result<LifecycleHook, String> {
    let event_raw = raw.get("event").and_then(|v| v.as_str()).unwrap_or("");
    let event = normalize_event(event_raw)
        .ok_or_else(|| format!("Invalid hook event '{event_raw}'. Use PreToolUse, PostToolUse, or OnStop."))?;
    let command = raw
        .get("command")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if command.is_empty() {
        return Err("Hook command cannot be empty.".to_string());
    }
    let id = raw
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("hook-{}", uuid::Uuid::new_v4().simple()));
    let name = raw
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(80).collect())
        .unwrap_or_else(|| format!("{event} hook"));
    let matcher = raw
        .get("matcher")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .take(200)
        .collect();
    let timeout_ms = raw
        .get("timeoutMs")
        .or_else(|| raw.get("timeout_ms"))
        .and_then(|v| v.as_u64())
        .unwrap_or(DEFAULT_TIMEOUT_MS)
        .clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS);
    let enabled = raw.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
    Ok(LifecycleHook {
        id,
        name,
        event: event.to_string(),
        matcher,
        command,
        timeout_ms,
        enabled,
    })
}

pub fn list_saved_hooks(db: &ZetoDb) -> Vec<LifecycleHook> {
    db.get_kv(KV_KEY)
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .map(|arr| arr.iter().filter_map(|item| normalize_hook(item).ok()).collect())
        .unwrap_or_default()
}

pub fn save_hooks(db: &ZetoDb, hooks: &[LifecycleHook]) -> Result<(), String> {
    let val = serde_json::to_value(hooks).map_err(|e| e.to_string())?;
    db.set_kv(KV_KEY, &val)
}

/// Optional workspace-scoped hooks loaded from `<workspace>/.zeto/hooks.json`.
/// Only loads when the workspace path has been explicitly trusted by the user in `trusted_hook_workspaces`.
pub fn is_workspace_hooks_trusted(db: &ZetoDb, workspace: Option<&str>) -> bool {
    let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let norm = ws.replace('\\', "/").trim_end_matches('/').to_ascii_lowercase();
    db.get_kv("trusted_hook_workspaces")
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .map(|arr| {
            arr.iter().any(|item| {
                item.as_str()
                    .map(|s| s.replace('\\', "/").trim_end_matches('/').to_ascii_lowercase() == norm)
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

pub fn load_workspace_hooks(workspace: Option<&str>) -> Vec<LifecycleHook> {
    let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    let path = Path::new(ws).join(".zeto").join("hooks.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let arr_opt = parsed
        .as_array()
        .or_else(|| parsed.get("hooks").and_then(|v| v.as_array()));
    arr_opt
        .map(|arr| {
            arr.iter()
                .filter_map(|item| normalize_hook(item).ok())
                .collect()
        })
        .unwrap_or_default()
}

fn collect_matching_hooks(
    db: &ZetoDb,
    workspace: Option<&str>,
    event: &str,
    tool_name: Option<&str>,
) -> Vec<LifecycleHook> {
    let mut out = Vec::new();
    let ws_hooks = if is_workspace_hooks_trusted(db, workspace) {
        load_workspace_hooks(workspace)
    } else {
        Vec::new()
    };
    for h in list_saved_hooks(db).into_iter().chain(ws_hooks) {
        if !h.enabled || h.event != event {
            continue;
        }
        if let Some(t) = tool_name {
            if !matches_tool(&h.matcher, t) {
                continue;
            }
        }
        out.push(h);
    }
    out
}

pub fn matches_tool(matcher: &str, tool_name: &str) -> bool {
    let m = matcher.trim();
    if m.is_empty() || m == "*" {
        return true;
    }
    for part in m.split('|').map(str::trim).filter(|s| !s.is_empty()) {
        if part == "*" || part.eq_ignore_ascii_case(tool_name) {
            return true;
        }
        if part.contains('*') {
            if glob_match_ci(part, tool_name) {
                return true;
            }
        }
    }
    false
}

fn glob_match_ci(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let t: Vec<char> = text.to_ascii_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut match_i) = (None::<usize>, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == t[ti] || p[pi] == '?') {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            match_i = ti;
            pi += 1;
        } else if let Some(sp) = star {
            pi = sp + 1;
            match_i += 1;
            ti = match_i;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn clip(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let head: String = trimmed.chars().take(max_chars).collect();
        format!("{head}…")
    }
}

async fn exec_hook_command(
    hook: &LifecycleHook,
    payload: &Value,
    workspace: Option<&str>,
    chat_id: &str,
    tool_name: Option<&str>,
) -> Result<(i32, String, String), String> {
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("powershell.exe");
        c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &hook.command]);
        #[cfg(windows)]
        c.creation_flags(CREATE_NO_WINDOW);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", &hook.command]);
        c
    };
    if let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) {
        if Path::new(ws).is_dir() {
            cmd.current_dir(ws);
        }
    }
    cmd.env("ZETO_HOOK_EVENT", &hook.event)
        .env("ZETO_HOOK_NAME", &hook.name)
        .env("ZETO_HOOK_CHAT_ID", chat_id)
        .env("ZETO_HOOK_WORKSPACE", workspace.unwrap_or(""));
    if let Some(t) = tool_name {
        cmd.env("ZETO_HOOK_TOOL", t);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd.spawn().map_err(|e| format!("Failed to spawn hook '{}': {e}", hook.name))?;
    if let Some(mut stdin) = child.stdin.take() {
        let bytes = serde_json::to_vec(payload).unwrap_or_default();
        let _ = stdin.write_all(&bytes).await;
        let _ = stdin.shutdown().await;
    }
    let timeout = Duration::from_millis(hook.timeout_ms.clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS));
    let output = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .map_err(|_| format!("Hook '{}' timed out after {}ms", hook.name, hook.timeout_ms))?
        .map_err(|e| format!("Hook '{}' failed: {e}", hook.name))?;
    let code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    Ok((code, stdout, stderr))
}

#[derive(Debug, PartialEq)]
pub enum PreDecision {
    Allow(Option<Value>),
    Block(String),
}

/// Parses a `PreToolUse` hook result.
/// - Exit code `2` blocks the tool call (stderr or stdout is used as the reason).
/// - Exit code `0` allows unless stdout JSON contains `allow: false` or `decision: "block"`;
///   stdout JSON may also return `args` / `updatedArgs` (an object) to patch tool arguments.
/// - Other non-zero exit codes fail open unless stdout JSON explicitly blocks.
pub fn parse_pre_hook_decision(code: i32, stdout: &str, stderr: &str, hook_name: &str) -> PreDecision {
    let parsed_json = serde_json::from_str::<Value>(stdout.trim()).ok();
    if let Some(ref obj) = parsed_json {
        let explicit_block = obj.get("allow").and_then(|v| v.as_bool()) == Some(false)
            || obj
                .get("decision")
                .and_then(|v| v.as_str())
                .map(|s| s.eq_ignore_ascii_case("block") || s.eq_ignore_ascii_case("deny"))
                .unwrap_or(false);
        if explicit_block {
            let reason = obj
                .get("reason")
                .or_else(|| obj.get("message"))
                .or_else(|| obj.get("error"))
                .and_then(|v| v.as_str())
                .map(|s| clip(s, MAX_OUTPUT_CHARS))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Blocked by PreToolUse hook '{hook_name}'."));
            return PreDecision::Block(reason);
        }
        if code == 0 {
            let updated = obj
                .get("updatedArgs")
                .or_else(|| obj.get("args"))
                .filter(|v| v.is_object())
                .cloned();
            return PreDecision::Allow(updated);
        }
    }
    if code == 2 {
        let msg = if !stderr.trim().is_empty() {
            clip(stderr, MAX_OUTPUT_CHARS)
        } else if !stdout.trim().is_empty() {
            clip(stdout, MAX_OUTPUT_CHARS)
        } else {
            format!("Blocked by PreToolUse hook '{hook_name}' (exit code 2).")
        };
        return PreDecision::Block(msg);
    }
    PreDecision::Allow(None)
}

#[allow(clippy::too_many_arguments)]
pub async fn run_pre_tool_use(
    db: &ZetoDb,
    events_tx: &tokio::sync::broadcast::Sender<Value>,
    chat_id: &str,
    agent_id: Option<&str>,
    tool_name: &str,
    args: &Value,
    workspace: Option<&str>,
    permission_level: &str,
) -> PreToolOutcome {
    let hooks = collect_matching_hooks(db, workspace, "PreToolUse", Some(tool_name));
    if hooks.is_empty() {
        return PreToolOutcome::default();
    }
    let mut current_args = args.clone();
    let mut args_changed = false;
    for hook in hooks {
        let payload = json!({
            "event": "PreToolUse",
            "chatId": chat_id,
            "agentId": agent_id,
            "tool": tool_name,
            "args": current_args,
            "workspace": workspace.unwrap_or(""),
            "permissionLevel": permission_level
        });
        match exec_hook_command(&hook, &payload, workspace, chat_id, Some(tool_name)).await {
            Ok((code, stdout, stderr)) => {
                match parse_pre_hook_decision(code, &stdout, &stderr, &hook.name) {
                    PreDecision::Block(reason) => {
                        let _ = events_tx.send(json!({
                            "type": "hook_event",
                            "event": "PreToolUse",
                            "hook": hook.name,
                            "tool": tool_name,
                            "ok": false,
                            "blocked": true,
                            "message": reason
                        }));
                        return PreToolOutcome {
                            blocked: true,
                            reason: Some(reason),
                            hook_name: Some(hook.name),
                            updated_args: None,
                        };
                    }
                    PreDecision::Allow(maybe_args) => {
                        if let Some(next) = maybe_args {
                            current_args = next;
                            args_changed = true;
                        }
                        let _ = events_tx.send(json!({
                            "type": "hook_event",
                            "event": "PreToolUse",
                            "hook": hook.name,
                            "tool": tool_name,
                            "ok": code == 0,
                            "blocked": false,
                            "message": if code == 0 { String::new() } else { clip(&stderr, 300) }
                        }));
                    }
                }
            }
            Err(err) => {
                let _ = events_tx.send(json!({
                    "type": "hook_event",
                    "event": "PreToolUse",
                    "hook": hook.name,
                    "tool": tool_name,
                    "ok": false,
                    "blocked": false,
                    "message": err
                }));
            }
        }
    }
    PreToolOutcome {
        blocked: false,
        reason: None,
        hook_name: None,
        updated_args: if args_changed { Some(current_args) } else { None },
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn run_post_tool_use(
    db: &ZetoDb,
    events_tx: &tokio::sync::broadcast::Sender<Value>,
    chat_id: &str,
    agent_id: Option<&str>,
    tool_name: &str,
    args: &Value,
    result: &Value,
    duration_ms: u64,
    workspace: Option<&str>,
) -> Vec<HookRunNote> {
    let hooks = collect_matching_hooks(db, workspace, "PostToolUse", Some(tool_name));
    if hooks.is_empty() {
        return Vec::new();
    }
    let ok = result.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
    let payload = json!({
        "event": "PostToolUse",
        "chatId": chat_id,
        "agentId": agent_id,
        "tool": tool_name,
        "args": args,
        "result": result,
        "ok": ok,
        "durationMs": duration_ms,
        "workspace": workspace.unwrap_or("")
    });
    let mut notes = Vec::new();
    for hook in hooks {
        match exec_hook_command(&hook, &payload, workspace, chat_id, Some(tool_name)).await {
            Ok((code, stdout, stderr)) => {
                let msg = if let Ok(obj) = serde_json::from_str::<Value>(stdout.trim()) {
                    obj.get("additionalContext")
                        .or_else(|| obj.get("note"))
                        .or_else(|| obj.get("message"))
                        .and_then(|v| v.as_str())
                        .map(|s| clip(s, MAX_OUTPUT_CHARS))
                        .unwrap_or_default()
                } else if !stdout.trim().is_empty() {
                    clip(&stdout, MAX_OUTPUT_CHARS)
                } else if code != 0 && !stderr.trim().is_empty() {
                    clip(&stderr, MAX_OUTPUT_CHARS)
                } else {
                    String::new()
                };
                let _ = events_tx.send(json!({
                    "type": "hook_event",
                    "event": "PostToolUse",
                    "hook": hook.name,
                    "tool": tool_name,
                    "ok": code == 0,
                    "blocked": false,
                    "message": msg
                }));
                if !msg.is_empty() || code != 0 {
                    notes.push(HookRunNote {
                        hook: hook.name,
                        ok: code == 0,
                        message: if msg.is_empty() {
                            format!("Exited with code {code}")
                        } else {
                            msg
                        },
                    });
                }
            }
            Err(err) => {
                let _ = events_tx.send(json!({
                    "type": "hook_event",
                    "event": "PostToolUse",
                    "hook": hook.name,
                    "tool": tool_name,
                    "ok": false,
                    "blocked": false,
                    "message": err
                }));
                notes.push(HookRunNote {
                    hook: hook.name,
                    ok: false,
                    message: err,
                });
            }
        }
    }
    notes
}

pub fn spawn_on_stop(
    db: ZetoDb,
    events_tx: tokio::sync::broadcast::Sender<Value>,
    chat_id: String,
    reason: &'static str,
    reply_preview: String,
    workspace: Option<String>,
) {
    let hooks = collect_matching_hooks(&db, workspace.as_deref(), "OnStop", None);
    if hooks.is_empty() {
        return;
    }
    tokio::spawn(async move {
        let payload = json!({
            "event": "OnStop",
            "chatId": chat_id,
            "reason": reason,
            "replyPreview": clip(&reply_preview, 800),
            "workspace": workspace.as_deref().unwrap_or("")
        });
        for hook in hooks {
            match exec_hook_command(&hook, &payload, workspace.as_deref(), &chat_id, None).await {
                Ok((code, stdout, stderr)) => {
                    let msg = if code == 0 {
                        clip(&stdout, 400)
                    } else {
                        clip(if stderr.trim().is_empty() { &stdout } else { &stderr }, 400)
                    };
                    let _ = events_tx.send(json!({
                        "type": "hook_event",
                        "event": "OnStop",
                        "hook": hook.name,
                        "ok": code == 0,
                        "blocked": false,
                        "message": msg
                    }));
                }
                Err(err) => {
                    let _ = events_tx.send(json!({
                        "type": "hook_event",
                        "event": "OnStop",
                        "hook": hook.name,
                        "ok": false,
                        "blocked": false,
                        "message": err
                    }));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_matcher_handles_wildcards_and_pipes() {
        assert!(matches_tool("", "read_file"));
        assert!(matches_tool("*", "browser_click"));
        assert!(matches_tool("browser_*", "browser_snapshot"));
        assert!(!matches_tool("browser_*", "read_file"));
        assert!(matches_tool("write_file|edit_file", "edit_file"));
        assert!(matches_tool("write_file | edit_file", "WRITE_FILE"));
        assert!(!matches_tool("write_file|edit_file", "grep_search"));
    }

    #[test]
    fn pre_hook_decision_parses_allow_block_and_updated_args() {
        assert_eq!(parse_pre_hook_decision(0, "", "", "h"), PreDecision::Allow(None));
        assert_eq!(
            parse_pre_hook_decision(0, r#"{"updatedArgs":{"path":"b.rs"}}"#, "", "h"),
            PreDecision::Allow(Some(json!({"path": "b.rs"})))
        );
        assert_eq!(
            parse_pre_hook_decision(0, r#"{"allow":false,"reason":"nope"}"#, "", "h"),
            PreDecision::Block("nope".to_string())
        );
        assert_eq!(
            parse_pre_hook_decision(0, r#"{"decision":"block","message":"stop"}"#, "", "h"),
            PreDecision::Block("stop".to_string())
        );
        assert_eq!(
            parse_pre_hook_decision(2, "", "denied by policy", "h"),
            PreDecision::Block("denied by policy".to_string())
        );
        // Non-zero exit other than 2 fails open unless stdout JSON blocks
        assert_eq!(parse_pre_hook_decision(1, "", "script crash", "h"), PreDecision::Allow(None));
    }

    #[test]
    fn normalize_hook_validates_event_and_command() {
        assert!(normalize_hook(&json!({"event": "pre_tool_use", "command": "echo ok"})).is_ok());
        assert_eq!(
            normalize_hook(&json!({"event": "on-stop", "command": "echo done"})).unwrap().event,
            "OnStop"
        );
        assert!(normalize_hook(&json!({"event": "unknown", "command": "echo ok"})).is_err());
        assert!(normalize_hook(&json!({"event": "PostToolUse", "command": "   "})).is_err());
    }
}
