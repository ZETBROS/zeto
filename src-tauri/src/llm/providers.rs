use super::*;
use base64::Engine;
use rand::RngCore;
use sha2::{Digest, Sha256};

pub const MODEL_GUIDE_URL: &str = "https://github.com/zetbros/zeto/blob/main/docs/MODELS.md";
pub const MODEL_GUIDE_RAW_URL: &str =
    "https://raw.githubusercontent.com/zetbros/zeto/main/docs/MODELS.md";

impl LlmService {
    /// Extracts vision/image input capability strictly from provider API metadata
    /// (zero hardcoded model names). Returns `None` when the API omits modality data.
    pub fn vision_support_from_metadata(raw: &Value) -> Option<bool> {
        for ptr in [
            "/capabilities/vision",
            "/capabilities/image_input",
            "/capabilities/multimodal",
            "/vision",
            "/supports_vision",
            "/supportsVision",
        ] {
            if let Some(b) = raw.pointer(ptr).and_then(|v| v.as_bool()) {
                return Some(b);
            }
        }
        if let Some(caps) = raw.get("capabilities").and_then(|v| v.as_array()) {
            let has_vision = caps.iter().any(|x| {
                x.as_str()
                    .map(|s| {
                        let lo = s.trim().to_ascii_lowercase();
                        lo == "vision" || lo == "image" || lo == "multimodal"
                    })
                    .unwrap_or(false)
            });
            if has_vision {
                return Some(true);
            }
        }
        for ptr in [
            "/architecture/input_modalities",
            "/input_modalities",
            "/inputModalities",
        ] {
            if let Some(arr) = raw.pointer(ptr).and_then(|v| v.as_array()) {
                if !arr.is_empty() {
                    let has_img = arr.iter().any(|x| {
                        x.as_str()
                            .map(|s| {
                                let lo = s.trim().to_ascii_lowercase();
                                lo == "image" || lo == "vision" || lo == "multimodal"
                            })
                            .unwrap_or(false)
                    });
                    return Some(has_img);
                }
            }
        }
        if let Some(mod_str) = raw.pointer("/architecture/modality").and_then(|v| v.as_str()) {
            if let Some((input_part, _)) = mod_str.split_once("->") {
                let lo = input_part.to_ascii_lowercase();
                return Some(lo.contains("image") || lo.contains("vision") || lo.contains("multimodal"));
            }
        }
        None
    }

    pub fn model_supports_vision(&self, model_id: &str) -> Option<bool> {
        let target = model_id.trim();
        if target.is_empty() {
            return None;
        }
        let providers = self.db.list_providers(false).ok()?;
        for p in providers {
            if !p.get("hasKey").and_then(|v| v.as_bool()).unwrap_or(false) {
                continue;
            }
            if let Some(meta_map) = p.get("modelMeta").and_then(|v| v.as_object()) {
                let found = meta_map
                    .get(target)
                    .or_else(|| meta_map.iter().find(|(k, _)| k.eq_ignore_ascii_case(target)).map(|(_, v)| v));
                if let Some(entry) = found {
                    if let Some(b) = entry.get("supportsVision").and_then(|v| v.as_bool()) {
                        return Some(b);
                    }
                }
            }
        }
        None
    }

    pub fn is_text_generation_model(model_id: &str, raw: &Value, kind: &str) -> bool {
        let m = model_id.trim().to_lowercase();
        if m.is_empty() {
            return false;
        }
        // 1. Prefer explicit API capability/modality metadata when provided
        if kind == "gemini" {
            if let Some(methods) = raw.get("supportedGenerationMethods").and_then(|v| v.as_array()) {
                let supports_gen = methods
                    .iter()
                    .any(|x| x.as_str() == Some("generateContent"));
                if !supports_gen {
                    return false;
                }
            }
        }
        for ptr in [
            "/architecture/output_modalities",
            "/output_modalities",
            "/modalities",
        ] {
            if let Some(out_mods) = raw.pointer(ptr).and_then(|v| v.as_array()) {
                if !out_mods.is_empty()
                    && !out_mods
                        .iter()
                        .any(|x| x.as_str().map(|s| s.eq_ignore_ascii_case("text")).unwrap_or(false))
                {
                    return false;
                }
            }
        }
        if raw.pointer("/capabilities/chat").and_then(|v| v.as_bool()) == Some(false)
            && raw.pointer("/capabilities/completion").and_then(|v| v.as_bool()) == Some(false)
        {
            return false;
        }
        // 2. Exclude purely non-text modality endpoints by generic capability keywords only (no hardcoded model names)
        const NON_TEXT_MODALITIES: &[&str] = &[
            "embedding",
            "embed",
            "tts",
            "audio",
            "realtime",
            "transcribe",
            "moderation",
            "image",
            "video",
            "speech",
            "music",
            "rerank",
            "diarize",
            "robotics",
            "computer-use",
        ];
        if NON_TEXT_MODALITIES.iter().any(|kw| m.contains(kw)) {
            return false;
        }
        true
    }

    pub(super) fn normalize_reasoning_level(raw: &str) -> Option<(String, String)> {
        super::model_catalog::normalize_effort(raw)
    }

    pub fn reasoning_profile_from_metadata(raw: &Value) -> (Value, Value) {
        // Show ONLY explicit reasoning levels reported directly by the API provider.
        for ptr in [
            "/supported_reasoning_levels",
            "/supportedReasoningLevels",
            "/reasoning_levels",
            "/reasoningLevels",
            "/reasoning_effort_levels",
            "/reasoningEffortLevels",
            "/reasoning_efforts",
            "/reasoningEfforts",
            "/thinking_levels",
            "/thinkingLevels",
            "/capabilities/reasoning_levels",
            "/capabilities/reasoningLevels",
            "/capabilities/reasoning_efforts",
            "/capabilities/supported_reasoning_levels",
        ] {
            if let Some(arr) = raw.pointer(ptr).and_then(|v| v.as_array()) {
                let norm = super::model_catalog::normalize_level_list(&Value::Array(arr.clone()));
                if norm.is_empty() {
                    return (json!([]), Value::Null);
                }
                let def = super::model_catalog::pick_default_level(&norm);
                return (Value::Array(norm), def);
            }
        }

        if let Some(dev_levels) = super::model_catalog::extract_models_dev_entry(raw) {
            let norm = super::model_catalog::normalize_level_list(&json!(dev_levels));
            if norm.is_empty() {
                return (json!([]), Value::Null);
            }
            let def = super::model_catalog::pick_default_level(&norm);
            return (Value::Array(norm), def);
        }

        (json!([]), Value::Null)
    }

    pub fn model_capabilities(&self) -> Vec<Value> {
        let mut caps = Vec::new();
        if let Ok(providers) = self.db.list_providers(false) {
            for p in providers {
                let has_key = p.get("hasKey").and_then(|v| v.as_bool()).unwrap_or(false);
                if !has_key {
                    continue;
                }
                let prov_id = p.get("provider").and_then(|v| v.as_str()).unwrap_or("custom");
                let prov_name = p
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Provider")
                    .trim_end_matches(" API");
                let meta_map = p.get("modelMeta").and_then(|v| v.as_object());
                if let Some(models) = p.get("models").and_then(|v| v.as_array()) {
                    for m in models {
                        if let Some(mid) = m.as_str() {
                            if !mid.trim().is_empty() {
                                let saved = meta_map.and_then(|mm| mm.get(mid));
                                let label = saved
                                    .and_then(|s| s.get("label"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(mid);
                                let (levels, default_reasoning) = if let Some(s) = saved {
                                    let raw_lvls = s.get("reasoningLevels").cloned().unwrap_or_else(|| json!([]));
                                    let norm = super::model_catalog::normalize_level_list(&raw_lvls);
                                    if norm.is_empty() {
                                        (json!([]), Value::Null)
                                    } else {
                                        let def = s
                                            .get("defaultReasoning")
                                            .and_then(|v| v.as_str())
                                            .and_then(|d| super::model_catalog::normalize_effort(d).map(|(id, _)| json!(id)))
                                            .unwrap_or_else(|| super::model_catalog::pick_default_level(&norm));
                                        (Value::Array(norm), def)
                                    }
                                } else {
                                    // Show only reasoning levels returned directly by the API provider.
                                    (json!([]), Value::Null)
                                };
                                let supports_vision = saved
                                    .and_then(|s| s.get("supportsVision"))
                                    .and_then(|v| v.as_bool());
                                caps.push(json!({
                                    "id": mid,
                                    "label": label,
                                    "provider": prov_id,
                                    "providerLabel": prov_name,
                                    "hint": "API",
                                    "reasoningLevels": levels,
                                    "defaultReasoning": default_reasoning,
                                    "supportsVision": supports_vision,
                                    "source": "provider-api"
                                }));
                            }
                        }
                    }
                }
            }
        }
        caps.extend(crate::server::desktop_models::enabled_zetbros_capabilities(&self.db));
        caps
    }

    pub(super) fn normalize_provider_endpoint(raw: &str) -> String {
        let trimmed = raw.trim().trim_end_matches('/');
        for suffix in ["/chat/completions", "/completions", "/models"] {
            if let Some(stripped) = trimmed.strip_suffix(suffix) {
                return stripped.trim_end_matches('/').to_string();
            }
        }
        trimmed.to_string()
    }

    pub async fn test_provider(&self, id: &str) -> Result<Value, String> {
        let Some(prov) = self.db.get_provider(id, true)? else {
            return Err("Provider not found.".into());
        };
        let kind = prov.get("provider").and_then(|v| v.as_str()).unwrap_or("openai");
        let endpoint = Self::normalize_provider_endpoint(
            prov.get("endpoint").and_then(|v| v.as_str()).unwrap_or(""),
        );
        let api_key = prov.get("apiKey").and_then(|v| v.as_str()).unwrap_or("").trim();
        let name = prov.get("name").and_then(|v| v.as_str()).unwrap_or(id);
        let is_local = crate::db::ZetoDb::is_local_provider(kind, &endpoint);

        if !is_local && api_key.is_empty() {
            return Ok(json!({
                "ok": true,
                "reachable": false,
                "latencyMs": 0,
                "detail": format!("Enter an API key for {name} first.")
            }));
        }

        let started = Instant::now();
        let res = match kind {
            "anthropic" => {
                self.http
                    .get(format!("{endpoint}/models"))
                    .header("x-api-key", api_key)
                    .header("anthropic-version", "2023-06-01")
                    .send()
                    .await
            }
            "gemini" => {
                self.http
                    .get(format!("{endpoint}/models"))
                    .header("x-goog-api-key", api_key)
                    .send()
                    .await
            }
            "ollama" => {
                let root = endpoint.trim_end_matches("/v1");
                let models_url = if endpoint.ends_with("/v1") {
                    format!("{endpoint}/models")
                } else {
                    format!("{endpoint}/v1/models")
                };
                if !api_key.is_empty() || endpoint.ends_with("/v1") {
                    let mut req = self.http.get(&models_url);
                    if !api_key.is_empty() {
                        req = req.bearer_auth(api_key);
                    }
                    match req.send().await {
                        Ok(r) if r.status().is_success() => Ok(r),
                        _ => self.http.get(format!("{root}/api/tags")).send().await,
                    }
                } else {
                    match self.http.get(format!("{root}/api/tags")).send().await {
                        Ok(r) if r.status().is_success() => Ok(r),
                        _ => {
                            let mut req = self.http.get(&models_url);
                            if !api_key.is_empty() {
                                req = req.bearer_auth(api_key);
                            }
                            req.send().await
                        }
                    }
                }
            }
            _ => {
                let mut req = self.http.get(format!("{endpoint}/models"));
                if !api_key.is_empty() {
                    req = req.bearer_auth(api_key);
                }
                req.send().await
            }
        };

        let latency = started.elapsed().as_millis() as u64;
        match res {
            Ok(resp) if resp.status().is_success() => Ok(json!({
                "ok": true,
                "reachable": true,
                "latencyMs": latency,
                "detail": format!("Connected to {name} ({latency}ms).")
            })),
            Ok(resp) => Ok(json!({
                "ok": true,
                "reachable": false,
                "latencyMs": latency,
                "detail": format!("{name} returned HTTP {}.", resp.status().as_u16())
            })),
            Err(e) => Ok(json!({
                "ok": true,
                "reachable": false,
                "latencyMs": latency,
                "detail": format!("Could not reach {name}: {e}")
            })),
        }
    }

    pub async fn fetch_provider_models(
        &self,
        id: &str,
        override_key: Option<&str>,
        override_endpoint: Option<&str>,
    ) -> Result<Value, String> {
        let Some(prov) = self.db.get_provider(id, true)? else {
            return Err("Provider not found.".into());
        };
        let kind = prov.get("provider").and_then(|v| v.as_str()).unwrap_or("openai");
        let endpoint = Self::normalize_provider_endpoint(
            override_endpoint
                .filter(|s| !s.trim().is_empty())
                .or_else(|| prov.get("endpoint").and_then(|v| v.as_str()))
                .unwrap_or(""),
        );
        let api_key = override_key
            .filter(|s| !s.trim().is_empty())
            .or_else(|| prov.get("apiKey").and_then(|v| v.as_str()))
            .unwrap_or("")
            .trim();
        let name = prov.get("name").and_then(|v| v.as_str()).unwrap_or(id);

        let is_local = crate::db::ZetoDb::is_local_provider(kind, &endpoint);
        if !is_local && api_key.is_empty() {
            return Ok(json!({
                "ok": false,
                "models": [],
                "detail": format!("Enter an API key for {name} first to fetch models.")
            }));
        }

        let mut used_openai_fallback = false;
        let resp_res = match kind {
            "anthropic" => {
                self.http
                    .get(format!("{endpoint}/models"))
                    .header("x-api-key", api_key)
                    .header("anthropic-version", "2023-06-01")
                    .send()
                    .await
            }
            "gemini" => {
                self.http
                    .get(format!("{endpoint}/models"))
                    .header("x-goog-api-key", api_key)
                    .send()
                    .await
            }
            "ollama" => {
                // Support both OpenAI-compatible servers (llama.cpp, LM Studio, vLLM, Muse, etc.)
                // and native Ollama (/api/tags). When an API key is provided or endpoint ends in /v1,
                // try /models with optional Bearer auth first, then fall back to /api/tags.
                let root = endpoint.trim_end_matches("/v1");
                let models_url = if endpoint.ends_with("/v1") {
                    format!("{endpoint}/models")
                } else {
                    format!("{endpoint}/v1/models")
                };
                if !api_key.is_empty() || endpoint.ends_with("/v1") {
                    let mut req = self.http.get(&models_url);
                    if !api_key.is_empty() {
                        req = req.bearer_auth(api_key);
                    }
                    match req.send().await {
                        Ok(r) if r.status().is_success() => {
                            used_openai_fallback = true;
                            Ok(r)
                        }
                        first_res => match self.http.get(format!("{root}/api/tags")).send().await {
                            Ok(r) if r.status().is_success() => Ok(r),
                            _ => {
                                used_openai_fallback = true;
                                first_res
                            }
                        },
                    }
                } else {
                    let tags_res = self.http.get(format!("{root}/api/tags")).send().await;
                    match tags_res {
                        Ok(r) if r.status().is_success() => Ok(r),
                        _ => {
                            used_openai_fallback = true;
                            let mut req = self.http.get(&models_url);
                            if !api_key.is_empty() {
                                req = req.bearer_auth(api_key);
                            }
                            req.send().await
                        }
                    }
                }
            }
            _ => {
                let mut req = self.http.get(format!("{endpoint}/models"));
                if !api_key.is_empty() {
                    req = req.bearer_auth(api_key);
                }
                req.send().await
            }
        };

        let resp = match resp_res {
            Ok(r) => r,
            Err(e) => {
                return Ok(json!({
                    "ok": false,
                    "models": [],
                    "detail": format!("Failed to reach {name}: {e}")
                }));
            }
        };

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let detail = match status {
                401 | 403 => format!("{name} returned HTTP {status}. Check your API key."),
                502 | 503 | 504 => format!(
                    "{name} returned HTTP {status} (server unavailable or still starting up). Try again shortly."
                ),
                _ => format!("{name} returned HTTP {status}."),
            };
            return Ok(json!({
                "ok": false,
                "models": [],
                "detail": detail
            }));
        }

        let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
        let mut models: Vec<Value> = Vec::new();
        let mut model_meta = serde_json::Map::new();

        match kind {
            "gemini" => {
                if let Some(arr) = body.get("models").and_then(|v| v.as_array()) {
                    for m in arr {
                        let raw_id = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        let id_clean = raw_id.strip_prefix("models/").unwrap_or(raw_id);
                        if !id_clean.is_empty() && Self::is_text_generation_model(id_clean, m, kind) {
                            let label = m
                                .get("displayName")
                                .and_then(|v| v.as_str())
                                .unwrap_or(id_clean);
                            let (levels, default_reasoning) =
                                Self::reasoning_profile_from_metadata(m);
                            let supports_vision = Self::vision_support_from_metadata(m);
                            let entry = json!({
                                "id": id_clean,
                                "label": label,
                                "reasoningLevels": levels,
                                "defaultReasoning": default_reasoning,
                                "supportsVision": supports_vision
                            });
                            model_meta.insert(id_clean.to_string(), entry.clone());
                            models.push(entry);
                        }
                    }
                }
            }
            "ollama" if !used_openai_fallback => {
                if let Some(arr) = body.get("models").and_then(|v| v.as_array()) {
                    for m in arr {
                        if let Some(n) = m.get("name").and_then(|v| v.as_str()) {
                            if Self::is_text_generation_model(n, m, kind) {
                                let (levels, default_reasoning) =
                                    Self::reasoning_profile_from_metadata(m);
                                let supports_vision = Self::vision_support_from_metadata(m);
                                let entry = json!({
                                    "id": n,
                                    "label": n,
                                    "reasoningLevels": levels,
                                    "defaultReasoning": default_reasoning,
                                    "supportsVision": supports_vision
                                });
                                model_meta.insert(n.to_string(), entry.clone());
                                models.push(entry);
                            }
                        }
                    }
                }
            }
            _ => {
                let items: Vec<Value> = if let Some(arr) = body.get("data").and_then(|v| v.as_array()) {
                    arr.clone()
                } else if let Some(arr) = body.get("models").and_then(|v| v.as_array()) {
                    arr.clone()
                } else if let Some(arr) = body.as_array() {
                    arr.clone()
                } else {
                    Vec::new()
                };
                for m in &items {
                    let mid_opt = m
                        .get("id")
                        .or_else(|| m.get("name"))
                        .and_then(|v| v.as_str())
                        .or_else(|| m.as_str());
                    if let Some(mid) = mid_opt {
                        if Self::is_text_generation_model(mid, m, kind) {
                            let label = m
                                .get("display_name")
                                .or_else(|| m.get("displayName"))
                                .or_else(|| m.get("name"))
                                .and_then(|v| v.as_str())
                                .unwrap_or(mid);
                            let (levels, default_reasoning) =
                                Self::reasoning_profile_from_metadata(m);
                            let supports_vision = Self::vision_support_from_metadata(m);
                            let entry = json!({
                                "id": mid,
                                "label": label,
                                "reasoningLevels": levels,
                                "defaultReasoning": default_reasoning,
                                "supportsVision": supports_vision
                            });
                            model_meta.insert(mid.to_string(), entry.clone());
                            models.push(entry);
                        }
                    }
                }
            }
        }

        // Persist fetched API metadata on the provider so model_capabilities uses live API data
        if !model_meta.is_empty() {
            let mut updated_prov = prov.clone();
            if let Some(obj) = updated_prov.as_object_mut() {
                obj.insert("modelMeta".into(), Value::Object(model_meta));
            }
            let _ = self.db.upsert_provider(&updated_prov);
        }

        Ok(json!({
            "ok": true,
            "models": models,
            "detail": format!("Fetched {} models from {name}.", models.len())
        }))
    }

    pub fn start_oauth_flow(&self, connection_id: &str, origin_host: &str) -> Result<Value, String> {
        if connection_id != "oauth-zetbros" {
            return Err("Only ZetBros OAuth is supported. Configure third-party providers via Model API Keys.".to_string());
        }
        let Some(conn) = self.db.get_oauth(connection_id, false)? else {
            return Err(format!("Unknown OAuth connection: {connection_id}"));
        };

        let mut verifier_bytes = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut verifier_bytes);
        let verifier = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(verifier_bytes);
        let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(Sha256::digest(verifier.as_bytes()));
        let state = uuid::Uuid::new_v4().simple().to_string();
        let callback_url = format!("http://{origin_host}/api/oauth/callback");

        if let Ok(mut guard) = self.pending_oauth.lock() {
            guard.insert(
                state.clone(),
                PendingOAuth {
                    connection_id: connection_id.to_string(),
                    verifier,
                    callback_url: callback_url.clone(),
                },
            );
        }

        let base_url = crate::server::account_billing::oauth_authorize_url();
        let sep = if base_url.contains('?') { '&' } else { '?' };
        let auth_url = format!(
            "{base_url}{sep}client_id={}&response_type=code&redirect_uri={}&state={}&code_challenge={}&code_challenge_method=S256&scope={}",
            urlencoding::encode(crate::server::account_billing::DEFAULT_ZETBROS_CLIENT_ID),
            urlencoding::encode(&callback_url),
            urlencoding::encode(&state),
            urlencoding::encode(&challenge),
            urlencoding::encode("openid profile credits:read usage:read"),
        );
        Ok(json!({
            "ok": true,
            "connectionId": connection_id,
            "authUrl": auth_url,
            "callbackUrl": callback_url,
            "state": state,
            "pkceMethod": "S256",
            "comingSoon": false,
            "requiresClientId": false,
            "message": "Opened zeto.zetbros.com sign-in page in your browser.",
            "connection": conn
        }))
    }

    pub async fn list_oauth_with_usage(&self) -> Result<Vec<Value>, String> {
        let list = self.db.list_oauth(false)?;
        Ok(list)
    }

    pub(super) fn find_provider_for_model(&self, model_id: &str) -> Result<Option<(Value, String)>, String> {
        let trimmed = model_id.trim();
        // 1. Exact match on a user-selected ZetBros Cloud model (routed via Bearer token, credit-gated)
        if !trimmed.is_empty() {
            if let Some(zb) = crate::server::desktop_models::resolve_zetbros_provider(&self.db, trimmed, false)? {
                return Ok(Some(zb));
            }
        } else if let Some(zb) = crate::server::desktop_models::resolve_zetbros_provider(&self.db, "", true)? {
            // Empty modelId on a fresh draft aligns with buildModelOptions (ZetBros models first, then API).
            return Ok(Some(zb));
        }
        let providers = self.db.list_providers(true)?;
        // 2. Exact match on a configured provider's selected models
        for p in &providers {
            let has_key = p.get("hasKey").and_then(|v| v.as_bool()).unwrap_or(false);
            if !has_key {
                continue;
            }
            if let Some(models) = p.get("models").and_then(|v| v.as_array()) {
                if let Some(found) = models
                    .iter()
                    .filter_map(|m| m.as_str())
                    .find(|m| m.eq_ignore_ascii_case(trimmed))
                {
                    return Ok(Some((p.clone(), found.to_string())));
                }
            }
        }
        // 3. Fallback: first configured provider that has selected models (use its first model!)
        for p in &providers {
            let has_key = p.get("hasKey").and_then(|v| v.as_bool()).unwrap_or(false);
            if !has_key {
                continue;
            }
            if let Some(first_model) = p
                .get("models")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|v| v.as_str())
            {
                if !first_model.trim().is_empty() {
                    return Ok(Some((p.clone(), first_model.to_string())));
                }
            }
        }
        // 4. Final fallback: first enabled ZetBros Cloud model when signed in (credit-gated)
        if let Some(zb) = crate::server::desktop_models::resolve_zetbros_provider(&self.db, model_id, true)? {
            return Ok(Some(zb));
        }
        Ok(None)
    }

}
