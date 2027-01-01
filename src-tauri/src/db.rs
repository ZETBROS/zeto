mod chats;
mod memory;
mod providers;
mod workspace;
#[cfg(test)]
mod tests;

use chrono::Local;
use redb::{Database, ReadableTable, TableDefinition};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) const GROUPIES_TABLE: TableDefinition<&str, &str> = TableDefinition::new("groupies");
pub(super) const CHATS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("chats");
pub(super) const PROVIDERS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("api_providers");
pub(super) const OAUTH_TABLE: TableDefinition<&str, &str> = TableDefinition::new("oauth_connections");
pub(super) const AUTOMATIONS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("automations");
pub(super) const GOALS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("goals");
pub(super) const PLANS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("plans");
pub(super) const TASKS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("tasks");
pub(super) const PLUGINS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("plugins");
pub(super) const PS_TABS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("ps_tabs");
const KV_TABLE: TableDefinition<&str, &str> = TableDefinition::new("kv_state");
pub(super) const NICKNAMES_TABLE: TableDefinition<&str, &str> = TableDefinition::new("account_nicknames");

pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339()
}

pub fn now_date_label() -> String {
    Local::now().format("%b %-d, %Y").to_string()
}

pub fn now_time_label() -> String {
    Local::now().format("%I:%M %p").to_string()
}

pub fn now_local_stamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M").to_string()
}

pub fn mask_secret(secret: &str) -> String {
    let s = secret.trim();
    if s.is_empty() {
        return "Not configured".to_string();
    }
    if s.len() <= 10 {
        let tail = &s[s.len().saturating_sub(2)..];
        return format!("••••{tail}");
    }
    let head: String = s.chars().take(7).collect();
    let tail: String = s.chars().rev().take(4).collect::<String>().chars().rev().collect();
    format!("{head}••••••••{tail}")
}

pub fn default_home_dir() -> String {
    #[cfg(windows)]
    let fallback = PathBuf::from("C:\\");
    #[cfg(not(windows))]
    let fallback = PathBuf::from("/");
    dirs::home_dir()
        .unwrap_or(fallback)
        .to_string_lossy()
        .to_string()
}

pub fn resolve_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("ZETO_DATA_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    if let Some(cfg) = dirs::data_dir() {
        return cfg.join("Zeto").join("data");
    }
    PathBuf::from("data")
}

#[derive(Clone)]
pub struct ZetoDb {
    pub(super) db: Arc<Database>,
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
}

impl ZetoDb {
    pub fn open(data_dir: Option<PathBuf>) -> Result<Self, String> {
        let dir = data_dir.unwrap_or_else(resolve_data_dir);
        fs::create_dir_all(&dir).map_err(|e| format!("Failed to create data dir: {e}"))?;
        let db_path = dir.join("zeto.redb");
        let db = Database::create(&db_path).map_err(|e| format!("Failed to open redb: {e}"))?;

        let instance = Self {
            db: Arc::new(db),
            data_dir: dir,
            db_path,
        };
        instance.init_tables()?;
        instance.seed_if_empty()?;
        instance.migrate_plaintext_secrets()?;
        Ok(instance)
    }

    fn init_tables(&self) -> Result<(), String> {
        let write_txn = self.db.begin_write().map_err(|e| e.to_string())?;
        {
            let _ = write_txn.open_table(GROUPIES_TABLE).map_err(|e| e.to_string())?;
            let _ = write_txn.open_table(CHATS_TABLE).map_err(|e| e.to_string())?;
            let _ = write_txn.open_table(PROVIDERS_TABLE).map_err(|e| e.to_string())?;
            let _ = write_txn.open_table(OAUTH_TABLE).map_err(|e| e.to_string())?;
            let _ = write_txn.open_table(AUTOMATIONS_TABLE).map_err(|e| e.to_string())?;
            let _ = write_txn.open_table(GOALS_TABLE).map_err(|e| e.to_string())?;
            let _ = write_txn.open_table(PLANS_TABLE).map_err(|e| e.to_string())?;
            let _ = write_txn.open_table(TASKS_TABLE).map_err(|e| e.to_string())?;
            let _ = write_txn.open_table(PLUGINS_TABLE).map_err(|e| e.to_string())?;
            let _ = write_txn.open_table(PS_TABS_TABLE).map_err(|e| e.to_string())?;
            let _ = write_txn.open_table(KV_TABLE).map_err(|e| e.to_string())?;
            let _ = write_txn.open_table(NICKNAMES_TABLE).map_err(|e| e.to_string())?;
        }
        write_txn.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    fn seed_if_empty(&self) -> Result<(), String> {
        if self.get_kv("seeded_v1")?.is_some() {
            return Ok(());
        }

        let home = default_home_dir();
        let stamp = format!("{} · {}", now_date_label(), now_time_label());
        let today = now_date_label();

        // Default Groupie
        self.upsert_groupie(&json!({
            "id": "grp-workspace",
            "name": "My Workspace",
            "description": "Primary local workspace with shared memory and agent instructions.",
            "workspaceName": "My Workspace",
            "workspacePath": home,
            "createdAt": stamp,
            "memoryType": "default",
            "agentInstructions": "Be concise, accurate, and verify changes before finishing.",
            "sharedMemories": [],
            "sourceFiles": [],
            "sortOrder": 0
        }))?;

        // Default Assistant
        self.set_kv("assistant_profile", &json!({
            "id": "head-assistant",
            "name": "Zeto",
            "role": "Personal Head Agent",
            "modelId": "",
            "reasoningEffort": "medium",
            "voiceId": "juniper",
            "instructions": "You are Zeto, a local-first AI assistant by ZetBros. Help the user plan, code, research, automate tasks, and generate documents.",
            "memories": [
                {
                    "id": "mem-profile-1",
                    "tier": "user_profile",
                    "title": "Workspace Platform",
                    "content": format!("Running local Rust Zeto desktop harness on {}.", std::env::consts::OS),
                    "pinned": true,
                    "updatedAt": today
                }
            ],
            "messages": []
        }))?;

        // Default API Providers (empty models until fetched via API key / local endpoint)
        let providers = vec![
            json!({
                "id": "prov-anthropic",
                "name": "Anthropic Claude API",
                "provider": "anthropic",
                "apiKey": "",
                "maskedKey": "Not configured",
                "hasKey": false,
                "endpoint": "https://api.anthropic.com/v1",
                "models": [],
                "status": "unconfigured",
                "latencyLabel": "Not configured",
                "sortOrder": 0
            }),
            json!({
                "id": "prov-openai",
                "name": "OpenAI API",
                "provider": "openai",
                "apiKey": "",
                "maskedKey": "Not configured",
                "hasKey": false,
                "endpoint": "https://api.openai.com/v1",
                "models": [],
                "status": "unconfigured",
                "latencyLabel": "Not configured",
                "sortOrder": 1
            }),
            json!({
                "id": "prov-gemini",
                "name": "Google Gemini API",
                "provider": "gemini",
                "apiKey": "",
                "maskedKey": "Not configured",
                "hasKey": false,
                "endpoint": "https://generativelanguage.googleapis.com/v1beta",
                "models": [],
                "status": "unconfigured",
                "latencyLabel": "Not configured",
                "sortOrder": 2
            }),
            json!({
                "id": "prov-deepseek",
                "name": "DeepSeek API",
                "provider": "deepseek",
                "apiKey": "",
                "maskedKey": "Not configured",
                "hasKey": false,
                "endpoint": "https://api.deepseek.com/v1",
                "models": [],
                "status": "unconfigured",
                "latencyLabel": "Not configured",
                "sortOrder": 3
            }),
            json!({
                "id": "prov-ollama",
                "name": "Local",
                "provider": "ollama",
                "apiKey": "",
                "maskedKey": "Local",
                "hasKey": true,
                "endpoint": "http://127.0.0.1:11434/v1",
                "models": [],
                "status": "local",
                "latencyLabel": "Local",
                "sortOrder": 4
            }),
            json!({
                "id": "prov-grok",
                "name": "xAI Grok API",
                "provider": "grok",
                "apiKey": "",
                "maskedKey": "Not configured",
                "hasKey": false,
                "endpoint": "https://api.x.ai/v1",
                "models": [],
                "status": "unconfigured",
                "latencyLabel": "Not configured",
                "sortOrder": 5
            }),
        ];
        for p in providers {
            self.upsert_provider(&p)?;
        }

        // Default OAuth Connection (ZetBros only; sign-in & subscription credits coming soon)
        self.upsert_oauth(&Self::default_zetbros_oauth())?;

        // Default PowerShell Tab (clean prompt, zero banner lines)
        self.upsert_ps_tab(&json!({
            "id": "ps-1",
            "title": "PS 1: terminal",
            "cwd": home,
            "lines": [],
            "sortOrder": 0
        }))?;

        // Default UI Settings
        self.set_kv("ui_settings", &json!({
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
            "autoDeleteDays": Value::Null
        }))?;

        // Default Routing
        self.set_kv("model_routing", &json!({
            "headAgentModelId": "",
            "codingModelId": "",
            "visionModelId": "",
            "fallbackModelId": ""
        }))?;

        // Default Account (optional ZetBros sign-in — Zeto works fully without logging in)
        self.set_kv("account_profile", &json!({
            "email": "",
            "nickname": "",
            "signedIn": false
        }))?;

        self.set_kv("seeded_v1", &json!(true))?;
        Ok(())
    }

    // ── Generic KV & table helpers ──────────────────────────────────────────
    pub fn get_kv(&self, key: &str) -> Result<Option<Value>, String> {
        let read_txn = self.db.begin_read().map_err(|e| e.to_string())?;
        let table = read_txn.open_table(KV_TABLE).map_err(|e| e.to_string())?;
        match table.get(key).map_err(|e| e.to_string())? {
            Some(v) => {
                let parsed: Value = serde_json::from_str(v.value()).map_err(|e| e.to_string())?;
                Ok(Some(parsed))
            }
            None => Ok(None),
        }
    }

    pub fn set_kv(&self, key: &str, val: &Value) -> Result<(), String> {
        let encoded = serde_json::to_string(val).map_err(|e| e.to_string())?;
        let write_txn = self.db.begin_write().map_err(|e| e.to_string())?;
        {
            let mut table = write_txn.open_table(KV_TABLE).map_err(|e| e.to_string())?;
            table.insert(key, encoded.as_str()).map_err(|e| e.to_string())?;
        }
        write_txn.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub(super) fn list_table(&self, def: TableDefinition<&str, &str>) -> Result<Vec<Value>, String> {
        let read_txn = self.db.begin_read().map_err(|e| e.to_string())?;
        let table = read_txn.open_table(def).map_err(|e| e.to_string())?;
        let mut items = Vec::new();
        for entry in table.iter().map_err(|e| e.to_string())? {
            let (_, val) = entry.map_err(|e| e.to_string())?;
            if let Ok(parsed) = serde_json::from_str::<Value>(val.value()) {
                items.push(parsed);
            }
        }
        items.sort_by_key(|v| v.get("sortOrder").and_then(|s| s.as_i64()).unwrap_or(9999));
        Ok(items)
    }

    pub(super) fn get_table_item(&self, def: TableDefinition<&str, &str>, id: &str) -> Result<Option<Value>, String> {
        let read_txn = self.db.begin_read().map_err(|e| e.to_string())?;
        let table = read_txn.open_table(def).map_err(|e| e.to_string())?;
        match table.get(id).map_err(|e| e.to_string())? {
            Some(v) => Ok(serde_json::from_str(v.value()).ok()),
            None => Ok(None),
        }
    }

    pub(super) fn put_table_item(&self, def: TableDefinition<&str, &str>, id: &str, val: &Value) -> Result<(), String> {
        let encoded = serde_json::to_string(val).map_err(|e| e.to_string())?;
        let write_txn = self.db.begin_write().map_err(|e| e.to_string())?;
        {
            let mut table = write_txn.open_table(def).map_err(|e| e.to_string())?;
            table.insert(id, encoded.as_str()).map_err(|e| e.to_string())?;
        }
        write_txn.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub(super) fn delete_table_item(&self, def: TableDefinition<&str, &str>, id: &str) -> Result<bool, String> {
        let write_txn = self.db.begin_write().map_err(|e| e.to_string())?;
        let existed = {
            let mut table = write_txn.open_table(def).map_err(|e| e.to_string())?;
            let removed = table.remove(id).map_err(|e| e.to_string())?.is_some();
            removed
        };
        write_txn.commit().map_err(|e| e.to_string())?;
        Ok(existed)
    }

    pub(super) fn list_sorted_by_updated(&self, table: TableDefinition<&str, &str>) -> Result<Vec<Value>, String> {
        let mut items = self.list_table(table)?;
        items.sort_by(|a, b| {
            let ta = a.get("updatedAt").and_then(|v| v.as_str()).unwrap_or("");
            let tb = b.get("updatedAt").and_then(|v| v.as_str()).unwrap_or("");
            tb.cmp(ta)
        });
        Ok(items)
    }

    pub(super) fn upsert_stamped(&self, table: TableDefinition<&str, &str>, val: &Value, label: &str) -> Result<Value, String> {
        let id = val
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("{label} missing id"))?;
        let mut obj = val.clone();
        if let Some(m) = obj.as_object_mut() {
            let now = now_iso();
            m.insert("updatedAt".into(), json!(now));
            m.entry("createdAt").or_insert_with(|| json!(now));
        }
        self.put_table_item(table, id, &obj)?;
        Ok(obj)
    }

    pub fn artifacts_dir(&self) -> PathBuf {
        let p = self.data_dir.join("artifacts");
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn exists_dir(p: &str) -> bool {
        Path::new(p).is_dir()
    }
}
