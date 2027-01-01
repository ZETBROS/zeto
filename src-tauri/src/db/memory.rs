use super::{now_date_label, ZetoDb};
use serde_json::{json, Value};
use std::collections::HashSet;

impl ZetoDb {
    // ── Assistant ───────────────────────────────────────────────────────────
    pub fn normalize_memory_tier(raw: &str) -> &'static str {
        match raw.trim().to_ascii_lowercase().as_str() {
            "user_profile" | "profile" | "identity" | "personal" | "bio" | "user" => "user_profile",
            "preference" | "preferences" | "pref" | "style" | "likes" | "habit" | "rule" | "rules" => "preference",
            "episodic" | "event" | "history" | "project" | "context" | "fact" => "episodic",
            _ => "preference",
        }
    }

    pub(super) fn normalize_memory_entry(raw: &Value) -> Option<Value> {
        let content = raw
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if content.is_empty() {
            return None;
        }
        let tier = Self::normalize_memory_tier(
            raw.get("tier").and_then(|v| v.as_str()).unwrap_or("preference"),
        );
        let title = raw
            .get("title")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(80).collect::<String>())
            .unwrap_or_else(|| {
                let words: Vec<&str> = content.split_whitespace().take(5).collect();
                words.join(" ").chars().take(60).collect()
            });
        let id = raw
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("mem-{}", uuid::Uuid::new_v4().simple()));
        let pinned = raw
            .get("pinned")
            .and_then(|v| v.as_bool())
            .unwrap_or(tier != "episodic");
        let updated_at = raw
            .get("updatedAt")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(now_date_label);
        Some(json!({
            "id": id,
            "tier": tier,
            "title": title,
            "content": content,
            "pinned": pinned,
            "updatedAt": updated_at
        }))
    }

    pub fn get_assistant(&self) -> Result<Value, String> {
        let mut val = self.get_kv("assistant_profile")?.unwrap_or_else(|| json!({
            "id": "head-assistant",
            "name": "Zeto",
            "role": "Personal Head Agent",
            "modelId": "",
            "reasoning": "medium",
            "reasoningEffort": "medium",
            "mode": "task",
            "permissionLevel": "full",
            "compactSizeTokens": 200_000,
            "agentCharacter": "balanced",
            "instructions": "",
            "memories": [],
            "messages": []
        }));
        if let Some(m) = val.as_object_mut() {
            m.entry("id").or_insert_with(|| json!("head-assistant"));
            m.entry("name").or_insert_with(|| json!("Zeto"));
            m.entry("modelId").or_insert_with(|| json!(""));
            m.entry("mode").or_insert_with(|| json!("task"));
            m.entry("permissionLevel").or_insert_with(|| json!("full"));
            m.insert("compactSizeTokens".into(), json!(200_000));
            let cur_mode = m.get("mode").and_then(|v| v.as_str()).unwrap_or("task");
            if cur_mode == "compact" {
                m.insert("mode".into(), json!("task"));
            }
            m.entry("agentCharacter").or_insert_with(|| json!("balanced"));
            m.entry("instructions").or_insert_with(|| json!(""));
            m.remove("webCrawlerModelId");
            m.remove("webCrawlerReasoning");
            m.entry("messages").or_insert_with(|| json!([]));
            let r_eff = m
                .get("reasoning")
                .or_else(|| m.get("reasoningEffort"))
                .and_then(|v| v.as_str())
                .unwrap_or("medium")
                .to_string();
            m.entry("reasoning").or_insert_with(|| json!(r_eff));
            m.entry("reasoningEffort").or_insert_with(|| json!(r_eff));
            let norm_mems: Vec<Value> = m
                .get("memories")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(Self::normalize_memory_entry).collect())
                .unwrap_or_default();
            m.insert("memories".into(), json!(norm_mems));
        }
        if let Ok(valid_models) = self.configured_model_ids() {
            if let Some(m) = val.as_object_mut() {
                for key in ["modelId"] {
                    let is_stale = m
                        .get(key)
                        .and_then(|v| v.as_str())
                        .map(|s| !s.trim().is_empty() && !Self::is_configured_model(&valid_models, s))
                        .unwrap_or(false);
                    if is_stale {
                        m.insert(key.into(), json!(""));
                    }
                }
            }
        }
        Ok(val)
    }

    pub fn save_assistant(&self, val: &Value) -> Result<Value, String> {
        let mut obj = val.clone();
        if let Some(m) = obj.as_object_mut() {
            m.insert("compactSizeTokens".into(), json!(200_000));
            if m.get("mode").and_then(|v| v.as_str()) == Some("compact") {
                m.insert("mode".into(), json!("task"));
            }
        }
        self.set_kv("assistant_profile", &obj)?;
        Ok(obj)
    }

    pub fn normalize_head_state(val: &Value) -> Value {
        let north_star: String = val
            .get("northStar")
            .or_else(|| val.get("north_star"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .chars()
            .take(500)
            .collect();
        let decisions: Vec<Value> = val
            .get("decisions")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .map(|s| s.trim().chars().take(240).collect::<String>())
                    .filter(|s| !s.is_empty())
                    .take(15)
                    .map(Value::String)
                    .collect()
            })
            .unwrap_or_default();
        let checklist: Vec<Value> = val
            .get("checklist")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        if let Some(s) = item.as_str() {
                            let t: String = s.trim().chars().take(200).collect();
                            if t.is_empty() {
                                None
                            } else {
                                Some(json!({ "text": t, "status": "pending" }))
                            }
                        } else if let Some(obj) = item.as_object() {
                            let t: String = obj
                                .get("text")
                                .or_else(|| obj.get("title"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .trim()
                                .chars()
                                .take(200)
                                .collect();
                            if t.is_empty() {
                                return None;
                            }
                            let raw_st = obj
                                .get("status")
                                .and_then(|v| v.as_str())
                                .unwrap_or("pending")
                                .trim()
                                .to_ascii_lowercase();
                            let st = match raw_st.as_str() {
                                "active" | "in_progress" => "active",
                                "done" | "completed" => "done",
                                _ => "pending",
                            };
                            Some(json!({ "text": t, "status": st }))
                        } else {
                            None
                        }
                    })
                    .take(15)
                    .collect()
            })
            .unwrap_or_default();
        let updated_at = val
            .get("updatedAt")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        json!({
            "northStar": north_star,
            "decisions": decisions,
            "checklist": checklist,
            "updatedAt": updated_at
        })
    }

    pub fn get_head_state(&self) -> Result<Value, String> {
        let raw = self.get_kv("assistant_head_state")?.unwrap_or_else(|| {
            json!({ "northStar": "", "decisions": [], "checklist": [], "updatedAt": "" })
        });
        Ok(Self::normalize_head_state(&raw))
    }

    pub fn save_head_state(&self, val: &Value) -> Result<Value, String> {
        let mut norm = Self::normalize_head_state(val);
        if let Some(m) = norm.as_object_mut() {
            m.insert(
                "updatedAt".into(),
                json!(chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()),
            );
        }
        self.set_kv("assistant_head_state", &norm)?;
        Ok(norm)
    }

    pub fn clear_head_state(&self) -> Result<Value, String> {
        let empty = json!({ "northStar": "", "decisions": [], "checklist": [], "updatedAt": "" });
        self.set_kv("assistant_head_state", &empty)?;
        let _ = self.set_kv("assistant_agent_notes", &json!([]));
        Ok(empty)
    }

    pub fn list_assistant_agent_notes(&self) -> Result<Vec<Value>, String> {
        Ok(self
            .get_kv("assistant_agent_notes")?
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default())
    }

    pub fn append_assistant_agent_note(
        &self,
        agent_id: &str,
        agent_name: &str,
        chat_id: &str,
        user_text: &str,
    ) -> Result<Vec<Value>, String> {
        let cleaned: String = user_text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(500)
            .collect();
        if cleaned.is_empty() {
            return self.list_assistant_agent_notes();
        }
        let mut notes = self.list_assistant_agent_notes()?;
        notes.push(json!({
            "timestamp": chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
            "agentId": agent_id.trim(),
            "agentName": agent_name.trim(),
            "chatId": chat_id.trim(),
            "message": cleaned,
        }));
        if notes.len() > 20 {
            let drain_count = notes.len() - 20;
            notes.drain(0..drain_count);
        }
        self.set_kv("assistant_agent_notes", &json!(notes))?;
        Ok(notes)
    }

    pub fn list_assistant_memories(&self) -> Result<Vec<Value>, String> {
        let cur = self.get_assistant()?;
        Ok(cur
            .get("memories")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default())
    }

    fn insert_memory_dedup(
        mems: &mut Vec<Value>,
        tier: &str,
        title: &str,
        content: &str,
        pinned: Option<bool>,
    ) -> Option<Value> {
        let clean_content = content.trim();
        if clean_content.is_empty() {
            return None;
        }
        let norm_tier = Self::normalize_memory_tier(tier);
        let norm_title = if title.trim().is_empty() {
            clean_content
                .split_whitespace()
                .take(5)
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(60)
                .collect::<String>()
        } else {
            title.trim().chars().take(80).collect::<String>()
        };
        let needle: String = clean_content
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let is_dup = mems.iter().any(|existing| {
            let ec = existing.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let en: String = ec
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric() || c.is_whitespace())
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if en.is_empty() || needle.is_empty() {
                return false;
            }
            if en == needle {
                return true;
            }
            let (short, long) = if needle.len() <= en.len() {
                (needle.as_str(), en.as_str())
            } else {
                (en.as_str(), needle.as_str())
            };
            short.len() >= 14 && short.len() * 4 >= long.len() * 3 && long.contains(short)
        });
        if is_dup {
            return None;
        }
        let entry = json!({
            "id": format!("mem-{}", uuid::Uuid::new_v4().simple()),
            "tier": norm_tier,
            "title": norm_title,
            "content": clean_content.chars().take(800).collect::<String>(),
            "pinned": pinned.unwrap_or(norm_tier != "episodic"),
            "updatedAt": now_date_label()
        });
        mems.insert(0, entry.clone());
        if mems.len() > 200 {
            mems.truncate(200);
        }
        Some(entry)
    }

    pub fn list_groupie_memories(&self, groupie_id: &str) -> Result<Vec<Value>, String> {
        let Some(grp) = self.get_groupie(groupie_id)? else {
            return Ok(Vec::new());
        };
        Ok(grp
            .get("sharedMemories")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default())
    }

    pub fn add_groupie_memory_dedup(
        &self,
        groupie_id: &str,
        tier: &str,
        title: &str,
        content: &str,
        pinned: Option<bool>,
    ) -> Result<(Option<Value>, Value), String> {
        let mut grp = self
            .get_groupie(groupie_id)?
            .ok_or_else(|| "Groupie not found.".to_string())?;
        let mut mems = grp
            .get("sharedMemories")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let inserted = Self::insert_memory_dedup(&mut mems, tier, title, content, pinned);
        if inserted.is_some() {
            if let Some(gm) = grp.as_object_mut() {
                gm.insert("sharedMemories".into(), json!(mems));
            }
            let saved = self.upsert_groupie(&grp)?;
            Ok((inserted, saved))
        } else {
            Ok((None, grp))
        }
    }

    pub fn delete_groupie_memory_by_id(
        &self,
        groupie_id: &str,
        mem_id: &str,
    ) -> Result<(bool, Value), String> {
        let mut grp = self
            .get_groupie(groupie_id)?
            .ok_or_else(|| "Groupie not found.".to_string())?;
        let before = grp
            .get("sharedMemories")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let orig_len = before.len();
        let after: Vec<Value> = before
            .into_iter()
            .filter(|m| m.get("id").and_then(|v| v.as_str()) != Some(mem_id))
            .collect();
        let deleted = after.len() < orig_len;
        if deleted {
            if let Some(gm) = grp.as_object_mut() {
                gm.insert("sharedMemories".into(), json!(after));
            }
            let saved = self.upsert_groupie(&grp)?;
            Ok((true, saved))
        } else {
            Ok((false, grp))
        }
    }

    // ── Per-Chat Isolated Memories ──────────────────────────────────────────
    // Shared chats snapshot allowed global memory ONCE on creation/initialization;
    // all subsequent saves/deletes from a chat mutate ONLY that chat's `memories`.
    // Only the Main Assistant (`head-assistant`) may modify global shared memory.
    pub fn list_chat_memories(&self, chat_id: &str) -> Result<Vec<Value>, String> {
        let Some(chat) = self.get_chat(chat_id)? else {
            return Ok(Vec::new());
        };
        Ok(chat
            .get("memories")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(Self::normalize_memory_entry).collect())
            .unwrap_or_default())
    }

    pub fn build_initial_chat_memory_snapshot(
        &self,
        share_profile: bool,
        share_pref: bool,
        seed_groupie_id: Option<&str>,
        allow_groupie_episodic: bool,
    ) -> Vec<Value> {
        let mut snapshot: Vec<Value> = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();

        // 1. Snapshot allowed global shared memory tiers (NEVER global episodic — MA owns episodic).
        if seed_groupie_id.is_none() || share_profile || share_pref {
            let groupie_is_isolated = seed_groupie_id
                .and_then(|gid| self.get_groupie(gid).ok().flatten())
                .and_then(|g| g.get("memoryType").and_then(|v| v.as_str()).map(|s| s == "individual"))
                .unwrap_or(false);
            if !groupie_is_isolated && (share_profile || share_pref) {
                for raw in self.list_assistant_memories().unwrap_or_default() {
                    let Some(m) = Self::normalize_memory_entry(&raw) else { continue };
                    let tier = m.get("tier").and_then(|v| v.as_str()).unwrap_or("preference");
                    let allowed = match tier {
                        "user_profile" => share_profile,
                        "preference" => share_pref,
                        _ => false,
                    };
                    if allowed {
                        let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        if id.is_empty() || seen_ids.insert(id) {
                            snapshot.push(m);
                        }
                    }
                }
            }
        }

        // 2. Snapshot initial Groupie template memories (if this chat belongs to a Groupie).
        if let Some(gid) = seed_groupie_id {
            for raw in self.list_groupie_memories(gid).unwrap_or_default() {
                let Some(m) = Self::normalize_memory_entry(&raw) else { continue };
                let tier = m.get("tier").and_then(|v| v.as_str()).unwrap_or("preference");
                let allowed = match tier {
                    "user_profile" => share_profile,
                    "preference" => share_pref,
                    "episodic" => allow_groupie_episodic,
                    _ => false,
                };
                if allowed {
                    let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    if id.is_empty() || seen_ids.insert(id) {
                        snapshot.push(m);
                    }
                }
            }
        }

        if snapshot.len() > 200 {
            snapshot.truncate(200);
        }
        snapshot
    }

    /// A new chat is stored before its first message, so what `create_chat` fixed
    /// (`memorySeed`) is brought up to date until then: newer shared memories and the
    /// current sharing switches apply, while entries the user added, edited or removed
    /// in this chat stay that way. `sending` marks the first message and ends this.
    pub fn refresh_unsent_chat_seed(
        &self,
        chat: &mut Value,
        sharing_override: Option<&Value>,
        sending: bool,
    ) {
        let Some(seed) = chat.get("memorySeed").and_then(|v| v.as_array()) else {
            return;
        };
        let unsent = chat
            .get("messages")
            .and_then(|v| v.as_array())
            .is_none_or(|m| m.is_empty());
        if !unsent {
            if let Some(cm) = chat.as_object_mut() {
                cm.remove("memorySeed");
            }
            return;
        }
        let normalize = |list: &[Value]| -> Vec<Value> {
            list.iter().filter_map(Self::normalize_memory_entry).collect()
        };
        let entry_id = |m: &Value| m.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let seed = normalize(seed);
        let current = normalize(
            chat.get("memories")
                .and_then(|v| v.as_array())
                .map(Vec::as_slice)
                .unwrap_or_default(),
        );

        let groupie_id = chat
            .get("groupieId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        let sharing = sharing_override
            .filter(|v| v.is_object())
            .or_else(|| chat.get("memorySharing"));
        let flag = |key: &str| sharing.and_then(|s| s.get(key)).and_then(|v| v.as_bool()).unwrap_or(true);
        let fresh = normalize(&self.build_initial_chat_memory_snapshot(
            flag("profile"),
            flag("preference"),
            groupie_id,
            groupie_id.is_some() && flag("episodic"),
        ));

        let find = |list: &[Value], id: &str| list.iter().find(|m| entry_id(m) == id).cloned();
        let mut memories = Vec::new();
        let mut next_seed = Vec::new();
        for entry in &current {
            let id = entry_id(entry);
            match find(&seed, &id) {
                Some(seeded) if seeded == *entry => {
                    if let Some(updated) = find(&fresh, &id) {
                        next_seed.push(updated.clone());
                        memories.push(updated);
                    }
                }
                edited => {
                    next_seed.extend(edited);
                    memories.push(entry.clone());
                }
            }
        }
        // Entries the user removed stay in the seed so they are not added back.
        next_seed.extend(seed.iter().filter(|m| find(&current, &entry_id(m)).is_none()).cloned());
        for entry in fresh {
            let id = entry_id(&entry);
            if find(&seed, &id).is_none() && find(&current, &id).is_none() {
                next_seed.push(entry.clone());
                memories.push(entry);
            }
        }

        let default_prompt = if chat.get("systemPrompt").is_none() {
            self.get_ui_settings()
                .ok()
                .and_then(|s| s.get("defaultChatSystemPrompt").and_then(|v| v.as_str()).map(ToString::to_string))
                .filter(|p| !p.trim().is_empty())
        } else {
            None
        };
        if let Some(cm) = chat.as_object_mut() {
            cm.insert("memories".into(), json!(memories));
            cm.remove("promptMemoriesSnapshot");
            if sending {
                cm.remove("memorySeed");
                if let Some(prompt) = default_prompt {
                    cm.insert("systemPrompt".into(), json!(prompt));
                }
            } else {
                cm.insert("memorySeed".into(), json!(next_seed));
            }
        }
    }

    pub fn ensure_chat_memory_snapshot(
        &self,
        chat_id: &str,
        share_profile: bool,
        share_pref: bool,
        seed_groupie_id: Option<&str>,
        allow_groupie_episodic: bool,
    ) -> Result<Vec<Value>, String> {
        let Some(mut chat) = self.get_chat(chat_id)? else {
            return Ok(Vec::new());
        };
        if chat.get("memoriesInitialized").and_then(|v| v.as_bool()) == Some(true) {
            return Ok(chat
                .get("memories")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(Self::normalize_memory_entry).collect())
                .unwrap_or_default());
        }
        let snapshot = if let Some(existing) = chat.get("memories").and_then(|v| v.as_array()).filter(|a| !a.is_empty()) {
            existing.iter().filter_map(Self::normalize_memory_entry).collect()
        } else {
            self.build_initial_chat_memory_snapshot(
                share_profile,
                share_pref,
                seed_groupie_id,
                allow_groupie_episodic,
            )
        };
        if let Some(cm) = chat.as_object_mut() {
            cm.insert("memories".into(), json!(snapshot));
            cm.insert("promptMemoriesSnapshot".into(), json!(snapshot));
            cm.insert("memoriesInitialized".into(), json!(true));
        }
        self.upsert_chat(&chat)?;
        Ok(snapshot)
    }

    /// Return the session-frozen memory snapshot injected into the system prompt so mid-chat
    /// `save_memory` / `update_memory` / `delete_memory` calls do NOT invalidate the LLM prefix cache.
    /// Live `chat.memories` and `list_memories` always reflect the latest edits immediately.
    pub fn get_chat_prompt_memory_snapshot(
        &self,
        chat_id: &str,
        share_profile: bool,
        share_pref: bool,
        seed_groupie_id: Option<&str>,
        allow_groupie_episodic: bool,
    ) -> Result<Vec<Value>, String> {
        let Some(mut chat) = self.get_chat(chat_id)? else {
            return Ok(Vec::new());
        };
        if let Some(arr) = chat.get("promptMemoriesSnapshot").and_then(|v| v.as_array()) {
            return Ok(arr.iter().filter_map(Self::normalize_memory_entry).collect());
        }
        let snapshot = self.ensure_chat_memory_snapshot(
            chat_id,
            share_profile,
            share_pref,
            seed_groupie_id,
            allow_groupie_episodic,
        )?;
        // Re-fetch in case ensure_chat_memory_snapshot updated chat, then freeze once.
        if let Some(mut fresh) = self.get_chat(chat_id)? {
            if let Some(cm) = fresh.as_object_mut() {
                cm.entry("promptMemoriesSnapshot")
                    .or_insert_with(|| json!(snapshot));
            }
            let _ = self.upsert_chat(&fresh);
        } else if let Some(cm) = chat.as_object_mut() {
            cm.insert("promptMemoriesSnapshot".into(), json!(snapshot));
            let _ = self.upsert_chat(&chat);
        }
        Ok(snapshot)
    }

    pub fn add_chat_memory_dedup(
        &self,
        chat_id: &str,
        tier: &str,
        title: &str,
        content: &str,
        pinned: Option<bool>,
    ) -> Result<(Option<Value>, Value), String> {
        let mut chat = self
            .get_chat(chat_id)?
            .ok_or_else(|| "Chat not found.".to_string())?;
        let mut mems: Vec<Value> = chat
            .get("memories")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(Self::normalize_memory_entry).collect())
            .unwrap_or_default();
        let inserted = Self::insert_memory_dedup(&mut mems, tier, title, content, pinned);
        if inserted.is_some() || chat.get("memoriesInitialized").and_then(|v| v.as_bool()) != Some(true) {
            if let Some(cm) = chat.as_object_mut() {
                cm.insert("memories".into(), json!(mems));
                cm.insert("memoriesInitialized".into(), json!(true));
            }
            let saved = self.upsert_chat(&chat)?;
            Ok((inserted, saved))
        } else {
            Ok((None, chat))
        }
    }

    pub fn delete_chat_memory_by_id(
        &self,
        chat_id: &str,
        mem_id: &str,
    ) -> Result<(bool, Value), String> {
        let mut chat = self
            .get_chat(chat_id)?
            .ok_or_else(|| "Chat not found.".to_string())?;
        let before: Vec<Value> = chat
            .get("memories")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(Self::normalize_memory_entry).collect())
            .unwrap_or_default();
        let orig_len = before.len();
        let after: Vec<Value> = before
            .into_iter()
            .filter(|m| m.get("id").and_then(|v| v.as_str()) != Some(mem_id))
            .collect();
        let deleted = after.len() < orig_len;
        if deleted {
            if let Some(cm) = chat.as_object_mut() {
                cm.insert("memories".into(), json!(after));
                cm.insert("memoriesInitialized".into(), json!(true));
            }
            let saved = self.upsert_chat(&chat)?;
            Ok((true, saved))
        } else {
            Ok((false, chat))
        }
    }

    fn update_memory_in_vec(
        mems: &mut Vec<Value>,
        mem_id: &str,
        tier: Option<&str>,
        title: Option<&str>,
        content: Option<&str>,
        pinned: Option<bool>,
    ) -> Option<Value> {
        let target = mems
            .iter_mut()
            .find(|m| m.get("id").and_then(|v| v.as_str()) == Some(mem_id))?;
        let obj = target.as_object_mut()?;
        if let Some(t) = tier.map(str::trim).filter(|s| !s.is_empty()) {
            obj.insert("tier".into(), json!(Self::normalize_memory_tier(t)));
        }
        if let Some(ti) = title.map(str::trim).filter(|s| !s.is_empty()) {
            obj.insert("title".into(), json!(ti.chars().take(80).collect::<String>()));
        }
        if let Some(c) = content.map(str::trim).filter(|s| !s.is_empty()) {
            obj.insert("content".into(), json!(c));
        }
        if let Some(p) = pinned {
            obj.insert("pinned".into(), json!(p));
        }
        obj.insert("updatedAt".into(), json!(now_date_label()));
        Some(target.clone())
    }

    pub fn update_chat_memory_by_id(
        &self,
        chat_id: &str,
        mem_id: &str,
        tier: Option<&str>,
        title: Option<&str>,
        content: Option<&str>,
        pinned: Option<bool>,
    ) -> Result<(Option<Value>, Value), String> {
        let mut chat = self
            .get_chat(chat_id)?
            .ok_or_else(|| "Chat not found.".to_string())?;
        let mut mems: Vec<Value> = chat
            .get("memories")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(Self::normalize_memory_entry).collect())
            .unwrap_or_default();
        let updated = Self::update_memory_in_vec(&mut mems, mem_id, tier, title, content, pinned);
        if updated.is_some() {
            if let Some(cm) = chat.as_object_mut() {
                cm.insert("memories".into(), json!(mems));
                cm.insert("memoriesInitialized".into(), json!(true));
            }
            let saved = self.upsert_chat(&chat)?;
            Ok((updated, saved))
        } else {
            Ok((None, chat))
        }
    }

    pub fn update_assistant_memory_by_id(
        &self,
        mem_id: &str,
        tier: Option<&str>,
        title: Option<&str>,
        content: Option<&str>,
        pinned: Option<bool>,
    ) -> Result<(Option<Value>, Vec<Value>), String> {
        let mut cur = self.get_assistant()?;
        let mut mems: Vec<Value> = cur
            .get("memories")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let updated = Self::update_memory_in_vec(&mut mems, mem_id, tier, title, content, pinned);
        if updated.is_some() {
            if let Some(cm) = cur.as_object_mut() {
                cm.insert("memories".into(), json!(mems));
            }
            self.save_assistant(&cur)?;
        }
        Ok((updated, mems))
    }

    pub fn add_assistant_memory_dedup(
        &self,
        tier: &str,
        title: &str,
        content: &str,
        pinned: Option<bool>,
    ) -> Result<(Option<Value>, Vec<Value>), String> {
        let mut cur = self.get_assistant()?;
        let mut mems = cur
            .get("memories")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let inserted = Self::insert_memory_dedup(&mut mems, tier, title, content, pinned);
        if inserted.is_some() {
            if let Some(cm) = cur.as_object_mut() {
                cm.insert("memories".into(), json!(mems));
            }
            self.save_assistant(&cur)?;
        }
        Ok((inserted, mems))
    }

    pub fn delete_assistant_memory_by_id(&self, mem_id: &str) -> Result<(bool, Vec<Value>), String> {
        let mut cur = self.get_assistant()?;
        let before = cur
            .get("memories")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let orig_len = before.len();
        let after: Vec<Value> = before
            .into_iter()
            .filter(|m| m.get("id").and_then(|v| v.as_str()) != Some(mem_id))
            .collect();
        let deleted = after.len() < orig_len;
        if let Some(cm) = cur.as_object_mut() {
            cm.insert("memories".into(), json!(after));
        }
        self.save_assistant(&cur)?;
        Ok((deleted, after))
    }

    pub fn replace_assistant_memories_for_tier(
        &self,
        tier: &str,
        next_tier_entries: Vec<Value>,
    ) -> Result<Vec<Value>, String> {
        let norm_tier = Self::normalize_memory_tier(tier);
        let mut cur = self.get_assistant()?;
        let mut kept: Vec<Value> = cur
            .get("memories")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|m| m.get("tier").and_then(|v| v.as_str()) != Some(norm_tier))
            .collect();
        let mut inserted: Vec<Value> = next_tier_entries
            .into_iter()
            .filter_map(|mut v| {
                if let Some(m) = v.as_object_mut() {
                    m.insert("tier".into(), json!(norm_tier));
                }
                Self::normalize_memory_entry(&v)
            })
            .collect();
        inserted.append(&mut kept);
        if inserted.len() > 200 {
            inserted.truncate(200);
        }
        if let Some(cm) = cur.as_object_mut() {
            cm.insert("memories".into(), json!(inserted));
        }
        self.save_assistant(&cur)?;
        Ok(inserted)
    }
}
