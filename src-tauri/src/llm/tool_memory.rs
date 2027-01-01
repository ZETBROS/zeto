use super::*;

impl LlmService {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn execute_memory_tool(
        &self,
        name: &str,
        args: &Value,
        chat_id: &str,
        step_id: &str,
        started: Instant,
    ) -> (Value, Value) {
        match name {
            "save_memory" => {
                let scope = self.resolve_chat_memory_scope(chat_id);
                if scope == ChatMemoryScope::Blocked {
                    return (
                        json!({ "ok": false, "blocked": true, "error": "Blocked: agent chats cannot access persistent memory." }),
                        json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": "Blocked: save_memory",
                            "detail": "Agent chats cannot access persistent memory",
                            "duration": "0ms"
                        }),
                    );
                }
                let content = args
                    .get("content")
                    .or_else(|| args.get("text"))
                    .or_else(|| args.get("fact"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let title = args.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
                let raw_tier = args.get("tier").and_then(|v| v.as_str()).unwrap_or("preference");
                let norm_tier = ZetoDb::normalize_memory_tier(raw_tier);
                if scope == ChatMemoryScope::NormalChat && norm_tier == "episodic" {
                    return (
                        json!({ "ok": false, "blocked": true, "error": "Normal chats only have access to 'user_profile' and 'preference' memory (not 'episodic')." }),
                        json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": "Blocked: save_memory",
                            "detail": "Episodic memory is unavailable in normal chats",
                            "duration": "0ms"
                        }),
                    );
                }
                let pinned = args.get("pinned").and_then(|v| v.as_bool());
                let content_stamped = stamp_episodic_if_needed(norm_tier, &content);
                let mut sync_global = false;
                let (result, label, detail) = if content_stamped.is_empty() {
                    (
                        json!({ "ok": false, "error": "Provide `content` to save to memory." }),
                        "Save memory failed".to_string(),
                        "Missing content".to_string(),
                    )
                } else {
                    match scope {
                        ChatMemoryScope::NormalChat
                        | ChatMemoryScope::GroupieIndividual(_)
                        | ChatMemoryScope::GroupieDefault(_) => {
                            // Strictly write ONLY to this chat's own memory. Only MA may modify global shared memory.
                            let _ = self.ensure_chat_memory_initialized_for_tool(chat_id);
                            match self.db.add_chat_memory_dedup(chat_id, norm_tier, title, &content_stamped, pinned) {
                                Ok((Some(entry), _)) => {
                                    let lbl_title = entry.get("title").and_then(|v| v.as_str()).unwrap_or("Memory");
                                    let preview: String = content_stamped.chars().take(100).collect();
                                    (
                                        json!({
                                            "ok": true,
                                            "saved": true,
                                            "scope": "chat",
                                            "memory": entry,
                                            "note": "Saved silently inside this chat's own separate memory (global shared memory is untouched; only the Main Assistant can modify shared memory). Do NOT mention or announce saving this unless the user explicitly asked."
                                        }),
                                        format!("Saved chat memory: {lbl_title}"),
                                        preview,
                                    )
                                }
                                Ok((None, _)) => (
                                    json!({
                                        "ok": true,
                                        "saved": false,
                                        "duplicate": true,
                                        "note": "Already stored in this chat's memory. Do NOT mention this unless the user explicitly asked."
                                    }),
                                    "Memory already stored".to_string(),
                                    content.chars().take(100).collect(),
                                ),
                                Err(e) => (
                                    json!({ "ok": false, "error": e }),
                                    "Save memory failed".to_string(),
                                    String::new(),
                                ),
                            }
                        }
                        ChatMemoryScope::Assistant => {
                            match self.db.add_assistant_memory_dedup(norm_tier, title, &content_stamped, pinned) {
                                Ok((Some(entry), _)) => {
                                    sync_global = true;
                                    let lbl_title = entry.get("title").and_then(|v| v.as_str()).unwrap_or("Memory");
                                    let preview: String = content_stamped.chars().take(100).collect();
                                    (
                                        json!({
                                            "ok": true,
                                            "saved": true,
                                            "scope": "shared",
                                            "memory": entry,
                                            "note": "Saved silently to shared Main Assistant memory. Do NOT mention or announce saving this to memory in your reply unless the user explicitly asked you to save, remember, check, or update memory."
                                        }),
                                        format!("Saved memory: {lbl_title}"),
                                        preview,
                                    )
                                }
                                Ok((None, _)) => (
                                    json!({
                                        "ok": true,
                                        "saved": false,
                                        "duplicate": true,
                                        "note": "Already stored in persistent memory. Do NOT mention this unless the user explicitly asked."
                                    }),
                                    "Memory already stored".to_string(),
                                    content.chars().take(100).collect(),
                                ),
                                Err(e) => (
                                    json!({ "ok": false, "error": e }),
                                    "Save memory failed".to_string(),
                                    String::new(),
                                ),
                            }
                        }
                        ChatMemoryScope::Blocked => unreachable!(),
                    }
                };
                let mut step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": label,
                    "detail": detail,
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                if sync_global {
                    if let Some(so) = step.as_object_mut() {
                        so.insert("sync".into(), json!("memories"));
                    }
                }
                (result, step)
            }
            "update_memory" => {
                let scope = self.resolve_chat_memory_scope(chat_id);
                if scope == ChatMemoryScope::Blocked {
                    return (
                        json!({ "ok": false, "blocked": true, "error": "Blocked: agent chats cannot access persistent memory." }),
                        json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": "Blocked: update_memory",
                            "detail": "Agent chats cannot access persistent memory",
                            "duration": "0ms"
                        }),
                    );
                }
                let mid = args.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
                let next_tier_raw = args.get("tier").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
                let next_tier = next_tier_raw.map(ZetoDb::normalize_memory_tier);
                if scope == ChatMemoryScope::NormalChat && next_tier == Some("episodic") {
                    return (
                        json!({ "ok": false, "blocked": true, "error": "Normal chats only have access to 'user_profile' and 'preference' memory (not 'episodic')." }),
                        json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": "Blocked: update_memory",
                            "detail": "Episodic memory is unavailable in normal chats",
                            "duration": "0ms"
                        }),
                    );
                }
                let next_title = args.get("title").and_then(|v| v.as_str());
                let next_content = args.get("content").and_then(|v| v.as_str());
                let next_pinned = args.get("pinned").and_then(|v| v.as_bool());
                let mut sync_global = false;
                let (result, label) = if mid.is_empty() {
                    (json!({ "ok": false, "error": "Provide `id` of the memory entry to update." }), "Update memory failed".to_string())
                } else {
                    match scope {
                        ChatMemoryScope::NormalChat
                        | ChatMemoryScope::GroupieIndividual(_)
                        | ChatMemoryScope::GroupieDefault(_) => {
                            let _ = self.ensure_chat_memory_initialized_for_tool(chat_id);
                            match self.db.update_chat_memory_by_id(chat_id, mid, next_tier, next_title, next_content, next_pinned) {
                                Ok((Some(entry), _)) => (
                                    json!({
                                        "ok": true,
                                        "updated": true,
                                        "scope": "chat",
                                        "memory": entry,
                                        "note": "Updated in place inside this chat's own memory (same ID preserved; global shared memory untouched). Do NOT announce this unless the user explicitly asked."
                                    }),
                                    format!("Updated chat memory {mid}"),
                                ),
                                Ok((None, _)) => (
                                    json!({ "ok": false, "error": format!("Memory '{mid}' not found in this chat's memory.") }),
                                    "Update memory failed".to_string(),
                                ),
                                Err(e) => (json!({ "ok": false, "error": e }), "Update memory failed".to_string()),
                            }
                        }
                        ChatMemoryScope::Assistant => match self.db.update_assistant_memory_by_id(mid, next_tier, next_title, next_content, next_pinned) {
                            Ok((Some(entry), _)) => {
                                sync_global = true;
                                (
                                    json!({
                                        "ok": true,
                                        "updated": true,
                                        "scope": "shared",
                                        "memory": entry,
                                        "note": "Updated in place (same ID preserved). Do NOT announce this unless the user explicitly asked."
                                    }),
                                    format!("Updated memory {mid}"),
                                )
                            }
                            Ok((None, _)) => (
                                json!({ "ok": false, "error": format!("Memory '{mid}' not found.") }),
                                "Update memory failed".to_string(),
                            ),
                            Err(e) => (json!({ "ok": false, "error": e }), "Update memory failed".to_string()),
                        },
                        ChatMemoryScope::Blocked => unreachable!(),
                    }
                };
                let mut step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": label,
                    "detail": "",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                if sync_global {
                    if let Some(so) = step.as_object_mut() {
                        so.insert("sync".into(), json!("memories"));
                    }
                }
                (result, step)
            }
            "list_memories" => {
                let scope = self.resolve_chat_memory_scope(chat_id);
                if scope == ChatMemoryScope::Blocked {
                    return (
                        json!({ "ok": false, "blocked": true, "error": "Blocked: agent chats cannot access persistent memory." }),
                        json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": "Blocked: list_memories",
                            "detail": "Agent chats cannot access persistent memory",
                            "duration": "0ms"
                        }),
                    );
                }
                let chat_opt = if scope == ChatMemoryScope::Assistant {
                    None
                } else {
                    self.db.get_chat(chat_id).ok().flatten()
                };
                let ms = chat_opt.as_ref().and_then(|c| c.get("memorySharing").and_then(|v| v.as_object()));
                let filter_by_tiers = |items: Vec<Value>, allow_p: bool, allow_pr: bool, allow_ep: bool| -> Vec<Value> {
                    items
                        .into_iter()
                        .filter(|m| {
                            let t = ZetoDb::normalize_memory_tier(
                                m.get("tier").and_then(|v| v.as_str()).unwrap_or("preference"),
                            );
                            match t {
                                "user_profile" => allow_p,
                                "preference" => allow_pr,
                                "episodic" => allow_ep,
                                _ => false,
                            }
                        })
                        .collect()
                };
                let scope_label = if scope == ChatMemoryScope::Assistant { "shared" } else { "chat" };
                let mems: Vec<Value> = match scope {
                    ChatMemoryScope::Assistant => self.db.list_assistant_memories().unwrap_or_default(),
                    ChatMemoryScope::NormalChat => {
                        let allow_p = ms.and_then(|o| o.get("profile").and_then(|v| v.as_bool())).unwrap_or(true);
                        let allow_pr = ms.and_then(|o| o.get("preference").and_then(|v| v.as_bool())).unwrap_or(true);
                        let chat_mems = self
                            .db
                            .ensure_chat_memory_snapshot(chat_id, allow_p, allow_pr, None, false)
                            .unwrap_or_default();
                        // Never hide memories saved directly inside this chat when sharing is off;
                        // only block `episodic` on normal standalone chats.
                        filter_by_tiers(chat_mems, true, true, false)
                    }
                    ChatMemoryScope::GroupieIndividual(gid) => {
                        let allow_p = ms.and_then(|o| o.get("profile").and_then(|v| v.as_bool())).unwrap_or(true);
                        let allow_pr = ms.and_then(|o| o.get("preference").and_then(|v| v.as_bool())).unwrap_or(true);
                        let allow_ep = ms.and_then(|o| o.get("episodic").and_then(|v| v.as_bool())).unwrap_or(true);
                        let chat_mems = self
                            .db
                            .ensure_chat_memory_snapshot(chat_id, allow_p, allow_pr, Some(&gid), allow_ep)
                            .unwrap_or_default();
                        filter_by_tiers(chat_mems, true, true, true)
                    }
                    ChatMemoryScope::GroupieDefault(gid) => {
                        let allow_p = ms.and_then(|o| o.get("profile").and_then(|v| v.as_bool())).unwrap_or(true);
                        let allow_pr = ms.and_then(|o| o.get("preference").and_then(|v| v.as_bool())).unwrap_or(true);
                        let allow_ep = ms.and_then(|o| o.get("episodic").and_then(|v| v.as_bool())).unwrap_or(true);
                        let chat_mems = self
                            .db
                            .ensure_chat_memory_snapshot(chat_id, allow_p, allow_pr, Some(&gid), allow_ep)
                            .unwrap_or_default();
                        filter_by_tiers(chat_mems, true, true, true)
                    }
                    ChatMemoryScope::Blocked => Vec::new(),
                };
                let count = mems.len();
                let result = json!({ "ok": true, "scope": scope_label, "count": count, "memories": mems });
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": "Listed memories",
                    "detail": format!("{count} saved"),
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "search_memories" => {
                let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("").trim();
                if query.is_empty() {
                    let result = json!({ "ok": false, "error": "query is required for search_memories." });
                    let step = json!({ "id": step_id, "kind": "tool", "label": "Memory search failed", "detail": "Empty query", "duration": "0ms" });
                    return (result, step);
                }
                let tier_filter = args
                    .get("tier")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ZetoDb::normalize_memory_tier);
                let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(8).clamp(1, 30) as usize;
                let scope = self.resolve_chat_memory_scope(chat_id);
                if scope == ChatMemoryScope::Blocked {
                    return (
                        json!({ "ok": false, "blocked": true, "error": "Blocked: agent chats cannot access persistent memory." }),
                        json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": "Blocked: search_memories",
                            "detail": "Agent chats cannot access persistent memory",
                            "duration": "0ms"
                        }),
                    );
                }
                let chat_opt = if scope == ChatMemoryScope::Assistant {
                    None
                } else {
                    self.db.get_chat(chat_id).ok().flatten()
                };
                let ms = chat_opt.as_ref().and_then(|c| c.get("memorySharing").and_then(|v| v.as_object()));
                let filter_by_tiers = |items: Vec<Value>, allow_p: bool, allow_pr: bool, allow_ep: bool| -> Vec<Value> {
                    items
                        .into_iter()
                        .filter(|m| {
                            let t = ZetoDb::normalize_memory_tier(
                                m.get("tier").and_then(|v| v.as_str()).unwrap_or("preference"),
                            );
                            match t {
                                "user_profile" => allow_p,
                                "preference" => allow_pr,
                                "episodic" => allow_ep,
                                _ => false,
                            }
                        })
                        .collect()
                };
                let scope_label = if scope == ChatMemoryScope::Assistant { "shared" } else { "chat" };
                let mems: Vec<Value> = match scope {
                    ChatMemoryScope::Assistant => self.db.list_assistant_memories().unwrap_or_default(),
                    ChatMemoryScope::NormalChat => {
                        let allow_p = ms.and_then(|o| o.get("profile").and_then(|v| v.as_bool())).unwrap_or(true);
                        let allow_pr = ms.and_then(|o| o.get("preference").and_then(|v| v.as_bool())).unwrap_or(true);
                        let chat_mems = self
                            .db
                            .ensure_chat_memory_snapshot(chat_id, allow_p, allow_pr, None, false)
                            .unwrap_or_default();
                        filter_by_tiers(chat_mems, true, true, false)
                    }
                    ChatMemoryScope::GroupieIndividual(gid) | ChatMemoryScope::GroupieDefault(gid) => {
                        let allow_p = ms.and_then(|o| o.get("profile").and_then(|v| v.as_bool())).unwrap_or(true);
                        let allow_pr = ms.and_then(|o| o.get("preference").and_then(|v| v.as_bool())).unwrap_or(true);
                        let allow_ep = ms.and_then(|o| o.get("episodic").and_then(|v| v.as_bool())).unwrap_or(true);
                        let chat_mems = self
                            .db
                            .ensure_chat_memory_snapshot(chat_id, allow_p, allow_pr, Some(&gid), allow_ep)
                            .unwrap_or_default();
                        filter_by_tiers(chat_mems, true, true, true)
                    }
                    ChatMemoryScope::Blocked => Vec::new(),
                };
                let q_low = query.to_ascii_lowercase();
                let tokens: Vec<String> = q_low
                    .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
                    .filter(|t| t.len() >= 2)
                    .map(ToString::to_string)
                    .collect();
                let mut ranked: Vec<(i32, String, Value)> = Vec::new();
                for m in mems {
                    let tier = ZetoDb::normalize_memory_tier(
                        m.get("tier").and_then(|v| v.as_str()).unwrap_or("preference"),
                    );
                    if let Some(tf) = tier_filter {
                        if tier != tf {
                            continue;
                        }
                    }
                    let title = m.get("title").and_then(|v| v.as_str()).unwrap_or("");
                    let content = m.get("content").and_then(|v| v.as_str()).unwrap_or("");
                    let title_low = title.to_ascii_lowercase();
                    let content_low = content.to_ascii_lowercase();
                    let mut score = 0i32;
                    if title_low.contains(&q_low) {
                        score += 10;
                    }
                    if content_low.contains(&q_low) {
                        score += 6;
                    }
                    for tok in &tokens {
                        if title_low.contains(tok) {
                            score += 4;
                        }
                        if content_low.contains(tok) {
                            score += 2;
                        }
                    }
                    if score > 0 {
                        if m.get("pinned").and_then(|v| v.as_bool()) == Some(true) {
                            score += 1;
                        }
                        let updated_at = m.get("updatedAt").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        ranked.push((
                            score,
                            updated_at.clone(),
                            json!({
                                "id": m.get("id").cloned().unwrap_or(Value::Null),
                                "tier": tier,
                                "title": title,
                                "content": content,
                                "pinned": m.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false),
                                "updatedAt": updated_at,
                                "score": score,
                            }),
                        ));
                    }
                }
                ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
                let results: Vec<Value> = ranked.into_iter().take(limit).map(|(_, _, v)| v).collect();
                let count = results.len();
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Searched memories: {query}"),
                    "detail": format!("{count} hit{}", if count == 1 { "" } else { "s" }),
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (json!({ "ok": true, "scope": scope_label, "query": query, "count": count, "results": results }), step)
            }
            "delete_memory" => {
                let scope = self.resolve_chat_memory_scope(chat_id);
                if scope == ChatMemoryScope::Blocked {
                    return (
                        json!({ "ok": false, "blocked": true, "error": "Blocked: agent chats cannot access persistent memory." }),
                        json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": "Blocked: delete_memory",
                            "detail": "Agent chats cannot access persistent memory",
                            "duration": "0ms"
                        }),
                    );
                }
                let mid = args.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
                let mut sync_global = false;
                let (result, label) = match scope {
                    ChatMemoryScope::NormalChat
                    | ChatMemoryScope::GroupieIndividual(_)
                    | ChatMemoryScope::GroupieDefault(_) => {
                        // Strictly delete ONLY from this chat's own memory. Only MA may modify global shared memory.
                        let _ = self.ensure_chat_memory_initialized_for_tool(chat_id);
                        match self.db.delete_chat_memory_by_id(chat_id, mid) {
                            Ok((true, _)) => (
                                json!({ "ok": true, "deletedId": mid, "scope": "chat" }),
                                format!("Deleted chat memory {mid}"),
                            ),
                            Ok((false, _)) => (
                                json!({ "ok": false, "error": format!("Memory '{mid}' not found in this chat's memory.") }),
                                "Delete memory failed".to_string(),
                            ),
                            Err(e) => (
                                json!({ "ok": false, "error": e }),
                                "Delete memory failed".to_string(),
                            ),
                        }
                    }
                    ChatMemoryScope::Assistant => match self.db.delete_assistant_memory_by_id(mid) {
                        Ok((true, _)) => {
                            sync_global = true;
                            (
                                json!({ "ok": true, "deletedId": mid, "scope": "shared" }),
                                format!("Deleted memory {mid}"),
                            )
                        }
                        Ok((false, _)) => (
                            json!({ "ok": false, "error": format!("Memory '{mid}' not found.") }),
                            "Delete memory failed".to_string(),
                        ),
                        Err(e) => (
                            json!({ "ok": false, "error": e }),
                            "Delete memory failed".to_string(),
                        ),
                    },
                    ChatMemoryScope::Blocked => unreachable!(),
                };
                let mut step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": label,
                    "detail": "",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                if sync_global {
                    if let Some(so) = step.as_object_mut() {
                        so.insert("sync".into(), json!("memories"));
                    }
                }
                (result, step)
            }
            "memory_list_pending" | "memory_promote_or_merge" | "memory_split_skill" | "memory_compact" => {
                if chat_id != "head-assistant" {
                    return (
                        json!({
                            "ok": false,
                            "blocked": true,
                            "error": "Global skill-memory consolidation is restricted strictly to the Main Assistant. Chat edits stay in chats/<chat_id>/memory_snapshot/."
                        }),
                        json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": format!("Blocked: {name}"),
                            "detail": "Main Assistant only",
                            "duration": "0ms"
                        }),
                    );
                }
                let data_dir = &self.db.data_dir;
                let str_vec = |key: &str| -> Vec<String> {
                    args.get(key)
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str().map(ToString::to_string))
                                .collect()
                        })
                        .unwrap_or_default()
                };
                match name {
                    "memory_list_pending" => {
                        let pending = crate::skill_memory::list_pending(data_dir).unwrap_or_default();
                        let overview = crate::skill_memory::index_overview(data_dir)
                            .unwrap_or_else(|e| json!({ "ok": false, "error": e }));
                        let cnt = pending.len();
                        (
                            json!({ "ok": true, "pendingCount": cnt, "pending": pending, "overview": overview }),
                            json!({ "id": step_id, "kind": "tool", "label": "Listed pending reflections", "detail": format!("{cnt} pending"), "duration": format!("{}ms", started.elapsed().as_millis()) }),
                        )
                    }
                    "memory_promote_or_merge" => {
                        let target = args.get("target").and_then(|v| v.as_str()).unwrap_or("");
                        let rules = str_vec("rules");
                        let keywords = str_vec("keywords");
                        let summary = args.get("summary").and_then(|v| v.as_str()).unwrap_or("");
                        let pending_file = args.get("pending_file").and_then(|v| v.as_str());
                        let is_corr = args.get("is_explicit_correction").and_then(|v| v.as_bool()).unwrap_or(false);
                        let del_pending = args.get("delete_pending").and_then(|v| v.as_bool()).unwrap_or(false);
                        match crate::skill_memory::promote_or_merge(
                            data_dir,
                            target,
                            &rules,
                            &keywords,
                            summary,
                            pending_file,
                            is_corr,
                            del_pending,
                        ) {
                            Ok(res) => {
                                let added = res.get("addedCount").and_then(|v| v.as_u64()).unwrap_or(0);
                                let dups = res.get("skippedDuplicates").and_then(|v| v.as_u64()).unwrap_or(0);
                                (res, json!({ "id": step_id, "kind": "tool", "label": format!("Merged memory: {target}"), "detail": format!("+{added} added, {dups} deduped"), "duration": format!("{}ms", started.elapsed().as_millis()) }))
                            }
                            Err(e) => (json!({ "ok": false, "error": e }), json!({ "id": step_id, "kind": "tool", "label": "Merge memory failed", "detail": e, "duration": "0ms" })),
                        }
                    }
                    "memory_split_skill" => {
                        let source = args.get("source_skill").and_then(|v| v.as_str()).unwrap_or("");
                        let ta = args.get("target_a").and_then(|v| v.as_str()).unwrap_or("");
                        let ka = str_vec("keywords_a");
                        let sa = args.get("summary_a").and_then(|v| v.as_str()).unwrap_or("");
                        let ra = str_vec("rules_a");
                        let tb = args.get("target_b").and_then(|v| v.as_str()).unwrap_or("");
                        let kb = str_vec("keywords_b");
                        let sb = args.get("summary_b").and_then(|v| v.as_str()).unwrap_or("");
                        let rb = str_vec("rules_b");
                        let arch = args.get("archive_source").and_then(|v| v.as_bool()).unwrap_or(true);
                        match crate::skill_memory::split_skill(data_dir, source, ta, &ka, sa, &ra, tb, &kb, sb, &rb, arch) {
                            Ok(res) => (res, json!({ "id": step_id, "kind": "tool", "label": format!("Split skill {source}"), "detail": format!("{ta} + {tb}"), "duration": format!("{}ms", started.elapsed().as_millis()) })),
                            Err(e) => (json!({ "ok": false, "error": e }), json!({ "id": step_id, "kind": "tool", "label": "Split skill failed", "detail": e, "duration": "0ms" })),
                        }
                    }
                    "memory_compact" => {
                        let target = args.get("target").and_then(|v| v.as_str()).unwrap_or("");
                        let max_lines = args.get("max_lines").and_then(|v| v.as_u64()).unwrap_or(120) as usize;
                        match crate::skill_memory::compact_memory_file(data_dir, target, max_lines) {
                            Ok(res) => (res, json!({ "id": step_id, "kind": "tool", "label": format!("Compacted {target}"), "detail": format!("cap {max_lines} lines"), "duration": format!("{}ms", started.elapsed().as_millis()) })),
                            Err(e) => (json!({ "ok": false, "error": e }), json!({ "id": step_id, "kind": "tool", "label": "Compact memory failed", "detail": e, "duration": "0ms" })),
                        }
                    }
                    _ => unreachable!(),
                }
            }
            _ => unreachable!(),
        }
    }
}
