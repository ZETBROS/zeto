//! Shared tool-round policy for every provider loop (main turns and sub-agents):
//! how many rounds a turn may run, when it must stop early, and the runaway guard
//! that replaces a spend cap for repeated identical tool calls.

use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

pub(super) const DEFAULT_MAIN_TOOL_ROUNDS: usize = 60;
pub(super) const DEFAULT_SUB_AGENT_TOOL_ROUNDS: usize = 30;
/// Voice calls are latency sensitive, so they never run longer than this.
pub(super) const VOICE_CALL_TOOL_ROUNDS: usize = 8;
pub(super) const MIN_TOOL_ROUNDS: usize = 4;
pub(super) const MAX_TOOL_ROUNDS: usize = 200;

/// UI-settings keys (`PATCH /api/settings`) that override the defaults.
pub(super) const MAIN_ROUNDS_SETTING: &str = "maxToolRounds";
pub(super) const SUB_AGENT_ROUNDS_SETTING: &str = "maxSubAgentToolRounds";

const REPEAT_NUDGE_AT: u32 = 3;
const REPEAT_STOP_AT: u32 = 5;

pub(super) const EMPTY_CLOSING_REPLY: &str =
    "Stopped at the tool-round limit before a closing answer was produced.";

fn configured_rounds(ui_settings: &Value, key: &str, default: usize) -> usize {
    let raw = ui_settings.get(key).and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
    });
    match raw {
        Some(n) => usize::try_from(n)
            .unwrap_or(MAX_TOOL_ROUNDS)
            .clamp(MIN_TOOL_ROUNDS, MAX_TOOL_ROUNDS),
        None => default,
    }
}

/// Total model rounds for a main turn, including the closing no-tools round.
pub(super) fn main_turn_rounds(ui_settings: &Value, voice_call: bool) -> usize {
    let rounds = configured_rounds(ui_settings, MAIN_ROUNDS_SETTING, DEFAULT_MAIN_TOOL_ROUNDS);
    if voice_call {
        rounds.min(VOICE_CALL_TOOL_ROUNDS)
    } else {
        rounds
    }
}

/// Total model rounds for a sub-agent run, including the closing no-tools round.
pub(super) fn sub_agent_rounds(ui_settings: &Value) -> usize {
    configured_rounds(ui_settings, SUB_AGENT_ROUNDS_SETTING, DEFAULT_SUB_AGENT_TOOL_ROUNDS)
}

#[cfg(test)]
thread_local! {
    /// Per-thread pause override so tests never flip the process-wide flag.
    pub(super) static TEST_EMERGENCY_PAUSE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) fn emergency_paused() -> bool {
    #[cfg(test)]
    if TEST_EMERGENCY_PAUSE.with(std::cell::Cell::get) {
        return true;
    }
    crate::tool_cache::is_emergency_paused()
}

/// Why a running turn must not start another round or tool call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Halt {
    Stopped,
    Paused,
}

impl Halt {
    pub(super) fn check(stopped: bool) -> Option<Self> {
        if stopped {
            Some(Self::Stopped)
        } else if emergency_paused() {
            Some(Self::Paused)
        } else {
            None
        }
    }

    pub(super) fn note(self) -> &'static str {
        match self {
            Self::Stopped => "Stopped before finishing.",
            Self::Paused => "Emergency pause is active, so no further tools were run. Resume to continue.",
        }
    }
}

/// A visible harness notice. The `step-notice-` id prefix keeps these out of
/// tool-progress and fallback-model decisions.
pub(super) fn notice_step(label: &str, detail: &str) -> Value {
    json!({
        "id": format!("step-notice-{}", uuid::Uuid::new_v4().simple()),
        "kind": "tool",
        "label": label,
        "detail": detail,
        "duration": "0ms"
    })
}

/// Unwraps `call_tool` so the policy sees the tool that actually runs.
pub(super) fn effective_call<'a>(name: &'a str, args: &'a Value) -> (&'a str, &'a Value) {
    if name != "call_tool" {
        return (name, args);
    }
    let inner = args
        .get("name")
        .or_else(|| args.get("tool"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let inner_args = args
        .get("args")
        .or_else(|| args.get("arguments"))
        .unwrap_or(args);
    (inner, inner_args)
}

/// Calls that legitimately return the same thing repeatedly while something else
/// is still working.
fn is_polling_call(name: &str, args: &Value) -> bool {
    let (name, args) = effective_call(name, args);
    let lower_arg = |key: &str| {
        args.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase()
    };
    match name {
        "get_sub_agent_status" | "get_background_run" | "browser_wait" | "pty_read"
        | "list_agents" => true,
        "computer_action" => matches!(lower_arg("action").as_str(), "wait" | "sleep"),
        "run_powershell" => {
            let cmd = lower_arg("command");
            cmd.contains("start-sleep") || cmd.contains("wait-") || cmd.starts_with("sleep ")
        }
        "call_mcp_tool" => {
            let tool = format!("{} {}", lower_arg("tool"), lower_arg("tool_name"));
            ["wait", "poll", "status"].iter().any(|k| tool.contains(k))
        }
        _ => false,
    }
}

/// Stable rendering with sorted keys and without per-run noise (timings, temp paths).
fn canonical(value: &Value, out: &mut String) {
    const VOLATILE: &[&str] = &["durationMs", "duration", "elapsedMs", "timestamp", "savedPath", "_hookNotes"];
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().filter(|k| !VOLATILE.contains(&k.as_str())).collect();
            keys.sort();
            out.push('{');
            for key in keys {
                out.push_str(&format!("{key:?}:"));
                canonical(&map[key], out);
                out.push(',');
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for item in items {
                canonical(item, out);
                out.push(',');
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

fn round_signature(calls: &[(String, Value)], results: &[Value]) -> u64 {
    let mut entries: Vec<String> = calls
        .iter()
        .zip(results)
        .map(|((name, args), result)| {
            let mut s = format!("{name}\u{1}");
            canonical(args, &mut s);
            s.push('\u{1}');
            canonical(result, &mut s);
            s
        })
        .collect();
    entries.sort();
    let mut hasher = DefaultHasher::new();
    entries.hash(&mut hasher);
    hasher.finish()
}

/// What the harness has to tell the model (and user) after a round of tools.
pub(super) struct RoundNotice {
    pub note: String,
    pub step: Value,
}

/// Per-turn round budget plus the repeated-call guard.
pub(super) struct ToolRounds {
    max: usize,
    last_signature: Option<u64>,
    streak: u32,
    runaway: bool,
}

impl ToolRounds {
    pub(super) fn new(max: usize) -> Self {
        Self { max, last_signature: None, streak: 0, runaway: false }
    }

    pub(super) fn max(&self) -> usize {
        self.max
    }

    /// The last round of the budget, and the round after a runaway loop, get no tools.
    pub(super) fn allows_tools(&self, round: usize) -> bool {
        !self.runaway && round + 1 < self.max
    }

    /// Record the tools that just ran in `round` and decide whether to warn the model.
    pub(super) fn after_tools(
        &mut self,
        round: usize,
        calls: &[(String, Value)],
        results: &[Value],
    ) -> Option<RoundNotice> {
        if calls.iter().any(|(n, a)| is_polling_call(n, a)) {
            self.last_signature = None;
            self.streak = 0;
        } else {
            let signature = round_signature(calls, results);
            if self.last_signature == Some(signature) {
                self.streak += 1;
            } else {
                self.last_signature = Some(signature);
                self.streak = 1;
            }
        }
        let tool_names = calls
            .iter()
            .map(|(n, a)| effective_call(n, a).0)
            .collect::<Vec<_>>()
            .join(", ");

        if self.streak >= REPEAT_STOP_AT {
            self.runaway = true;
            return Some(RoundNotice {
                note: format!(
                    "[Zeto notice] The same tool call(s) returned identical results {} rounds in a row, so tool use is now closed for this turn. Do not call any tool. Give your closing answer: what you did, what is blocking you, and what remains.",
                    self.streak
                ),
                step: notice_step("Stopped a repeating tool loop — wrapping up", &tool_names),
            });
        }
        if round + 2 >= self.max {
            return Some(RoundNotice {
                note: format!(
                    "[Zeto notice] You have reached this turn's tool-round limit ({}). Do not call any tool. Give your closing answer: what you finished, what remains, and the next step.",
                    self.max
                ),
                step: notice_step(
                    &format!("Reached the tool-round limit ({}) — wrapping up", self.max),
                    "Send another message to continue",
                ),
            });
        }
        if self.streak == REPEAT_NUDGE_AT {
            return Some(RoundNotice {
                note: format!(
                    "[Zeto notice] You have made the same tool call(s) with identical arguments and received identical results {} rounds in a row. Repeating it will not change the outcome. Try a different approach, or stop and report what is blocking you.",
                    self.streak
                ),
                step: notice_step("Repeated identical tool calls — nudged the model", &tool_names),
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_default_override_and_clamp() {
        let none = json!({});
        assert_eq!(main_turn_rounds(&none, false), 60);
        assert_eq!(sub_agent_rounds(&none), 30);
        assert_eq!(main_turn_rounds(&none, true), VOICE_CALL_TOOL_ROUNDS);

        let set = json!({ "maxToolRounds": 90, "maxSubAgentToolRounds": "12" });
        assert_eq!(main_turn_rounds(&set, false), 90);
        assert_eq!(sub_agent_rounds(&set), 12);
        assert_eq!(main_turn_rounds(&set, true), VOICE_CALL_TOOL_ROUNDS);

        let low = json!({ "maxToolRounds": 1, "maxSubAgentToolRounds": 0 });
        assert_eq!(main_turn_rounds(&low, false), MIN_TOOL_ROUNDS);
        assert_eq!(main_turn_rounds(&low, true), MIN_TOOL_ROUNDS);
        assert_eq!(sub_agent_rounds(&low), MIN_TOOL_ROUNDS);

        let high = json!({ "maxToolRounds": 100_000, "maxSubAgentToolRounds": u64::MAX });
        assert_eq!(main_turn_rounds(&high, false), MAX_TOOL_ROUNDS);
        assert_eq!(sub_agent_rounds(&high), MAX_TOOL_ROUNDS);

        let junk = json!({ "maxToolRounds": "lots", "maxSubAgentToolRounds": -3 });
        assert_eq!(main_turn_rounds(&junk, false), 60);
        assert_eq!(sub_agent_rounds(&junk), 30);
    }

    fn call(name: &str, args: Value) -> Vec<(String, Value)> {
        vec![(name.to_string(), args)]
    }

    #[test]
    fn repeated_identical_calls_nudge_then_stop() {
        let mut rounds = ToolRounds::new(60);
        let calls = call("read_file", json!({ "path": "a.rs" }));
        let result = |ms: u64| vec![json!({ "ok": true, "content": "x", "durationMs": ms })];
        assert!(rounds.after_tools(0, &calls, &result(1)).is_none());
        assert!(rounds.after_tools(1, &calls, &result(2)).is_none());
        let nudge = rounds.after_tools(2, &calls, &result(3)).expect("nudge");
        assert!(nudge.note.contains("identical"));
        assert!(rounds.allows_tools(3));
        assert!(rounds.after_tools(3, &calls, &result(4)).is_none());
        let stop = rounds.after_tools(4, &calls, &result(5)).expect("stop");
        assert!(stop.note.contains("closed"));
        assert!(!rounds.allows_tools(5));
    }

    #[test]
    fn changing_results_args_and_polling_never_trip_the_guard() {
        let mut rounds = ToolRounds::new(60);
        let read = call("read_file", json!({ "path": "a.rs" }));
        for i in 0..20 {
            assert!(rounds.after_tools(i, &read, &[json!({ "content": i })]).is_none());
        }
        for i in 0..20 {
            let c = call("read_file", json!({ "path": format!("{i}.rs") }));
            assert!(rounds.after_tools(i, &c, &[json!({ "ok": true })]).is_none());
        }
        let polls = [
            call("get_sub_agent_status", json!({ "agentId": "a" })),
            call("call_tool", json!({ "name": "get_background_run", "args": { "id": "r" } })),
            call("run_powershell", json!({ "command": "Start-Sleep 5; Get-Content log.txt" })),
            call("computer_action", json!({ "action": "wait" })),
            call("call_mcp_tool", json!({ "server": "ci", "tool": "get_job_status" })),
        ];
        for poll in &polls {
            for i in 0..20 {
                assert!(rounds.after_tools(i, poll, &[json!({ "status": "running" })]).is_none());
            }
        }
        assert!(rounds.allows_tools(20));
    }

    #[test]
    fn last_round_has_no_tools_and_is_announced() {
        let mut rounds = ToolRounds::new(4);
        assert!(rounds.allows_tools(2));
        assert!(!rounds.allows_tools(3));
        assert!(rounds.after_tools(0, &call("a", json!({})), &[json!(1)]).is_none());
        assert!(rounds.after_tools(1, &call("b", json!({})), &[json!(1)]).is_none());
        let notice = rounds.after_tools(2, &call("c", json!({})), &[json!(1)]).expect("limit");
        assert!(notice.note.contains("limit (4)"));
        assert!(notice.step["id"].as_str().is_some_and(|id| id.starts_with("step-notice-")));
    }
}
