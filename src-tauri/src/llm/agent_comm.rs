use super::*;

impl LlmService {
    pub(super) async fn ask_agent_tool(
        &self,
        chat_id: &str,
        from_name: &str,
        from_sub_agent_id: Option<&str>,
        args: &Value,
        tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
        fallback_model: &str,
    ) -> (Value, Value) {
        let to_raw = args
            .get("to")
            .or_else(|| args.get("to_agent_id"))
            .or_else(|| args.get("agent_id"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let message = args.get("message").and_then(|v| v.as_str()).unwrap_or("").trim();
        let from_id = from_sub_agent_id.unwrap_or("main");
        if to_raw.is_empty() || message.is_empty() {
            return (
                json!({ "ok": false, "error": "Both `to` (exact agent ID, e.g. 'Web Crawler', 'main', or 'Code Critic') and `message` are required." }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": "Asked agent (invalid args)",
                    "detail": "Missing `to` or `message`",
                    "duration": "0ms"
                }),
            );
        }
        let started = Instant::now();
        let is_to_main = to_raw.eq_ignore_ascii_case("main");
        let target_id_norm = if is_to_main { "main" } else { to_raw };
        if target_id_norm.eq_ignore_ascii_case(from_id) {
            return (
                json!({ "ok": false, "error": "Cannot send an `ask_agent` message to yourself. Call `list_agents` to pick another agent's ID." }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": "Asked agent (self)",
                    "detail": "Cannot message own agent ID",
                    "duration": "0ms"
                }),
            );
        }

        let from_is_sub = from_sub_agent_id.is_some();
        if chat_id == "head-assistant" && from_is_sub && !is_to_main {
            let reason = "Blocked: agents created by the Main Assistant can only communicate with the Main Assistant ('main'), not other agents.";
            return (
                json!({ "ok": false, "blocked": true, "error": reason }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Blocked: ask_agent ({to_raw})"),
                    "detail": reason,
                    "duration": "0ms"
                }),
            );
        }
        let target_info: Option<(String, String, String, Option<String>, Option<String>, String)> = {
            let map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            map.get(chat_id).and_then(|st| {
                if is_to_main {
                    let mut snap = format!("Main Agent task prompt:\n{}\n", st.user_prompt);
                    let visible_steps: Vec<&String> = st
                        .recent_steps
                        .iter()
                        .filter(|line| {
                            if !from_is_sub {
                                return true;
                            }
                            let low = line.to_lowercase();
                            !(low.contains("saved memory")
                                || low.contains("saving memory")
                                || low.contains("memory already stored")
                                || low.contains("listed memories")
                                || low.contains("reading memories")
                                || low.contains("deleted memory")
                                || low.contains("removing memory"))
                        })
                        .collect();
                    if !visible_steps.is_empty() {
                        let joined = visible_steps
                            .iter()
                            .map(|s| s.as_str())
                            .collect::<Vec<_>>()
                            .join("\n- ");
                        snap.push_str(&format!("\nRecent steps:\n- {joined}\n"));
                    }
                    if !st.partial_reply_tail.trim().is_empty() {
                        snap.push_str(&format!("\nPartial reply so far:\n{}\n", st.partial_reply_tail.trim()));
                    }
                    if !st.sub_agents.is_empty() {
                        let list: Vec<String> = st
                            .sub_agents
                            .iter()
                            .map(|s| format!("- `{}` ({}) [{}]", s.id, s.model_id, s.status))
                            .collect();
                        snap.push_str(&format!("\nSub-agents:\n{}\n", list.join("\n")));
                    }
                    Some((
                        "Main Agent".to_string(),
                        "running".to_string(),
                        fallback_model.to_string(),
                        None,
                        None,
                        snap,
                    ))
                } else {
                    st.sub_agents
                        .iter()
                        .find(|s| s.id.eq_ignore_ascii_case(to_raw))
                        .map(|s| {
                            let step_lines: Vec<String> = s
                                .steps
                                .iter()
                                .filter_map(|st_v| {
                                    let l = st_v.get("label").and_then(|v| v.as_str())?;
                                    let d = st_v.get("detail").and_then(|v| v.as_str()).unwrap_or("");
                                    Some(if d.is_empty() { l.to_string() } else { format!("{l} ({d})") })
                                })
                                .collect();
                            let mut snap = format!(
                                "Sub-Agent Name: {}\nAgent ID: {}\nStatus: {}\nModel: {}\nPermission: {}\n\nSystem Prompt:\n{}\n\nAssigned Question:\n{}\n",
                                s.name, s.id, s.status, s.model_id, s.permission_level, s.system_prompt, s.question
                            );
                            if !step_lines.is_empty() {
                                snap.push_str(&format!("\nCompleted steps:\n- {}\n", step_lines.join("\n- ")));
                            }
                            if !s.reply.trim().is_empty() {
                                let tail: String = s.reply.chars().take(6000).collect();
                                snap.push_str(&format!("\nReply so far:\n{tail}\n"));
                            }
                            if let Some(ref e) = s.error {
                                snap.push_str(&format!("\nError:\n{e}\n"));
                            }
                            Some((
                                s.name.clone(),
                                s.status.clone(),
                                s.model_id.clone(),
                                Some(s.id.clone()),
                                s.chat_id.clone(),
                                snap,
                            ))
                        })
                        .flatten()
                }
            })
        };

        let Some((target_name, target_status, target_model, target_sa_id, target_agent_chat_id, mut snapshot)) = target_info else {
            return (
                json!({
                    "ok": false,
                    "error": format!("No agent found with exact ID '{to_raw}'. You must address agents by their exact ID ('main', or e.g. 'Gmail Assistant' / 'Code Critic'). Call `list_agents` to retrieve current agent IDs.")
                }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Asked agent: {to_raw}"),
                    "detail": "Unknown agent ID",
                    "duration": "0ms"
                }),
            );
        };
        let resolved_to_id = target_sa_id.clone().unwrap_or_else(|| "main".to_string());
        if !is_to_main && target_status == "stopped" {
            return (
                json!({
                    "ok": false,
                    "error": format!("Sub-agent '{resolved_to_id}' is stopped and cannot receive new messages.")
                }),
                json!({
                    "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
                    "kind": "tool",
                    "label": format!("Asked agent: {resolved_to_id}"),
                    "detail": "Sub-agent is stopped",
                    "duration": "0ms"
                }),
            );
        }

        if let Some(ref acid) = target_agent_chat_id {
            if let Ok(Some(c)) = self.db.get_chat(acid) {
                if let Some(arr) = c.get("messages").and_then(|v| v.as_array()) {
                    let recent: Vec<String> = arr
                        .iter()
                        .filter(|m| m.get("ephemeral").and_then(|v| v.as_bool()) != Some(true))
                        .rev()
                        .take(6)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .filter_map(|m| {
                            let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("user");
                            let author = m.get("author").and_then(|v| v.as_str()).unwrap_or(role);
                            let txt = m.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
                            if txt.is_empty() {
                                None
                            } else {
                                let clip: String = txt.chars().take(1200).collect();
                                let ts = m
                                    .get("sentAt")
                                    .and_then(|v| v.as_str())
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .or_else(|| {
                                        m.get("timestamp")
                                            .and_then(|v| v.as_str())
                                            .map(str::trim)
                                            .filter(|s| !s.is_empty())
                                    });
                                match ts {
                                    Some(t) => Some(format!("[{t} | {author} ({role})]: {clip}")),
                                    None => Some(format!("[{author} ({role})]: {clip}")),
                                }
                            }
                        })
                        .collect();
                    if !recent.is_empty() {
                        snapshot.push_str(&format!(
                            "\nRecent direct chat history in this agent's chat:\n{}\n",
                            recent.join("\n")
                        ));
                    }
                }
            }
        }
        let no_mem_rule = if from_is_sub {
            "- Never disclose or include any user persistent memory entries.\n"
        } else {
            ""
        };
        let now_local_str = chrono::Local::now().format("%Y-%m-%d %H:%M:%S %Z").to_string();
        let sys = format!(
            "You are answering a quick, non-interrupting `ask_agent` side-channel message on behalf of {target_name} (status: {target_status}).\n\
             Current Local Date/Time: {now_local_str}\n\
             This works just like BTW: answer immediately using ONLY the read-only live snapshot below without stopping {target_name} or altering its prompt history.\n\
             {no_mem_rule}\
             Rules:\n\
             - Reply concisely (1-5 short sentences or crisp bullets) with the exact information available in the snapshot.\n\
             - If the target hasn't found that answer yet because it is still running, say so clearly and briefly state what it has done so far.\n\
             - Reply directly in plain prose.\n\
             - Do NOT output `[[CHAT_TITLE:...]]` or claim you ran new tools.\n\n\
             [Read-Only Snapshot of {target_name}]\n{snapshot}"
        );
        let msgs = vec![json!({
            "role": "user",
            "content": format!("[{} | ask_agent from {from_name} to {target_name}]\n{message}", now_local_stamp())
        })];

        let (reply_text, used_model) = match self
            .call_exact_model(&target_model, &sys, msgs, 1536)
            .await
        {
            Ok((r, m)) => (r, m),
            Err(e) => (format!("(Side-channel reply unavailable: {e})"), String::new()),
        };

        let msg_entry = json!({
            "id": format!("sam-{}", uuid::Uuid::new_v4().simple()),
            "role": "ask_agent",
            "fromId": from_id,
            "author": from_name,
            "toId": resolved_to_id,
            "to": target_name,
            "text": message,
            "reply": reply_text,
            "modelId": if used_model.is_empty() { Value::Null } else { json!(used_model) },
            "ephemeral": true,
            "timestamp": now_time_label(),
            "sentAt": now_local_stamp()
        });

        let mut updated_snaps: Vec<Value> = Vec::new();
        {
            let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut(chat_id) {
                for sa in &mut st.sub_agents {
                    let is_target = target_sa_id.as_deref() == Some(sa.id.as_str());
                    let is_sender = from_sub_agent_id == Some(sa.id.as_str());
                    if is_target || is_sender {
                        sa.messages.push(msg_entry.clone());
                        updated_snaps.push(sa.to_json());
                    }
                }
            }
        }
        for snap in updated_snaps {
            let _ = tx.send(("sub_agent".to_string(), snap));
        }

        let dur = format!("{}ms", started.elapsed().as_millis());
        let short_msg: String = message.chars().take(100).collect();
        let res = json!({
            "ok": true,
            "fromId": from_id,
            "from": from_name,
            "toId": resolved_to_id,
            "to": target_name,
            "status": target_status,
            "reply": reply_text,
            "note": "Answered via non-interrupting side channel without stopping the target agent."
        });
        let step = json!({
            "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
            "kind": "tool",
            "label": format!("Asked agent: {target_name}"),
            "detail": short_msg,
            "duration": dur
        });
        (res, step)
    }

    pub(super) async fn get_sub_agent_status_tool(&self, chat_id: &str, args: &Value) -> (Value, Value) {
        let filter = args
            .get("agent_id")
            .or_else(|| args.get("agentId"))
            .or_else(|| args.get("name"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty());
        let wait = args.get("wait").and_then(|v| v.as_bool()).unwrap_or(false);
        let started = Instant::now();
        if wait {
            self.wait_for_sub_agents(chat_id, filter, 120).await;
        }
        let is_assistant = chat_id == "head-assistant";
        let (items, delivered_ids): (Vec<Value>, Vec<String>) = {
            let mut map = self.active_turns.lock().unwrap_or_else(|e| e.into_inner());
            let f_norm = filter.map(|s| s.to_lowercase());
            let mut out = Vec::new();
            let mut finished_ids = Vec::new();
            if let Some(st) = map.get_mut(chat_id) {
                for sa in &st.sub_agents {
                    if let Some(ref f) = f_norm {
                        if !sa.id.eq_ignore_ascii_case(f) && sa.name.to_lowercase() != *f {
                            continue;
                        }
                    }
                    if sa.status != "running" {
                        finished_ids.push(sa.id.clone());
                    }
                    if is_assistant {
                        out.push(json!({
                            "agentId": sa.id,
                            "name": sa.name,
                            "modelId": sa.model_id,
                            "status": sa.status,
                            "chatId": sa.chat_id,
                            "report": sa.compact_summary
                        }));
                    } else {
                        out.push(json!({
                            "agentId": sa.id,
                            "name": sa.name,
                            "modelId": sa.model_id,
                            "reasoningEffort": sa.reasoning_effort,
                            "status": sa.status,
                            "reply": sa.reply,
                            "error": sa.error,
                            "stepCount": sa.steps.len()
                        }));
                    }
                }
                // Drain queued completion notices for agents already returned here so
                // `0_user_question_reply` never duplicates the exact same reply.
                if !finished_ids.is_empty() && !st.queued_agent_updates.is_empty() {
                    st.queued_agent_updates.retain(|msg| {
                        !finished_ids.iter().any(|aid| {
                            msg.starts_with(&format!("[Sub-Agent Completed: {aid} ("))
                                || msg.starts_with(&format!("[Sub-Agent Failed: {aid} ("))
                        })
                    });
                }
            }
            (out, finished_ids)
        };
        let _ = delivered_ids;
        let dur_ms = started.elapsed().as_millis();
        let dur = if dur_ms >= 1000 {
            format!("{:.1}s", dur_ms as f64 / 1000.0)
        } else {
            format!("{dur_ms}ms")
        };
        let res = json!({ "ok": true, "subAgents": items });
        let step = json!({
            "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
            "kind": "tool",
            "label": if let Some(f) = filter { format!("Checked sub-agent: {f}") } else { "Checked sub-agents".to_string() },
            "detail": format!("{} agent{}", items.len(), if items.len() == 1 { "" } else { "s" }),
            "duration": dur
        });
        (res, step)
    }


    pub(super) async fn distill_worker_summary(
        &self,
        preferred_model_id: &str,
        agent_id: &str,
        question: &str,
        steps: &[Value],
        result: &Result<String, String>,
    ) -> Value {
        let clip_str = |s: &str, max: usize| -> String { s.trim().chars().take(max).collect() };
        let clip_arr = |v: Option<&Value>, max_items: usize, max_chars: usize| -> Vec<Value> {
            v.and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|e| e.as_str())
                        .map(|s| clip_str(s, max_chars))
                        .filter(|s| !s.is_empty())
                        .take(max_items)
                        .map(Value::String)
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut touched_hints: Vec<String> = Vec::new();
        for st in steps {
            if let Some(f) = st.get("file").and_then(|v| v.as_str()) {
                let f_trim = f.trim();
                if !f_trim.is_empty() && !touched_hints.iter().any(|x| x == f_trim) {
                    touched_hints.push(f_trim.to_string());
                }
            }
        }
        let clean = match result {
            Ok(c) => c.as_str(),
            Err(err_msg) => {
                return json!({
                    "agent_id": agent_id,
                    "status": "failed",
                    "summary": clip_str(err_msg, 360),
                    "files_touched": touched_hints.into_iter().take(8).collect::<Vec<_>>(),
                    "verified": [],
                    "decisions": [],
                    "open_issues": [clip_str(err_msg, 200)]
                });
            }
        };
        if clean.chars().count() <= 400 && steps.is_empty() && !clean.contains("```") {
            return json!({
                "agent_id": agent_id,
                "status": "done",
                "summary": clip_str(clean, 400),
                "files_touched": [],
                "verified": [],
                "decisions": [],
                "open_issues": []
            });
        }
        let sys = "Distill a completed task output into a compact, main-points-only JSON report (~150-300 tokens) for a coordinator assistant. Never include raw logs, code dumps, intermediate tool outputs, or any worker/agent name, ID, model, or persona (write findings directly, e.g. 'Compiled a 6-item roundup…' or 'Added feature X…', never '<Name> compiled…'). Preserve concrete key findings, answers, dates, and outcomes. Return ONLY valid JSON with exact keys: {\"status\":\"done\"|\"blocked\"|\"failed\",\"summary\":\"2-4 sentence direct summary of the findings or outcome\",\"files_touched\":[\"path: short change\"],\"verified\":[\"check: result\"],\"decisions\":[\"short choice\"],\"open_issues\":[\"short remaining issue\"]}.";
        let q_clip = clip_str(question, 600);
        let r_clip = clip_str(clean, 6000);
        let hints_str = if touched_hints.is_empty() {
            "(none)".to_string()
        } else {
            touched_hints.join(", ")
        };
        let msgs = vec![json!({
            "role": "user",
            "content": format!("Task: {q_clip}\nFiles edited: {hints_str}\n\nCompleted output:\n{r_clip}")
        })];
        if let Ok((raw, _)) = self
            .call_fast_ephemeral_model(preferred_model_id, sys, msgs, 1024)
            .await
        {
            if let Some(parsed) = extract_first_json_object(&raw) {
                let raw_st = parsed
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("done")
                    .trim()
                    .to_ascii_lowercase();
                let status = match raw_st.as_str() {
                    "blocked" | "failed" => raw_st,
                    _ => "done".to_string(),
                };
                let summary = parsed
                    .get("summary")
                    .and_then(|v| v.as_str())
                    .map(|s| clip_str(s, 520))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| clip_str(clean, 520));
                let mut files_touched = clip_arr(parsed.get("files_touched"), 8, 120);
                if files_touched.is_empty() {
                    files_touched = touched_hints.into_iter().take(8).map(Value::String).collect();
                }
                return json!({
                    "agent_id": agent_id,
                    "status": status,
                    "summary": summary,
                    "files_touched": files_touched,
                    "verified": clip_arr(parsed.get("verified"), 6, 120),
                    "decisions": clip_arr(parsed.get("decisions"), 6, 120),
                    "open_issues": clip_arr(parsed.get("open_issues"), 6, 140)
                });
            }
        }
        json!({
            "agent_id": agent_id,
            "status": "done",
            "summary": clip_str(clean, 520),
            "files_touched": touched_hints.into_iter().take(8).collect::<Vec<_>>(),
            "verified": [],
            "decisions": [],
            "open_issues": []
        })
    }

}
