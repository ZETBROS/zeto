use super::{now_date_label, now_iso, now_time_label, ZetoDb, CHATS_TABLE, GROUPIES_TABLE};
use serde_json::{json, Value};

impl ZetoDb {
    // ── Groupies ────────────────────────────────────────────────────────────
    fn normalize_groupie_record(mut val: Value) -> Value {
        if let Some(m) = val.as_object_mut() {
            let norm: Vec<Value> = m
                .get("sharedMemories")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(Self::normalize_memory_entry).collect())
                .unwrap_or_default();
            m.insert("sharedMemories".into(), json!(norm));
            if !m.get("sourceFiles").is_some_and(|v| v.is_array()) {
                m.insert("sourceFiles".into(), json!([]));
            }
        }
        val
    }

    pub fn list_groupies(&self) -> Result<Vec<Value>, String> {
        let items = self.list_table(GROUPIES_TABLE)?;
        Ok(items.into_iter().map(Self::normalize_groupie_record).collect())
    }

    pub fn get_groupie(&self, id: &str) -> Result<Option<Value>, String> {
        Ok(self
            .get_table_item(GROUPIES_TABLE, id)?
            .map(Self::normalize_groupie_record))
    }

    pub fn upsert_groupie(&self, val: &Value) -> Result<Value, String> {
        let id = val
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Groupie missing id".to_string())?;
        let mut obj = Self::normalize_groupie_record(val.clone());
        if let Some(m) = obj.as_object_mut() {
            m.insert("updatedAt".into(), json!(now_iso()));
        }
        self.put_table_item(GROUPIES_TABLE, id, &obj)?;
        Ok(obj)
    }

    pub fn delete_groupie(&self, id: &str) -> Result<bool, String> {
        // Detach chats belonging to this groupie
        for mut chat in self.list_chats()? {
            if chat.get("groupieId").and_then(|v| v.as_str()) == Some(id) {
                if let Some(m) = chat.as_object_mut() {
                    m.insert("groupieId".into(), Value::Null);
                }
                let _ = self.upsert_chat(&chat);
            }
        }
        self.delete_table_item(GROUPIES_TABLE, id)
    }

    pub fn list_chats(&self) -> Result<Vec<Value>, String> {
        let mut chats = self.list_table(CHATS_TABLE)?;
        chats.sort_by(|a, b| {
            let ta = a.get("updatedAt").and_then(|v| v.as_str()).unwrap_or("");
            let tb = b.get("updatedAt").and_then(|v| v.as_str()).unwrap_or("");
            tb.cmp(ta)
        });
        Ok(chats)
    }

    /// Lightweight metadata-only chat listing for fast startup & sidebar rendering.
    /// Strips full `messages` arrays (setting `messages: []`, `messagesLoaded: false`,
    /// `messageCount`, and a short `lastMessagePreview` for agent status cards).
    pub fn list_chats_summary(&self) -> Result<Vec<Value>, String> {
        let chats = self.list_chats()?;
        Ok(chats
            .into_iter()
            .map(|mut c| {
                let (count, preview) = c
                    .get("messages")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        let last = arr
                            .iter()
                            .rev()
                            .find(|m| {
                                m.get("role").and_then(|r| r.as_str()) != Some("user")
                                    && m.get("text")
                                        .and_then(|t| t.as_str())
                                        .map(|s| !s.trim().is_empty())
                                        .unwrap_or(false)
                            })
                            .and_then(|m| m.get("text").and_then(|t| t.as_str()))
                            .map(|s| {
                                s.split_whitespace()
                                    .collect::<Vec<_>>()
                                    .join(" ")
                                    .chars()
                                    .take(160)
                                    .collect::<String>()
                            })
                            .unwrap_or_default();
                        (arr.len(), last)
                    })
                    .unwrap_or((0, String::new()));
                if let Some(m) = c.as_object_mut() {
                    m.insert("messages".into(), json!([]));
                    m.insert("messagesLoaded".into(), json!(false));
                    m.insert("messageCount".into(), json!(count));
                    if !preview.is_empty() {
                        m.insert("lastMessagePreview".into(), json!(preview));
                    }
                }
                c
            })
            .collect())
    }

    /// Titles a chat has before anything named it; the first message may replace these.
    pub fn is_default_chat_title(title: &str) -> bool {
        matches!(
            title.trim().to_lowercase().as_str(),
            "" | "new chat" | "new thread" | "untitled chat"
        )
    }

    /// Shape of the ids the app picks so a new chat can be shown before it is stored.
    pub fn is_client_chat_id(id: &str) -> bool {
        id.strip_prefix("chat-").is_some_and(|hex| {
            hex.len() == 32 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
    }

    pub fn get_chat(&self, id: &str) -> Result<Option<Value>, String> {
        self.get_table_item(CHATS_TABLE, id)
    }

    pub fn get_chat_enabled_toolsets(&self, chat_id: &str) -> Vec<String> {
        let Some(chat) = self.get_chat(chat_id).ok().flatten() else {
            return Vec::new();
        };
        chat.get("enabledToolsets")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn set_chat_enabled_toolsets(&self, chat_id: &str, sets: &[String]) -> Result<Vec<String>, String> {
        let Some(mut chat) = self.get_chat(chat_id)? else {
            return Ok(sets.to_vec());
        };
        let mut clean: Vec<String> = Vec::new();
        for s in sets {
            let norm = s.trim().to_ascii_lowercase();
            if !norm.is_empty() && !clean.contains(&norm) {
                clean.push(norm);
            }
        }
        clean.sort();
        if let Some(cm) = chat.as_object_mut() {
            cm.insert("enabledToolsets".into(), json!(clean));
        }
        self.upsert_chat(&chat)?;
        Ok(clean)
    }

    /// Returns true if a chat record MUST be hidden from `session_search` results.
    /// - Always hides empty IDs and the caller's own chat (`exclude_chat_id`).
    /// - Always hides the Main Agent session (`head-assistant` / `assistant-*` / `isAssistant`).
    /// - Hides spawned MA agent chats (`agent-*` / `isAgentChat`) unless `include_agent_chats` is true
    ///   (allowed ONLY when the caller is the Main Assistant itself).
    pub fn is_excluded_from_session_search(
        chat: &Value,
        exclude_chat_id: &str,
        include_agent_chats: bool,
    ) -> bool {
        let id = chat.get("id").and_then(|v| v.as_str()).unwrap_or("");
        if id.is_empty() || id == exclude_chat_id {
            return true;
        }
        let id_low = id.to_ascii_lowercase();
        if id_low == "head-assistant"
            || id_low == "assistant-main"
            || id_low.starts_with("head-")
            || id_low.starts_with("assistant-")
        {
            return true;
        }
        if chat.get("isAssistant").and_then(|v| v.as_bool()) == Some(true) {
            return true;
        }
        if !include_agent_chats
            && (id_low.starts_with("agent-")
                || chat.get("isAgentChat").and_then(|v| v.as_bool()) == Some(true))
        {
            return true;
        }
        false
    }

    /// Build a UTF-8-safe, word-boundary-snapped snippet centered on the exact phrase
    /// match or highest-density query-token cluster inside `text`.
    pub(super) fn build_session_snippet(text: &str, q_low: &str, tokens: &[String], max_chars: usize) -> String {
        let norm: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if norm.is_empty() {
            return String::new();
        }
        let chars: Vec<char> = norm.chars().collect();
        let n = chars.len();
        if n <= max_chars {
            return norm;
        }

        // Lowercase char buffer with exact back-mapping to original `chars` indices.
        let mut low_chars: Vec<char> = Vec::with_capacity(n);
        let mut low_to_orig: Vec<usize> = Vec::with_capacity(n);
        for (oi, &ch) in chars.iter().enumerate() {
            for lc in ch.to_lowercase() {
                low_chars.push(lc);
                low_to_orig.push(oi);
            }
        }
        let find_all = |needle: &[char]| -> Vec<(usize, usize)> {
            if needle.is_empty() || needle.len() > low_chars.len() {
                return Vec::new();
            }
            let mut out = Vec::new();
            let last = low_chars.len() - needle.len();
            let mut i = 0usize;
            while i <= last {
                if low_chars[i..i + needle.len()] == *needle {
                    let s = low_to_orig[i];
                    let e = low_to_orig[i + needle.len() - 1] + 1;
                    out.push((s, e));
                    i += needle.len();
                } else {
                    i += 1;
                }
            }
            out
        };

        let q_chars: Vec<char> = q_low.chars().collect();
        let exact_hits = find_all(&q_chars);

        let mut tok_hits: Vec<(usize, usize, usize)> = Vec::new(); // (start, end, token_idx)
        for (ti, tok) in tokens.iter().enumerate() {
            let tc: Vec<char> = tok.chars().collect();
            for (s, e) in find_all(&tc) {
                tok_hits.push((s, e, ti));
            }
        }
        tok_hits.sort_by_key(|h| (h.0, h.1));

        // Choose anchor (start, end) preferring exact phrase in the densest window,
        // otherwise the highest-density token cluster within `max_chars`.
        let (anchor_start, anchor_end) = if !exact_hits.is_empty() {
            let mut best = exact_hits[0];
            let mut best_density = 0usize;
            for &(es, ee) in &exact_hits {
                let win_s = es.saturating_sub(55);
                let win_e = win_s.saturating_add(max_chars);
                let d = tok_hits.iter().filter(|h| h.0 >= win_s && h.1 <= win_e).count();
                if d > best_density {
                    best_density = d;
                    best = (es, ee);
                }
            }
            best
        } else if !tok_hits.is_empty() {
            let win_w = max_chars.saturating_sub(30);
            let mut best_anchor = (tok_hits[0].0, tok_hits[0].1);
            let mut best_total = 0usize;
            let mut best_distinct = 0usize;
            for i in 0..tok_hits.len() {
                let ws = tok_hits[i].0;
                let we = ws.saturating_add(win_w);
                let mut total = 0usize;
                let mut seen = std::collections::HashSet::new();
                let mut last_end = tok_hits[i].1;
                for h in &tok_hits[i..] {
                    if h.0 > we {
                        break;
                    }
                    total += 1;
                    seen.insert(h.2);
                    last_end = h.1;
                }
                if total > best_total || (total == best_total && seen.len() > best_distinct) {
                    best_total = total;
                    best_distinct = seen.len();
                    best_anchor = (ws, last_end.min(ws.saturating_add(max_chars)));
                }
            }
            best_anchor
        } else {
            (0, 0)
        };

        let mut start = if anchor_end > anchor_start {
            anchor_start.saturating_sub(55)
        } else {
            0
        };
        let mut end = start.saturating_add(max_chars).min(n);
        if end == n {
            start = n.saturating_sub(max_chars);
        }

        const MAX_SNAP: usize = 32;
        // Snap start to a clean word boundary without cutting off the matched anchor word.
        if start > 0 {
            if chars[start].is_whitespace() {
                while start < n && chars[start].is_whitespace() {
                    start += 1;
                }
            } else if !chars[start - 1].is_whitespace() {
                // Check if `start` landed inside the word containing `anchor_start`.
                let mut anchor_word_start = anchor_start;
                while anchor_word_start > 0 && !chars[anchor_word_start - 1].is_whitespace() {
                    anchor_word_start -= 1;
                }
                if start >= anchor_word_start && start <= anchor_start && start.saturating_sub(anchor_word_start) <= MAX_SNAP {
                    start = anchor_word_start;
                } else {
                    // Landed mid-word in preceding filler text: snap forward to next whitespace.
                    let snap_limit = (start + MAX_SNAP).min(anchor_start.max(start)).min(n);
                    let mut p = start;
                    while p < snap_limit && !chars[p].is_whitespace() {
                        p += 1;
                    }
                    if p < n && chars[p].is_whitespace() {
                        while p < n && chars[p].is_whitespace() {
                            p += 1;
                        }
                        start = p;
                    }
                }
            }
        }

        // Recompute end after start adjustment so snippet stays up to `max_chars`.
        end = start.saturating_add(max_chars).min(n);
        if end < n {
            if chars[end].is_whitespace() {
                while end > start && chars[end - 1].is_whitespace() {
                    end -= 1;
                }
            } else if end > 0 && !chars[end - 1].is_whitespace() {
                let mut anchor_word_end = anchor_end.min(n);
                while anchor_word_end < n && !chars[anchor_word_end].is_whitespace() {
                    anchor_word_end += 1;
                }
                if end >= anchor_end && end <= anchor_word_end && anchor_word_end.saturating_sub(end) <= MAX_SNAP {
                    end = anchor_word_end;
                } else {
                    let min_end = end.saturating_sub(MAX_SNAP).max(anchor_end.min(end)).max(start);
                    let mut p = end;
                    while p > min_end && !chars[p - 1].is_whitespace() {
                        p -= 1;
                    }
                    if p > start && chars[p - 1].is_whitespace() {
                        while p > start && chars[p - 1].is_whitespace() {
                            p -= 1;
                        }
                        end = p;
                    }
                }
            }
        }

        let mut out = String::new();
        if start > 0 {
            out.push_str("...");
        }
        for &ch in &chars[start..end] {
            out.push(ch);
        }
        if end < n {
            out.push_str("...");
        }
        out
    }

    /// Lightweight local full-text search across chat sessions with pagination envelope.
    /// - Regular chats: `include_agent_chats = false` (hides `head-assistant` and all `agent-*` chats).
    /// - Main Assistant (`head-assistant`): `include_agent_chats = true` (can search ANY user chat or agent chat).
    pub fn search_sessions_paginated(
        &self,
        query: &str,
        exclude_chat_id: &str,
        limit: usize,
        offset: usize,
        include_agent_chats: bool,
    ) -> Value {
        let max_hits = limit.clamp(1, 20);
        let q_trim = query.trim();
        if q_trim.is_empty() {
            return json!({
                "total": 0,
                "offset": offset,
                "limit": max_hits,
                "hasMore": false,
                "results": [],
            });
        }
        let q_low = q_trim.to_lowercase();
        let tokens: Vec<String> = q_low
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
            .filter(|t| t.len() >= 2)
            .map(ToString::to_string)
            .collect();
        let chats = self.list_chats().unwrap_or_default();
        let mut ranked: Vec<(i32, String, Value)> = Vec::new();

        for chat in chats {
            if Self::is_excluded_from_session_search(&chat, exclude_chat_id, include_agent_chats) {
                continue;
            }
            let id = chat.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let title = chat
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Untitled chat")
                .to_string();
            let updated_at = chat
                .get("updatedAt")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let title_low = title.to_lowercase();

            let mut score = 0i32;
            let mut match_count = 0usize;
            if title_low.contains(&q_low) {
                score += 10;
                match_count += 1;
            }
            for tok in &tokens {
                if title_low.contains(tok) {
                    score += 4;
                }
            }

            let mut best_snippet = String::new();
            let mut best_msg_score = 0i32;
            if let Some(msgs) = chat.get("messages").and_then(|v| v.as_array()) {
                for m in msgs {
                    if m.get("ephemeral").and_then(|v| v.as_bool()) == Some(true) {
                        continue;
                    }
                    let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("user");
                    let text = m.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
                    if text.is_empty() {
                        continue;
                    }
                    let t_low = text.to_lowercase();
                    let mut m_score = 0i32;
                    if t_low.contains(&q_low) {
                        m_score += 8;
                    }
                    for tok in &tokens {
                        let hits = t_low.matches(tok.as_str()).count();
                        if hits > 0 {
                            m_score += 2 + (hits.saturating_sub(1).min(3) as i32);
                        }
                    }
                    if m_score > 0 {
                        match_count += 1;
                        score += m_score.min(12);
                        if m_score > best_msg_score {
                            best_msg_score = m_score;
                            let snippet = Self::build_session_snippet(text, &q_low, &tokens, 220);
                            let prefix = if role == "assistant" || role == "head-agent" {
                                "Assistant: "
                            } else {
                                "User: "
                            };
                            best_snippet = format!("{prefix}{snippet}");
                        }
                    }
                }
            }

            if score > 0 {
                ranked.push((
                    score,
                    updated_at.clone(),
                    json!({
                        "chatId": id,
                        "title": title,
                        "updatedAt": updated_at,
                        "matchCount": match_count,
                        "score": score,
                        "snippet": best_snippet,
                    }),
                ));
            }
        }

        ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        let total = ranked.len();
        let results: Vec<Value> = ranked
            .into_iter()
            .skip(offset)
            .take(max_hits)
            .map(|(_, _, v)| v)
            .collect();
        let has_more = offset.saturating_add(results.len()) < total;
        json!({
            "total": total,
            "offset": offset,
            "limit": max_hits,
            "hasMore": has_more,
            "results": results,
        })
    }

    pub fn search_sessions(
        &self,
        query: &str,
        exclude_chat_id: &str,
        limit: usize,
        include_agent_chats: bool,
    ) -> Vec<Value> {
        self.search_sessions_paginated(query, exclude_chat_id, limit, 0, include_agent_chats)
            .get("results")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
    }

    /// Paginated read of messages inside a specific session, enforcing identical isolation
    /// rules as `search_sessions_paginated`.
    pub fn get_session_messages(
        &self,
        target_chat_id: &str,
        caller_chat_id: &str,
        offset: usize,
        limit: usize,
        include_agent_chats: bool,
    ) -> Result<Value, String> {
        let target_id = target_chat_id.trim();
        if target_id.is_empty() {
            return Err("chat_id is required.".to_string());
        }
        if target_id == caller_chat_id {
            return Err("Cannot read the current active chat via get_session_messages.".to_string());
        }
        let Some(chat) = self.get_chat(target_id)? else {
            return Err(format!("Session '{target_id}' not found."));
        };
        if Self::is_excluded_from_session_search(&chat, caller_chat_id, include_agent_chats) {
            return Err(format!("Access denied: session '{target_id}' is not visible to this chat."));
        }
        let page_limit = limit.clamp(1, 40);
        let title = chat
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Untitled chat")
            .to_string();
        let updated_at = chat
            .get("updatedAt")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let all_msgs: Vec<Value> = chat
            .get("messages")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter(|m| m.get("ephemeral").and_then(|v| v.as_bool()) != Some(true))
                    .filter_map(|m| {
                        let text = m.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
                        if text.is_empty() {
                            return None;
                        }
                        let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("user");
                        let sent_at = m.get("sentAt").and_then(|v| v.as_str()).unwrap_or("");
                        let max_msg_chars = 2_000usize;
                        let total_chars = text.chars().count();
                        let (clipped, truncated) = if total_chars > max_msg_chars {
                            let s: String = text.chars().take(max_msg_chars).collect();
                            (format!("{s}..."), true)
                        } else {
                            (text.to_string(), false)
                        };
                        Some(json!({
                            "role": role,
                            "sentAt": sent_at,
                            "text": clipped,
                            "truncated": truncated,
                        }))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let total = all_msgs.len();
        let messages: Vec<Value> = all_msgs
            .into_iter()
            .enumerate()
            .skip(offset)
            .take(page_limit)
            .map(|(idx, mut m)| {
                if let Some(obj) = m.as_object_mut() {
                    obj.insert("index".into(), json!(idx));
                }
                m
            })
            .collect();
        let has_more = offset.saturating_add(messages.len()) < total;
        Ok(json!({
            "chatId": target_id,
            "title": title,
            "updatedAt": updated_at,
            "total": total,
            "offset": offset,
            "limit": page_limit,
            "hasMore": has_more,
            "messages": messages,
        }))
    }

    pub fn upsert_chat(&self, val: &Value) -> Result<Value, String> {
        let id = val
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Chat missing id".to_string())?;
        let mut obj = val.clone();
        if let Some(m) = obj.as_object_mut() {
            m.insert("updatedAt".into(), json!(now_iso()));
            if !m.contains_key("createdAt") {
                m.insert("createdAt".into(), json!(format!("{} · {}", now_date_label(), now_time_label())));
            }
            if !m.contains_key("lastUsedAt") {
                m.insert("lastUsedAt".into(), json!(format!("{} · {}", now_date_label(), now_time_label())));
            }
        }
        self.put_table_item(CHATS_TABLE, id, &obj)?;
        Ok(obj)
    }

    pub fn delete_chat(&self, id: &str) -> Result<bool, String> {
        self.delete_table_item(CHATS_TABLE, id)
    }

    pub fn apply_chat_retention_policies(&self) -> Result<(), String> {
        let settings = self.get_ui_settings()?;
        let archive_days = settings.get("autoArchiveDays").and_then(|v| v.as_i64());
        let delete_days = settings.get("autoDeleteDays").and_then(|v| v.as_i64());
        if archive_days.is_none() && delete_days.is_none() {
            return Ok(());
        }
        let now = chrono::Utc::now();
        for mut chat in self.list_chats()? {
            if chat.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false) {
                continue;
            }
            let status = chat.get("status").and_then(|v| v.as_str()).unwrap_or("");
            if matches!(status, "running" | "generating" | "thinking" | "working") {
                continue;
            }
            let updated_str = chat.get("updatedAt").and_then(|v| v.as_str()).unwrap_or("");
            let Ok(updated) = chrono::DateTime::parse_from_rfc3339(updated_str) else {
                continue;
            };
            let age_days = (now - updated.with_timezone(&chrono::Utc)).num_days();
            let id = chat.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if let Some(d) = delete_days {
                if d > 0 && age_days >= d {
                    let _ = self.delete_chat(&id);
                    continue;
                }
            }
            if let Some(a) = archive_days {
                let is_archived = chat.get("archived").and_then(|v| v.as_bool()).unwrap_or(false);
                if a > 0 && !is_archived && age_days >= a {
                    if let Some(m) = chat.as_object_mut() {
                        m.insert("archived".into(), json!(true));
                    }
                    let _ = self.upsert_chat(&chat);
                }
            }
        }
        Ok(())
    }
}
