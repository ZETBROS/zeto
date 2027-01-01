use super::*;

impl LlmService {
    pub fn active_runs_summary_for_chat(&self, chat_id: &str) -> Option<String> {
        let map = self.background_runs.lock().unwrap_or_else(|e| e.into_inner());
        let lines: Vec<String> = map
            .values()
            .filter(|r| r.chat_id == chat_id && r.status == "running")
            .map(|r| format!("- `{}` — {} (started {}, log: {})", r.id, r.name, r.started_at, r.log_path))
            .collect();
        if lines.is_empty() {
            None
        } else {
            Some(format!(
                "[Active Background Runs (will wake you automatically when finished)]\n{}",
                lines.join("\n")
            ))
        }
    }

    pub(super) fn start_background_run_tool(
        &self,
        chat_id: &str,
        args: &Value,
        workspace_path: Option<&str>,
        permission_level: &str,
    ) -> (Value, Value) {
        let command = args
            .get("command")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if command.is_empty() {
            return (
                json!({ "ok": false, "error": "Provide a non-empty PowerShell `command` to run." }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": "Background run failed",
                    "detail": "Missing command",
                    "duration": "0ms"
                }),
            );
        }
        let cwd_arg = args.get("cwd").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty());
        let effective_cwd = powershell::resolve_valid_cwd(cwd_arg, workspace_path);
        let ws_root = workspace_path.unwrap_or(&effective_cwd);
        if let Err(reason) = powershell::check_permission(&command, permission_level, &effective_cwd, ws_root) {
            return (
                json!({ "ok": false, "blocked": true, "error": reason }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Blocked background run: `{}`", command.chars().take(52).collect::<String>()),
                    "detail": reason,
                    "duration": "0ms"
                }),
            );
        }
        let run_id = format!("run-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
        let name = args
            .get("name")
            .or_else(|| args.get("label"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(80).collect::<String>())
            .unwrap_or_else(|| command.chars().take(48).collect::<String>());
        let on_complete = args
            .get("on_complete")
            .or_else(|| args.get("onComplete"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let wake_on_complete = args
            .get("wake_on_complete")
            .or_else(|| args.get("wakeOnComplete"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let timeout_secs = args
            .get("timeout_seconds")
            .or_else(|| args.get("timeoutSeconds"))
            .and_then(|v| v.as_u64())
            .unwrap_or(14_400)
            .clamp(5, 86_400);
        let log_path_buf = powershell::runs_dir(&self.db).join(format!("{run_id}.log"));
        let log_path = log_path_buf.to_string_lossy().to_string();
        let started_at = now_time_label();

        let rec = BackgroundRun {
            id: run_id.clone(),
            chat_id: chat_id.to_string(),
            name: name.clone(),
            command: command.clone(),
            cwd: effective_cwd.clone(),
            log_path: log_path.clone(),
            on_complete: on_complete.clone(),
            wake_on_complete,
            status: "running".to_string(),
            exit_code: None,
            pid: None,
            started_at: started_at.clone(),
            finished_at: None,
            duration_ms: None,
            output_tail: String::new(),
            abort_handle: None,
        };
        let initial_snap = rec.to_json();
        {
            let mut map = self.background_runs.lock().unwrap_or_else(|e| e.into_inner());
            map.insert(run_id.clone(), rec);
            // Keep recent history bounded to 64 finished runs
            if map.len() > 64 {
                let remove_ids: Vec<String> = map
                    .iter()
                    .filter(|(_, r)| r.status != "running")
                    .map(|(k, _)| k.clone())
                    .take(map.len() - 64)
                    .collect();
                for k in remove_ids {
                    map.remove(&k);
                }
            }
        }
        let _ = self.events_tx.send(json!({
            "type": "background_run_updated",
            "run": initial_snap,
            "runs": self.list_background_runs()
        }));

        let llm_clone = self.clone();
        let rid = run_id.clone();
        let cid = chat_id.to_string();
        let rname = name.clone();
        let rcmd = command.clone();
        let rcwd = effective_cwd.clone();
        let rlog = log_path_buf.clone();
        let ron_complete = on_complete.clone();

        let jh = tokio::spawn(async move {
            use std::io::Write;
            use tokio::io::AsyncReadExt;

            let started = Instant::now();
            let shell = powershell::detect_shell();
            let mut cmd = tokio::process::Command::new(&shell.exe);
            #[cfg(windows)]
            {
                let wrapped = format!(
                    "$ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[System.Text.Encoding]::UTF8; {rcmd}"
                );
                cmd.args(["-NoLogo", "-NoProfile", "-Command", &wrapped]);
                const CREATE_NO_WINDOW: u32 = 0x08000000;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }
            #[cfg(not(windows))]
            {
                cmd.args(["-c", &rcmd]);
            }
            cmd.current_dir(&rcwd)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            let spawn_res = cmd.spawn();
            let (final_status, exit_code, final_tail) = match spawn_res {
                Err(e) => ("failed".to_string(), Some(1), format!("Failed to spawn shell: {e}")),
                Ok(mut child) => {
                    let child_pid = child.id();
                    {
                        let mut map = llm_clone.background_runs.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(r) = map.get_mut(&rid) {
                            r.pid = child_pid;
                        }
                    }
                    let log_file = std::fs::File::create(&rlog).ok();
                    let sink = Arc::new(Mutex::new((log_file, String::new())));
                    let append_chunk = |sink_ref: &Arc<Mutex<(Option<std::fs::File>, String)>>, bytes: &[u8]| {
                        let chunk = String::from_utf8_lossy(bytes);
                        let mut guard = sink_ref.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(ref mut f) = guard.0 {
                            let _ = f.write_all(bytes);
                            let _ = f.flush();
                        }
                        guard.1.push_str(&chunk);
                        if guard.1.len() > 24_000 {
                            let keep_from = guard.1.len() - 16_000;
                            let mut idx = keep_from;
                            while idx < guard.1.len() && !guard.1.is_char_boundary(idx) {
                                idx += 1;
                            }
                            guard.1.drain(..idx);
                        }
                    };
                    let stdout_opt = child.stdout.take();
                    let stderr_opt = child.stderr.take();
                    let sink_out = sink.clone();
                    let out_task = tokio::spawn(async move {
                        if let Some(mut so) = stdout_opt {
                            let mut buf = [0u8; 4096];
                            while let Ok(n) = so.read(&mut buf).await {
                                if n == 0 { break; }
                                append_chunk(&sink_out, &buf[..n]);
                            }
                        }
                    });
                    let sink_err = sink.clone();
                    let err_task = tokio::spawn(async move {
                        if let Some(mut se) = stderr_opt {
                            let mut buf = [0u8; 4096];
                            while let Ok(n) = se.read(&mut buf).await {
                                if n == 0 { break; }
                                append_chunk(&sink_err, &buf[..n]);
                            }
                        }
                    });

                    let wait_res = tokio::time::timeout(Duration::from_secs(timeout_secs), child.wait()).await;
                    let (st_str, code_opt) = match wait_res {
                        Ok(Ok(exit_st)) => {
                            let code = exit_st.code().unwrap_or(if exit_st.success() { 0 } else { 1 });
                            (if exit_st.success() { "done" } else { "failed" }.to_string(), Some(code))
                        }
                        Ok(Err(_)) => ("failed".to_string(), Some(1)),
                        Err(_) => {
                            if let Some(p) = child_pid {
                                powershell::kill_process_tree(p);
                            }
                            let _ = child.kill().await;
                            ("timed_out".to_string(), Some(124))
                        }
                    };
                    let _ = tokio::time::timeout(Duration::from_secs(3), out_task).await;
                    let _ = tokio::time::timeout(Duration::from_secs(3), err_task).await;
                    let mut tail = sink.lock().unwrap_or_else(|e| e.into_inner()).1.clone();
                    if st_str == "timed_out" {
                        tail.push_str(&format!("\n[Timed out after {timeout_secs}s]"));
                    }
                    let clipped: String = if tail.chars().count() > 6000 {
                        let skip = tail.chars().count() - 6000;
                        format!("…(truncated earlier output; full log at {})…\n{}", rlog.display(), tail.chars().skip(skip).collect::<String>())
                    } else {
                        tail
                    };
                    (st_str, code_opt, clipped)
                }
            };

            let elapsed_ms = started.elapsed().as_millis() as u64;
            let done_lbl = now_time_label();
            let (should_wake, snap_opt) = {
                let mut map = llm_clone.background_runs.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(r) = map.get_mut(&rid) {
                    if r.status == "stopped" {
                        (false, None)
                    } else {
                        r.status = final_status.clone();
                        r.exit_code = exit_code;
                        r.pid = None;
                        r.abort_handle = None;
                        r.finished_at = Some(done_lbl);
                        r.duration_ms = Some(elapsed_ms);
                        r.output_tail = final_tail.clone();
                        (r.wake_on_complete, Some(r.to_json()))
                    }
                } else {
                    (false, None)
                }
            };
            if let Some(snap) = snap_opt {
                let _ = llm_clone.events_tx.send(json!({
                    "type": "background_run_updated",
                    "run": snap,
                    "runs": llm_clone.list_background_runs()
                }));
                if should_wake {
                    let dur_label = format_short_duration((elapsed_ms / 1000).max(1) as i64);
                    let code_label = exit_code.map(|c| c.to_string()).unwrap_or_else(|| "unknown".to_string());
                    let note_line = if ron_complete.is_empty() {
                        String::new()
                    } else {
                        format!("\nYour follow-up note: {ron_complete}")
                    };
                    let body = format!(
                        "[Background Run Finished: {rname} (`{rid}`)]\n\
                         Status: {final_status} | Exit code: {code_label} | Duration: {dur_label}\n\
                         Log file: {}{note_line}\n\n\
                         Output tail:\n```\n{}\n```\n\n\
                         (Your background run just completed and automatically woke you up. Summarize the outcome or continue the next step for the user.)",
                        rlog.display(),
                        if final_tail.trim().is_empty() { "(no output)" } else { final_tail.trim() }
                    );
                    llm_clone.emit_silent_wake(&format!("run-wake-{rid}"), &format!("Run finished: {rname}"), &cid, &body);
                }
            }
        });
        {
            let mut map = self.background_runs.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(r) = map.get_mut(&run_id) {
                r.abort_handle = Some(jh.abort_handle());
            }
        }

        let res = json!({
            "ok": true,
            "runId": run_id,
            "name": name,
            "status": "running",
            "cwd": effective_cwd,
            "logPath": log_path,
            "timeoutSeconds": timeout_secs,
            "wakeOnComplete": wake_on_complete,
            "note": "Running detached in the background. You can end your turn now (go to sleep, costing 0 tokens) — you will be automatically woken up with the exit code, duration, log path, and output tail when it finishes. Do NOT poll or sleep in PowerShell."
        });
        let step = json!({
            "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
            "kind": "command",
            "label": format!("Started background run: {name}"),
            "detail": format!("{run_id} · wake on finish"),
            "duration": "0ms"
        });
        (res, step)
    }

    pub(super) fn get_background_run_tool(&self, chat_id: &str, args: &Value) -> (Value, Value) {
        let filter = args
            .get("run_id")
            .or_else(|| args.get("runId"))
            .or_else(|| args.get("id"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let map = self.background_runs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(rid) = filter {
            if let Some(r) = map.get(rid) {
                let mut v = r.to_json();
                // For a still-running job, read tail of log file on disk for live progress
                if r.status == "running" {
                    if let Ok(bytes) = std::fs::read(&r.log_path) {
                        let start = bytes.len().saturating_sub(6000);
                        let tail = String::from_utf8_lossy(&bytes[start..]).to_string();
                        if let Some(obj) = v.as_object_mut() {
                            obj.insert("outputTail".into(), json!(tail));
                        }
                    }
                }
                return (
                    json!({ "ok": true, "run": v }),
                    json!({
                        "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                        "kind": "command",
                        "label": format!("Checked background run: {}", r.name),
                        "detail": format!("{rid} · {}", r.status),
                        "duration": "0ms"
                    }),
                );
            }
            return (
                json!({ "ok": false, "error": format!("No background run found with ID '{rid}'.") }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Checked background run: {rid}"),
                    "detail": "Not found",
                    "duration": "0ms"
                }),
            );
        }
        let runs: Vec<Value> = map
            .values()
            .filter(|r| r.chat_id == chat_id)
            .map(BackgroundRun::to_json)
            .collect();
        let count = runs.len();
        (
            json!({ "ok": true, "count": count, "runs": runs }),
            json!({
                "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                "kind": "command",
                "label": "Checked background runs",
                "detail": format!("{count} run{}", if count == 1 { "" } else { "s" }),
                "duration": "0ms"
            }),
        )
    }

    pub(super) fn stop_background_run_tool(&self, chat_id: &str, args: &Value) -> (Value, Value) {
        let target = args
            .get("run_id")
            .or_else(|| args.get("runId"))
            .or_else(|| args.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if target.is_empty() {
            return (
                json!({ "ok": false, "error": "Provide `run_id` (or 'all') to stop." }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": "Stop background run failed",
                    "detail": "Missing run_id",
                    "duration": "0ms"
                }),
            );
        }
        let ids: Vec<String> = if target.eq_ignore_ascii_case("all") {
            let map = self.background_runs.lock().unwrap_or_else(|e| e.into_inner());
            map.values()
                .filter(|r| r.chat_id == chat_id && r.status == "running")
                .map(|r| r.id.clone())
                .collect()
        } else {
            vec![target.to_string()]
        };
        let mut stopped = Vec::new();
        for rid in ids {
            if self.stop_background_run_by_id(&rid).is_some() {
                stopped.push(rid);
            }
        }
        if stopped.is_empty() {
            return (
                json!({ "ok": false, "error": format!("No running background run matched '{target}'.") }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Stopped background run: {target}"),
                    "detail": "Not found or already finished",
                    "duration": "0ms"
                }),
            );
        }
        let joined = stopped.join(", ");
        (
            json!({ "ok": true, "stopped": stopped }),
            json!({
                "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                "kind": "command",
                "label": format!("Stopped background run: {joined}"),
                "detail": "Process terminated",
                "duration": "0ms"
            }),
        )
    }

    pub(super) fn read_head_state_tool(&self, chat_id: &str) -> (Value, Value) {
        if chat_id != "head-assistant" {
            return (
                json!({ "ok": false, "blocked": true, "error": "Only the Main Assistant can access the PA State Card." }),
                json!({ "id": format!("step-{}", uuid::Uuid::new_v4().simple()), "kind": "tool", "label": "Blocked: read_head_state", "detail": "", "duration": "0ms" }),
            );
        }
        let state = self.db.get_head_state().unwrap_or_else(|_| {
            json!({ "northStar": "", "decisions": [], "checklist": [], "updatedAt": "" })
        });
        (
            json!({ "ok": true, "headState": state }),
            json!({
                "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                "kind": "tool",
                "label": "Read state card",
                "detail": "",
                "duration": "0ms"
            }),
        )
    }

    pub(super) fn update_head_state_tool(&self, chat_id: &str, args: &Value) -> (Value, Value) {
        if chat_id != "head-assistant" {
            return (
                json!({ "ok": false, "blocked": true, "error": "Only the Main Assistant can update the PA State Card." }),
                json!({ "id": format!("step-{}", uuid::Uuid::new_v4().simple()), "kind": "tool", "label": "Blocked: update_head_state", "detail": "", "duration": "0ms" }),
            );
        }
        let mut cur = self.db.get_head_state().unwrap_or_else(|_| {
            json!({ "northStar": "", "decisions": [], "checklist": [], "updatedAt": "" })
        });
        if let Some(m) = cur.as_object_mut() {
            if let Some(ns) = args.get("north_star").or_else(|| args.get("northStar")).and_then(|v| v.as_str()) {
                m.insert("northStar".into(), json!(ns));
            }
            if let Some(dec) = args.get("decisions").and_then(|v| v.as_array()) {
                m.insert("decisions".into(), Value::Array(dec.clone()));
            }
            if let Some(chk) = args.get("checklist").and_then(|v| v.as_array()) {
                m.insert("checklist".into(), Value::Array(chk.clone()));
            }
        }
        match self.db.save_head_state(&cur) {
            Ok(saved) => {
                let _ = self.events_tx.send(json!({
                    "type": "head_state_updated",
                    "headState": saved
                }));
                (
                    json!({ "ok": true, "headState": saved }),
                    json!({
                        "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                        "kind": "tool",
                        "label": "Updated state card",
                        "detail": "",
                        "duration": "0ms"
                    }),
                )
            }
            Err(e) => (
                json!({ "ok": false, "error": e }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": "Update state card failed",
                    "detail": "",
                    "duration": "0ms"
                }),
            ),
        }
    }

    pub(super) fn set_assistant_voice_tool(&self, chat_id: &str, args: &Value) -> (Value, Value) {
        if chat_id != "head-assistant" {
            return (
                json!({ "ok": false, "blocked": true, "error": "Only the Main Assistant can change its voice." }),
                json!({ "id": format!("step-{}", uuid::Uuid::new_v4().simple()), "kind": "tool", "label": "Blocked: set_assistant_voice", "detail": "", "duration": "0ms" }),
            );
        }
        let requested = args
            .get("voice")
            .or_else(|| args.get("voiceId"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let Some(voice) = crate::tts::find_voice(requested) else {
            return (
                json!({
                    "ok": false,
                    "error": format!("Unknown voice '{requested}'. Choose one of: Juniper, Marlowe, Everly, Trevor, Russell, Preston.")
                }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": "Voice change failed",
                    "detail": requested,
                    "duration": "0ms"
                }),
            );
        };
        let reason = args.get("reason").and_then(|v| v.as_str()).unwrap_or("").trim();
        let mut cur = self.db.get_assistant().unwrap_or_else(|_| json!({}));
        if let Some(m) = cur.as_object_mut() {
            m.insert("voiceId".into(), json!(voice.id));
        }
        match self.db.save_assistant(&cur) {
            Ok(_) => {
                let installed = crate::tts::is_installed(&self.db.data_dir);
                let _ = self.events_tx.send(json!({
                    "type": "assistant_voice_updated",
                    "voiceId": voice.id,
                    "voiceName": voice.name,
                }));
                (
                    json!({
                        "ok": true,
                        "voiceId": voice.id,
                        "voiceName": voice.name,
                        "gender": voice.gender,
                        "description": voice.description,
                        "installed": installed,
                    }),
                    json!({
                        "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                        "kind": "tool",
                        "label": format!("Switched voice to {}", voice.name),
                        "detail": if reason.is_empty() { voice.gender } else { reason },
                        "duration": "0ms"
                    }),
                )
            }
            Err(e) => (
                json!({ "ok": false, "error": e }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": "Voice change failed",
                    "detail": e,
                    "duration": "0ms"
                }),
            ),
        }
    }

    pub(super) fn voice_call_control_tool(&self, chat_id: &str, action: &str, args: &Value) -> (Value, Value) {
        if chat_id != "head-assistant" {
            return (
                json!({ "ok": false, "blocked": true, "error": "Only the Main Assistant can start or end voice calls." }),
                json!({ "id": format!("step-{}", uuid::Uuid::new_v4().simple()), "kind": "tool", "label": format!("Blocked: {action}_voice_call"), "detail": "", "duration": "0ms" }),
            );
        }
        let reason = args.get("reason").and_then(|v| v.as_str()).unwrap_or("").trim();
        let _ = self.events_tx.send(json!({
            "type": "assistant_call_control",
            "action": action,
            "reason": reason,
        }));
        let label = if action == "start" { "Starting voice call" } else { "Ending voice call" };
        (
            json!({
                "ok": true,
                "action": action,
                "status": if action == "start" { "call_start_requested" } else { "call_end_requested" },
            }),
            json!({
                "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                "kind": "tool",
                "label": label,
                "detail": reason,
                "duration": "0ms"
            }),
        )
    }

}
