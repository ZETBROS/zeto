use super::{mask_secret, ZetoDb, OAUTH_TABLE, PROVIDERS_TABLE};
use serde_json::{json, Value};
use std::collections::HashSet;

impl ZetoDb {
    // ── API Providers ───────────────────────────────────────────────────────
    pub fn is_local_provider(provider: &str, endpoint: &str) -> bool {
        if provider.eq_ignore_ascii_case("ollama") {
            return true;
        }
        let ep = endpoint.trim().to_ascii_lowercase();
        ep.starts_with("http://127.0.0.1")
            || ep.starts_with("https://127.0.0.1")
            || ep.starts_with("http://localhost")
            || ep.starts_with("https://localhost")
            || ep.starts_with("http://[::1]")
            || ep.starts_with("https://[::1]")
    }

    /// True when any stored secret is an AES-GCM envelope, so a vault master key must
    /// already exist. Covers every place encrypted records are written.
    #[cfg_attr(windows, allow(dead_code))]
    pub(crate) fn has_vault_encrypted_records(&self) -> Result<bool, String> {
        fn is_vault(value: Option<&Value>) -> bool {
            value
                .and_then(Value::as_str)
                .is_some_and(|s| s.trim().starts_with("aesgcm:v1:"))
        }
        let providers = self.list_table(PROVIDERS_TABLE)?;
        if providers.iter().any(|p| is_vault(p.get("apiKey"))) {
            return Ok(true);
        }
        let oauth = self.list_table(OAUTH_TABLE)?;
        if oauth
            .iter()
            .any(|o| is_vault(o.get("accessToken")) || is_vault(o.get("refreshToken")))
        {
            return Ok(true);
        }
        let credentials = self.get_kv("encrypted_credentials")?;
        let credentials = credentials.as_ref().and_then(Value::as_array);
        if credentials
            .into_iter()
            .flatten()
            .any(|c| is_vault(c.get("ciphertext")))
        {
            return Ok(true);
        }
        let connectors = self.get_kv("messaging_connectors")?;
        let connectors = connectors.as_ref().and_then(Value::as_array);
        Ok(connectors
            .into_iter()
            .flatten()
            .filter_map(|c| c.get("config").and_then(Value::as_object))
            .any(|config| config.values().any(|v| is_vault(Some(v)))))
    }

    fn decrypt_provider_secret(raw: &str) -> String {
        crate::credentials::decrypt_secret_str(raw).unwrap_or_else(|_| raw.to_string())
    }

    fn sanitize_provider(mut v: Value, include_secret: bool) -> Value {
        if let Some(m) = v.as_object_mut() {
            let stored_key = m.get("apiKey").and_then(|k| k.as_str()).unwrap_or("").to_string();
            let raw_key = Self::decrypt_provider_secret(&stored_key);
            let provider = m.get("provider").and_then(|p| p.as_str()).unwrap_or("").to_string();
            let endpoint = m.get("endpoint").and_then(|e| e.as_str()).unwrap_or("").to_string();
            let is_local = Self::is_local_provider(&provider, &endpoint);
            let has_key = is_local || !raw_key.trim().is_empty();
            m.insert("hasKey".into(), json!(has_key));
            if !is_local {
                m.insert("maskedKey".into(), json!(mask_secret(&raw_key)));
                if raw_key.trim().is_empty() {
                    m.insert("models".into(), json!([]));
                }
            } else {
                if raw_key.trim().is_empty() {
                    m.insert("maskedKey".into(), json!("Local"));
                    let cur_status = m.get("status").and_then(|s| s.as_str()).unwrap_or("");
                    if cur_status.is_empty() || cur_status == "unconfigured" {
                        m.insert("status".into(), json!("local"));
                    }
                } else {
                    m.insert("maskedKey".into(), json!(mask_secret(&raw_key)));
                }
            }
            if include_secret {
                m.insert("apiKey".into(), json!(raw_key));
            } else {
                m.remove("apiKey");
            }
        }
        v
    }

    pub fn list_providers(&self, include_secrets: bool) -> Result<Vec<Value>, String> {
        Ok(self
            .list_table(PROVIDERS_TABLE)?
            .into_iter()
            .map(|v| Self::sanitize_provider(v, include_secrets))
            .collect())
    }

    pub fn configured_model_ids(&self) -> Result<HashSet<String>, String> {
        let mut set = HashSet::new();
        for p in self.list_providers(false)? {
            if !p.get("hasKey").and_then(|v| v.as_bool()).unwrap_or(false) {
                continue;
            }
            if let Some(models) = p.get("models").and_then(|v| v.as_array()) {
                for m in models {
                    if let Some(id) = m.as_str() {
                        let trimmed = id.trim();
                        if !trimmed.is_empty() {
                            set.insert(trimmed.to_lowercase());
                        }
                    }
                }
            }
        }
        if crate::server::desktop_auth::load_token_named(crate::server::desktop_auth::DESKTOP_CRED_TARGET).is_some()
            && self
                .get_account()
                .ok()
                .and_then(|a| a.get("signedIn").and_then(|v| v.as_bool()))
                .unwrap_or(false)
        {
            for id in crate::server::desktop_models::load_selected_model_ids(self) {
                let trimmed = id.trim();
                if !trimmed.is_empty() {
                    set.insert(trimmed.to_lowercase());
                }
            }
        }
        Ok(set)
    }

    pub(super) fn is_configured_model(valid: &HashSet<String>, model_id: &str) -> bool {
        let trimmed = model_id.trim();
        !trimmed.is_empty() && valid.contains(&trimmed.to_lowercase())
    }

    pub fn get_provider(&self, id: &str, include_secret: bool) -> Result<Option<Value>, String> {
        Ok(self
            .get_table_item(PROVIDERS_TABLE, id)?
            .map(|v| Self::sanitize_provider(v, include_secret)))
    }

    pub fn upsert_provider(&self, val: &Value) -> Result<Value, String> {
        let id = val
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Provider missing id".to_string())?;
        let mut to_store = val.clone();
        if let Some(m) = to_store.as_object_mut() {
            if let Some(raw_key) = m.get("apiKey").and_then(|v| v.as_str()).map(ToString::to_string) {
                let plain = Self::decrypt_provider_secret(&raw_key);
                let provider = m.get("provider").and_then(|p| p.as_str()).unwrap_or("");
                let endpoint = m.get("endpoint").and_then(|e| e.as_str()).unwrap_or("");
                let is_local = Self::is_local_provider(provider, endpoint);
                m.insert(
                    "maskedKey".into(),
                    json!(if is_local && plain.trim().is_empty() {
                        "Local".to_string()
                    } else {
                        mask_secret(&plain)
                    }),
                );
                m.insert("hasKey".into(), json!(is_local || !plain.trim().is_empty()));
                if !plain.trim().is_empty() {
                    let encrypted = crate::credentials::encrypt_secret_str(self, &plain)?;
                    m.insert("apiKey".into(), json!(encrypted));
                } else {
                    m.insert("apiKey".into(), json!(""));
                }
            }
        }
        self.put_table_item(PROVIDERS_TABLE, id, &to_store)?;
        Ok(Self::sanitize_provider(to_store, false))
    }

    pub fn delete_provider(&self, id: &str) -> Result<bool, String> {
        self.delete_table_item(PROVIDERS_TABLE, id)
    }

    // ── OAuth Connections (ZetBros only) ────────────────────────────────────
    pub(super) fn default_zetbros_oauth() -> Value {
        json!({
            "id": "oauth-zetbros",
            "name": "ZetBros",
            "provider": "zetbros",
            "description": "Sign in with your zeto.zetbros.com account to sync credits and usage.",
            "connected": false,
            "comingSoon": false,
            "handle": "",
            "scopes": ["openid", "profile", "credits:read", "usage:read"],
            "lastSync": "Never",
            "accessToken": "",
            "refreshToken": "",
            "sortOrder": 0
        })
    }

    fn sanitize_oauth(mut v: Value, include_secret: bool) -> Value {
        if let Some(m) = v.as_object_mut() {
            if include_secret {
                for field in ["accessToken", "refreshToken"] {
                    if let Some(stored) = m.get(field).and_then(|x| x.as_str()).map(ToString::to_string) {
                        let plain = Self::decrypt_provider_secret(&stored);
                        m.insert(field.into(), json!(plain));
                    }
                }
            } else {
                m.remove("accessToken");
                m.remove("refreshToken");
            }
            if m.get("id").and_then(|x| x.as_str()) == Some("oauth-zetbros") {
                m.insert("comingSoon".into(), json!(false));
            }
        }
        v
    }

    pub fn list_oauth(&self, include_secrets: bool) -> Result<Vec<Value>, String> {
        const SUPPORTED: [&str; 1] = ["oauth-zetbros"];
        let mut list: Vec<Value> = self
            .list_table(OAUTH_TABLE)?
            .into_iter()
            .filter(|v| {
                v.get("id")
                    .and_then(|id| id.as_str())
                    .map(|id| SUPPORTED.contains(&id))
                    .unwrap_or(false)
            })
            .map(|v| Self::sanitize_oauth(v, include_secrets))
            .collect();
        if list.is_empty() {
            let zb = Self::default_zetbros_oauth();
            let _ = self.upsert_oauth(&zb);
            list.push(Self::sanitize_oauth(zb, include_secrets));
        }
        Ok(list)
    }

    pub fn get_oauth(&self, id: &str, include_secret: bool) -> Result<Option<Value>, String> {
        if id != "oauth-zetbros" {
            return Ok(None);
        }
        Ok(self
            .get_table_item(OAUTH_TABLE, id)?
            .map(|v| Self::sanitize_oauth(v, include_secret)))
    }

    pub fn upsert_oauth(&self, val: &Value) -> Result<Value, String> {
        let id = val
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "OAuth connection missing id".to_string())?;
        let mut to_store = val.clone();
        if let Some(m) = to_store.as_object_mut() {
            for field in ["accessToken", "refreshToken"] {
                if let Some(raw) = m.get(field).and_then(|v| v.as_str()).map(ToString::to_string) {
                    let plain = Self::decrypt_provider_secret(&raw);
                    if !plain.trim().is_empty() {
                        let encrypted = crate::credentials::encrypt_secret_str(self, &plain)?;
                        m.insert(field.into(), json!(encrypted));
                    } else {
                        m.insert(field.into(), json!(""));
                    }
                }
            }
        }
        self.put_table_item(OAUTH_TABLE, id, &to_store)?;
        Ok(Self::sanitize_oauth(to_store, false))
    }

    /// One-time idempotent startup migration:
    /// 1) Re-encrypts any legacy plaintext LLM provider `apiKey` or OAuth tokens at rest via DPAPI.
    /// 2) Removes legacy hardcoded third-party OAuth rows (`oauth-openrouter`, `oauth-openai`, etc.)
    ///    and ensures `oauth-zetbros` exists.
    pub fn migrate_plaintext_secrets(&self) -> Result<(), String> {
        // 1. Encrypt any plaintext provider API keys & normalize legacy "Local Ollama" display name
        for mut raw in self.list_table(PROVIDERS_TABLE)? {
            let mut dirty = false;
            let prov_id = raw.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let prov_name = raw.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if prov_id == "prov-ollama"
                && (prov_name == "Local Ollama / llama.cpp" || prov_name == "Local Ollama")
            {
                if let Some(m) = raw.as_object_mut() {
                    m.insert("name".into(), json!("Local"));
                    dirty = true;
                }
            }
            if let Some(key) = raw.get("apiKey").and_then(|v| v.as_str()) {
                let trimmed = key.trim();
                if !trimmed.is_empty() && !crate::credentials::is_encrypted_envelope(trimmed) {
                    dirty = true;
                }
            }
            if dirty {
                let _ = self.upsert_provider(&raw);
            }
        }

        // 2. Remove legacy third-party OAuth records & encrypt any plaintext ZetBros tokens
        let mut has_zetbros = false;
        for raw in self.list_table(OAUTH_TABLE)? {
            let id = raw.get("id").and_then(|v| v.as_str()).unwrap_or("");
            if id != "oauth-zetbros" {
                if !id.is_empty() {
                    let _ = self.delete_table_item(OAUTH_TABLE, id);
                }
                continue;
            }
            has_zetbros = true;
            let needs_encrypt = ["accessToken", "refreshToken"].iter().any(|field| {
                raw.get(*field)
                    .and_then(|v| v.as_str())
                    .map(|s| !s.trim().is_empty() && !crate::credentials::is_encrypted_envelope(s))
                    .unwrap_or(false)
            });
            if needs_encrypt {
                let _ = self.upsert_oauth(&raw);
            }
        }
        if !has_zetbros {
            let _ = self.upsert_oauth(&Self::default_zetbros_oauth());
        }

        // 3. Remove legacy built-in Web Crawler agent chat (MA now calls web_search directly).
        let _ = self.delete_chat("agent-web-crawler");
        Ok(())
    }
}
