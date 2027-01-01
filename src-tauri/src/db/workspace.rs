use super::{
    ZetoDb, AUTOMATIONS_TABLE, GOALS_TABLE, NICKNAMES_TABLE, PLANS_TABLE, PLUGINS_TABLE,
    PS_TABS_TABLE, TASKS_TABLE,
};
use serde_json::{json, Map, Value};

impl ZetoDb {
    // ── Automations & Plugins ───────────────────────────────────────────────
    pub fn list_automations(&self) -> Result<Vec<Value>, String> {
        self.list_table(AUTOMATIONS_TABLE)
    }

    pub fn get_automation(&self, id: &str) -> Result<Option<Value>, String> {
        self.get_table_item(AUTOMATIONS_TABLE, id)
    }

    pub fn upsert_automation(&self, val: &Value) -> Result<Value, String> {
        let id = val.get("id").and_then(|v| v.as_str()).ok_or("Automation missing id")?;
        self.put_table_item(AUTOMATIONS_TABLE, id, val)?;
        Ok(val.clone())
    }

    pub fn delete_automation(&self, id: &str) -> Result<bool, String> {
        self.delete_table_item(AUTOMATIONS_TABLE, id)
    }

    // ── Goals, Plans & Tasks ────────────────────────────────────────────────
    pub fn list_goals(&self) -> Result<Vec<Value>, String> {
        self.list_sorted_by_updated(GOALS_TABLE)
    }
    pub fn get_goal(&self, id: &str) -> Result<Option<Value>, String> {
        self.get_table_item(GOALS_TABLE, id)
    }
    pub fn upsert_goal(&self, val: &Value) -> Result<Value, String> {
        self.upsert_stamped(GOALS_TABLE, val, "Goal")
    }
    pub fn delete_goal(&self, id: &str) -> Result<bool, String> {
        self.delete_table_item(GOALS_TABLE, id)
    }

    pub fn list_plans(&self) -> Result<Vec<Value>, String> {
        self.list_sorted_by_updated(PLANS_TABLE)
    }
    pub fn get_plan(&self, id: &str) -> Result<Option<Value>, String> {
        self.get_table_item(PLANS_TABLE, id)
    }
    pub fn upsert_plan(&self, val: &Value) -> Result<Value, String> {
        self.upsert_stamped(PLANS_TABLE, val, "Plan")
    }
    pub fn delete_plan(&self, id: &str) -> Result<bool, String> {
        self.delete_table_item(PLANS_TABLE, id)
    }

    pub fn list_tasks(&self) -> Result<Vec<Value>, String> {
        self.list_sorted_by_updated(TASKS_TABLE)
    }
    pub fn get_task(&self, id: &str) -> Result<Option<Value>, String> {
        self.get_table_item(TASKS_TABLE, id)
    }
    pub fn upsert_task(&self, val: &Value) -> Result<Value, String> {
        self.upsert_stamped(TASKS_TABLE, val, "Task")
    }
    pub fn delete_task(&self, id: &str) -> Result<bool, String> {
        self.delete_table_item(TASKS_TABLE, id)
    }
    /// When every task belonging to `chat_id` has status `done`, drop them all
    /// so completed task batches never leak into later requests or follow-ups.
    pub fn prune_completed_tasks_if_all_done(&self, chat_id: &str) -> Vec<String> {
        let cid = chat_id.trim();
        if cid.is_empty() {
            return Vec::new();
        }
        let chat_tasks: Vec<Value> = self
            .list_tasks()
            .unwrap_or_default()
            .into_iter()
            .filter(|t| t.get("chatId").and_then(|v| v.as_str()) == Some(cid))
            .collect();
        if chat_tasks.is_empty() {
            return Vec::new();
        }
        let any_open = chat_tasks.iter().any(|t| {
            !t.get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("todo")
                .trim()
                .eq_ignore_ascii_case("done")
        });
        if any_open {
            return Vec::new();
        }
        let mut deleted = Vec::new();
        for t in chat_tasks {
            if let Some(id) = t.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                if self.delete_task(id).unwrap_or(false) {
                    deleted.push(id.to_string());
                }
            }
        }
        deleted
    }

    pub fn list_plugins(&self) -> Result<Vec<Value>, String> {
        self.list_table(PLUGINS_TABLE)
    }

    pub fn get_plugin(&self, id: &str) -> Result<Option<Value>, String> {
        self.get_table_item(PLUGINS_TABLE, id)
    }

    pub fn upsert_plugin(&self, val: &Value) -> Result<Value, String> {
        let id = val.get("id").and_then(|v| v.as_str()).ok_or("Plugin missing id")?;
        self.put_table_item(PLUGINS_TABLE, id, val)?;
        Ok(val.clone())
    }

    pub fn delete_plugin(&self, id: &str) -> Result<bool, String> {
        self.delete_table_item(PLUGINS_TABLE, id)
    }

    // ── PowerShell Tabs ─────────────────────────────────────────────────────
    pub fn list_ps_tabs(&self) -> Result<Vec<Value>, String> {
        self.list_table(PS_TABS_TABLE)
    }

    pub fn get_ps_tab(&self, id: &str) -> Result<Option<Value>, String> {
        self.get_table_item(PS_TABS_TABLE, id)
    }

    pub fn upsert_ps_tab(&self, val: &Value) -> Result<Value, String> {
        let id = val.get("id").and_then(|v| v.as_str()).ok_or("PS tab missing id")?;
        self.put_table_item(PS_TABS_TABLE, id, val)?;
        Ok(val.clone())
    }

    pub fn delete_ps_tab(&self, id: &str) -> Result<bool, String> {
        self.delete_table_item(PS_TABS_TABLE, id)
    }

    // ── UI Settings, Routing & Account ──────────────────────────────────────
    pub fn get_ui_settings(&self) -> Result<Value, String> {
        Ok(self.get_kv("ui_settings")?.unwrap_or_else(|| json!({
            "theme": "dark",
            "leftWidth": 276,
            "rightWidth": 520,
            "leftCollapsed": false,
            "rightCollapsed": false,
            "computerUseEnabled": true,
            "browserSkillEnabled": true,
            "notifyOnComplete": true,
            "notifyOnApproval": true,
            "notifySound": false,
            "autoArchiveDays": Value::Null,
            "autoDeleteDays": Value::Null,
            "defaultChatFolder": ""
        })))
    }

    pub fn patch_ui_settings(&self, patch: &Map<String, Value>) -> Result<Value, String> {
        let mut cur = self.get_ui_settings()?;
        if let Some(m) = cur.as_object_mut() {
            for (k, v) in patch {
                m.insert(k.clone(), v.clone());
            }
        }
        self.set_kv("ui_settings", &cur)?;
        Ok(cur)
    }

    pub fn get_routing(&self) -> Result<Value, String> {
        let mut val = self.get_kv("model_routing")?.unwrap_or_else(|| json!({
            "headAgentModelId": "",
            "codingModelId": "",
            "visionModelId": "",
            "fallbackModelId": ""
        }));
        if let Ok(valid_models) = self.configured_model_ids() {
            if let Some(m) = val.as_object_mut() {
                let stale_keys: Vec<String> = m
                    .iter()
                    .filter_map(|(k, v)| {
                        v.as_str()
                            .filter(|s| !s.trim().is_empty() && !Self::is_configured_model(&valid_models, s))
                            .map(|_| k.clone())
                    })
                    .collect();
                for k in stale_keys {
                    m.insert(k, json!(""));
                }
            }
        }
        Ok(val)
    }

    pub fn patch_routing(&self, patch: &Map<String, Value>) -> Result<Value, String> {
        let mut cur = self.get_routing()?;
        if let Some(m) = cur.as_object_mut() {
            for (k, v) in patch {
                m.insert(k.clone(), v.clone());
            }
        }
        self.set_kv("model_routing", &cur)?;
        Ok(cur)
    }

    pub fn get_account(&self) -> Result<Value, String> {
        Ok(self.get_kv("account_profile")?.unwrap_or_else(|| json!({
            "email": "",
            "nickname": "",
            "signedIn": false
        })))
    }

    pub fn is_nickname_available(&self, nickname: &str, current_email: &str) -> Result<bool, String> {
        let key = nickname.trim().to_lowercase();
        if key.is_empty() {
            return Ok(false);
        }
        let read_txn = self.db.begin_read().map_err(|e| e.to_string())?;
        let table = read_txn.open_table(NICKNAMES_TABLE).map_err(|e| e.to_string())?;
        match table.get(key.as_str()).map_err(|e| e.to_string())? {
            Some(owner) => Ok(owner.value().eq_ignore_ascii_case(current_email)),
            None => Ok(true),
        }
    }

    pub fn reserve_nickname(&self, nickname: &str, email: &str) -> Result<(), String> {
        let key = nickname.trim().to_lowercase();
        if key.is_empty() {
            return Err("Nickname cannot be empty.".into());
        }
        let write_txn = self.db.begin_write().map_err(|e| e.to_string())?;
        {
            let mut table = write_txn.open_table(NICKNAMES_TABLE).map_err(|e| e.to_string())?;
            table.insert(key.as_str(), email).map_err(|e| e.to_string())?;
        }
        write_txn.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn update_nickname(&self, new_nickname: &str) -> Result<Value, String> {
        let clean = new_nickname.trim();
        if clean.is_empty() || clean.chars().count() > 64 {
            return Err("Preferred name must be 1–64 characters.".into());
        }
        if clean.chars().any(|c| c.is_control()) {
            return Err("Preferred name cannot contain control characters.".into());
        }
        let mut acc = self.get_account()?;
        let email = acc.get("email").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let old_nick = acc.get("nickname").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();

        let write_txn = self.db.begin_write().map_err(|e| e.to_string())?;
        {
            let mut table = write_txn.open_table(NICKNAMES_TABLE).map_err(|e| e.to_string())?;
            if !old_nick.is_empty() && old_nick != clean.to_lowercase() {
                let _ = table.remove(old_nick.as_str());
            }
            table.insert(clean.to_lowercase().as_str(), email.as_str()).map_err(|e| e.to_string())?;
        }
        write_txn.commit().map_err(|e| e.to_string())?;

        if let Some(m) = acc.as_object_mut() {
            m.insert("nickname".into(), json!(clean));
        }
        self.set_kv("account_profile", &acc)?;
        Ok(acc)
    }

    pub fn delete_account(&self) -> Result<(), String> {
        let mut acc = self.get_account()?;
        let old_nick = acc.get("nickname").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
        if !old_nick.is_empty() {
            let write_txn = self.db.begin_write().map_err(|e| e.to_string())?;
            {
                let mut table = write_txn.open_table(NICKNAMES_TABLE).map_err(|e| e.to_string())?;
                let _ = table.remove(old_nick.as_str());
            }
            write_txn.commit().map_err(|e| e.to_string())?;
        }
        if let Some(m) = acc.as_object_mut() {
            m.insert("email".into(), json!(""));
            m.insert("nickname".into(), json!(""));
            m.insert("signedIn".into(), json!(false));
        }
        self.set_kv("account_profile", &acc)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prunes_chat_tasks_only_when_all_are_done() {
        let dir = std::env::temp_dir().join(format!("zeto-task-prune-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");

        let t1 = db.upsert_task(&json!({ "id": "t1", "title": "One", "status": "done", "chatId": "chat-a" })).unwrap();
        let _t2 = db.upsert_task(&json!({ "id": "t2", "title": "Two", "status": "todo", "chatId": "chat-a" })).unwrap();
        let _tb = db.upsert_task(&json!({ "id": "tb", "title": "Other", "status": "done", "chatId": "chat-b" })).unwrap();

        // While chat-a still has an open task, keep completed t1 visible.
        assert!(db.prune_completed_tasks_if_all_done("chat-a").is_empty());
        assert!(db.get_task("t1").unwrap().is_some());

        // Complete t2 -> both t1 and t2 are dropped; chat-b is untouched.
        db.upsert_task(&json!({ "id": "t2", "title": "Two", "status": "done", "chatId": "chat-a" })).unwrap();
        let mut deleted = db.prune_completed_tasks_if_all_done("chat-a");
        deleted.sort();
        assert_eq!(deleted, vec!["t1".to_string(), "t2".to_string()]);
        assert!(db.get_task(t1["id"].as_str().unwrap()).unwrap().is_none());
        assert!(db.get_task("t2").unwrap().is_none());
        assert!(db.get_task("tb").unwrap().is_some());

        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
