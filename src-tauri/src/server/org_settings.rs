use super::{err_json, ok_json, AppState};
use crate::db::ZetoDb;
use crate::permissions::PermissionLevel;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};

pub(crate) const ORG_SETTINGS_KV_KEY: &str = "org_settings_v1";
const MAX_SYSTEM_PROMPT_CHARS: usize = 4000;
const MAX_WORKSPACE_CHARS: usize = 512;
const VALID_CHARACTERS: &[&str] = &[
    "balanced",
    "concise",
    "detailed",
    "direct",
    "analytical",
    "creative",
    "mentor",
];

pub(crate) fn clamp_org_permission(raw: &str) -> &'static str {
    if PermissionLevel::parse(raw) == PermissionLevel::Sandbox {
        "sandbox"
    } else {
        "standard"
    }
}

#[derive(Debug, Clone)]
pub struct OrgSettings {
    pub default_permission_level: String,
    pub default_workspace_name: String,
    pub default_workspace_path: String,
    pub compact_size_tokens: u64,
    pub auto_approve_recruit: bool,
    pub auto_approve_fire: bool,
    pub allow_sub_agents: bool,
    pub max_sub_agents: usize,
    pub default_character: String,
    pub default_system_prompt: String,
    pub default_memory_profile: bool,
    pub default_memory_preference: bool,
}

impl Default for OrgSettings {
    fn default() -> Self {
        Self {
            default_permission_level: "standard".to_string(),
            default_workspace_name: String::new(),
            default_workspace_path: String::new(),
            compact_size_tokens: 450_000,
            auto_approve_recruit: false,
            auto_approve_fire: false,
            allow_sub_agents: false,
            max_sub_agents: 0,
            default_character: "balanced".to_string(),
            default_system_prompt: String::new(),
            default_memory_profile: false,
            default_memory_preference: false,
        }
    }
}

impl OrgSettings {
    pub(crate) fn effective_max_sub_agents(&self) -> usize {
        if self.allow_sub_agents {
            self.max_sub_agents.clamp(1, 12)
        } else {
            0
        }
    }

    pub(crate) fn to_json(&self) -> Value {
        json!({
            "defaultPermissionLevel": clamp_org_permission(&self.default_permission_level),
            "defaultWorkspaceName": self.default_workspace_name,
            "defaultWorkspacePath": self.default_workspace_path,
            "compactSizeTokens": self.compact_size_tokens,
            "autoApproveRecruit": self.auto_approve_recruit,
            "autoApproveFire": self.auto_approve_fire,
            "allowSubAgents": self.allow_sub_agents,
            "maxSubAgents": self.effective_max_sub_agents(),
            "defaultCharacter": self.default_character,
            "defaultSystemPrompt": self.default_system_prompt,
            "defaultMemoryProfile": self.default_memory_profile,
            "defaultMemoryPreference": self.default_memory_preference,
        })
    }
}

pub(crate) fn parse_org_settings(raw: &Value) -> Result<OrgSettings, String> {
    let Some(obj) = raw.as_object() else {
        return Err("Org settings must be a JSON object.".to_string());
    };
    let mut s = OrgSettings::default();

    if let Some(v) = obj.get("defaultPermissionLevel") {
        let p = v
            .as_str()
            .ok_or_else(|| "defaultPermissionLevel must be a string.".to_string())?;
        s.default_permission_level = clamp_org_permission(p).to_string();
    }
    if let Some(v) = obj.get("autoApproveRecruit") {
        s.auto_approve_recruit = v
            .as_bool()
            .ok_or_else(|| "autoApproveRecruit must be a boolean.".to_string())?;
    }
    if let Some(v) = obj.get("autoApproveFire") {
        s.auto_approve_fire = v
            .as_bool()
            .ok_or_else(|| "autoApproveFire must be a boolean.".to_string())?;
    }
    if let Some(v) = obj.get("defaultWorkspaceName") {
        let wn = v
            .as_str()
            .ok_or_else(|| "defaultWorkspaceName must be a string.".to_string())?
            .trim();
        if wn.chars().count() > 120 {
            return Err("defaultWorkspaceName exceeds max length of 120 characters.".to_string());
        }
        s.default_workspace_name = wn.to_string();
    }
    if let Some(v) = obj.get("defaultWorkspacePath") {
        let ws = v
            .as_str()
            .ok_or_else(|| "defaultWorkspacePath must be a string.".to_string())?
            .trim();
        if ws.chars().count() > MAX_WORKSPACE_CHARS {
            return Err(format!(
                "defaultWorkspacePath exceeds max length of {MAX_WORKSPACE_CHARS} characters."
            ));
        }
        s.default_workspace_path = ws.to_string();
    }
    if let Some(v) = obj.get("compactSizeTokens") {
        let n = v
            .as_u64()
            .ok_or_else(|| "compactSizeTokens must be an integer.".to_string())?;
        s.compact_size_tokens = n.clamp(64_000, 1_000_000);
    }
    if let Some(v) = obj.get("allowSubAgents") {
        s.allow_sub_agents = v
            .as_bool()
            .ok_or_else(|| "allowSubAgents must be a boolean.".to_string())?;
    }
    if let Some(v) = obj.get("maxSubAgents") {
        let n = v
            .as_u64()
            .ok_or_else(|| "maxSubAgents must be an integer.".to_string())?;
        s.max_sub_agents = (n as usize).clamp(0, 12);
    }
    if !s.allow_sub_agents {
        s.max_sub_agents = 0;
    } else if s.max_sub_agents == 0 {
        s.max_sub_agents = 4;
    }
    if let Some(v) = obj.get("defaultCharacter") {
        let c = v
            .as_str()
            .ok_or_else(|| "defaultCharacter must be a string.".to_string())?
            .trim()
            .to_ascii_lowercase();
        if !VALID_CHARACTERS.contains(&c.as_str()) {
            return Err(format!(
                "Invalid defaultCharacter '{c}'. Expected one of: {}.",
                VALID_CHARACTERS.join(", ")
            ));
        }
        s.default_character = c;
    }
    if let Some(v) = obj.get("defaultSystemPrompt") {
        let sp = v
            .as_str()
            .ok_or_else(|| "defaultSystemPrompt must be a string.".to_string())?;
        if sp.chars().count() > MAX_SYSTEM_PROMPT_CHARS {
            return Err(format!(
                "defaultSystemPrompt exceeds max length of {MAX_SYSTEM_PROMPT_CHARS} characters."
            ));
        }
        s.default_system_prompt = sp.trim().to_string();
    }
    if let Some(v) = obj.get("defaultMemoryProfile") {
        s.default_memory_profile = v
            .as_bool()
            .ok_or_else(|| "defaultMemoryProfile must be a boolean.".to_string())?;
    }
    if let Some(v) = obj.get("defaultMemoryPreference") {
        s.default_memory_preference = v
            .as_bool()
            .ok_or_else(|| "defaultMemoryPreference must be a boolean.".to_string())?;
    }
    Ok(s)
}

pub(crate) fn load_org_settings(db: &ZetoDb) -> OrgSettings {
    match db.get_kv(ORG_SETTINGS_KV_KEY) {
        Ok(Some(v)) => parse_org_settings(&v).unwrap_or_default(),
        _ => OrgSettings::default(),
    }
}

pub(crate) fn should_auto_approve_proposal(db: &ZetoDb, category: &str) -> bool {
    let cfg = load_org_settings(db);
    match category {
        "agent_addition" => cfg.auto_approve_recruit,
        "agent_deletion" => cfg.auto_approve_fire,
        _ => false,
    }
}

fn non_empty_str_alias(obj: &serde_json::Map<String, Value>, k1: &str, k2: &str) -> Result<String, String> {
    let raw = obj.get(k1).or_else(|| if k2.is_empty() { None } else { obj.get(k2) });
    match raw {
        Some(Value::String(s)) => Ok(s.trim().to_string()),
        Some(Value::Null) | None => Ok(String::new()),
        Some(_) => Err(format!("Field '{k1}' must be a string.")),
    }
}

/// Validates and normalizes `org_propose_action` payloads.
/// Ensures recruit (`agent_addition`) proposals always carry complete employee details
/// (name, title, role, tier, parentId, selected modelId, reasoning, Sandbox/Standard permission,
/// responsibilities, and optional pluginMcpIds subset) before creating a proposal.
pub(crate) fn normalize_proposal_payload(
    db: &ZetoDb,
    category: &str,
    raw_payload: Option<&Value>,
) -> Result<Value, String> {
    let base = raw_payload.cloned().unwrap_or_else(|| json!({}));
    if category != "agent_addition" {
        return Ok(base);
    }
    let Some(obj) = base.as_object() else {
        return Err("Recruit proposal payload must be a JSON object with a 'node' object.".to_string());
    };
    let src_val = obj.get("node").unwrap_or(&base);
    let Some(src) = src_val.as_object() else {
        return Err("Recruit proposal 'payload.node' must be a JSON object.".to_string());
    };

    let parent_id = {
        let p = non_empty_str_alias(src, "parentId", "parent_id")?;
        if p.is_empty() {
            non_empty_str_alias(obj, "parentId", "parent_id")?
        } else {
            p
        }
    };
    let employee_name = non_empty_str_alias(src, "employeeName", "employee_name")?;
    let title = non_empty_str_alias(src, "title", "", )?;
    let role = non_empty_str_alias(src, "role", "")?;
    let tier = non_empty_str_alias(src, "tier", "")?;
    let model_id = non_empty_str_alias(src, "modelId", "model_id")?;
    let reasoning = non_empty_str_alias(src, "reasoning", "reasoning_effort")?;
    let responsibilities = non_empty_str_alias(src, "responsibilities", "")?;
    let raw_perm = non_empty_str_alias(src, "permissionLevel", "permission_level")?;
    let perm = clamp_org_permission(if raw_perm.is_empty() { "standard" } else { &raw_perm });
    let node_id = non_empty_str_alias(src, "id", "")?;
    let plugin_mcp_ids = super::org_plugins_mcp::sanitize_plugin_mcp_id_list(
        src.get("pluginMcpIds").or_else(|| src.get("plugin_mcp_ids")),
    )?;

    let mut missing = Vec::new();
    if parent_id.is_empty() { missing.push("parentId"); }
    if employee_name.is_empty() { missing.push("employeeName"); }
    if title.is_empty() { missing.push("title"); }
    if role.is_empty() { missing.push("role"); }
    if tier.is_empty() { missing.push("tier"); }
    if model_id.is_empty() { missing.push("modelId"); }
    if responsibilities.is_empty() { missing.push("responsibilities"); }
    if !missing.is_empty() {
        return Err(format!(
            "Incomplete recruit proposal — missing: {}. Call `list_available_models` first to pick the best available `modelId` and `reasoning`, then resubmit `org_propose_action` with all fields in `payload.node`: parentId, employeeName, title, role, tier, modelId, reasoning, permissionLevel ('sandbox' or 'standard'), responsibilities, and optional pluginMcpIds.",
            missing.join(", ")
        ));
    }

    if let Ok(Some(Value::Array(nodes))) = db.get_kv(super::org::ORG_KV_KEY) {
        if !nodes.is_empty() && !nodes.iter().any(|n| n.get("id").and_then(|v| v.as_str()) == Some(parent_id.as_str())) {
            return Err(format!("Unknown parentId '{parent_id}'. Choose an existing manager/CEO node ID from the org roster."));
        }
    }

    let mut node_obj = serde_json::Map::new();
    if !node_id.is_empty() {
        node_obj.insert("id".into(), json!(node_id));
    }
    node_obj.insert("parentId".into(), json!(parent_id));
    node_obj.insert("employeeName".into(), json!(employee_name));
    node_obj.insert("title".into(), json!(title));
    node_obj.insert("role".into(), json!(role));
    node_obj.insert("tier".into(), json!(tier));
    node_obj.insert("modelId".into(), json!(model_id));
    node_obj.insert("reasoning".into(), json!(if reasoning.is_empty() { "medium".to_string() } else { reasoning }));
    node_obj.insert("responsibilities".into(), json!(responsibilities));
    node_obj.insert("permissionLevel".into(), json!(perm));
    if !plugin_mcp_ids.is_empty() {
        node_obj.insert("pluginMcpIds".into(), json!(plugin_mcp_ids));
    }
    let mut out = serde_json::Map::new();
    out.insert("node".into(), Value::Object(node_obj));
    for extra_key in ["report", "importance", "floorReason", "ceoNote", "requestId"] {
        if let Some(v) = obj.get(extra_key) {
            if !v.is_null() {
                out.insert(extra_key.into(), v.clone());
            }
        }
    }
    Ok(Value::Object(out))
}

pub(crate) fn sync_compact_tokens_to_org_chats(db: &ZetoDb, compact_size_tokens: u64) {
    let clamped = compact_size_tokens.clamp(64_000, 1_000_000);
    let Ok(chats) = db.list_chats() else {
        return;
    };
    for mut chat in chats {
        if !super::org_governance::is_org_chat_record(&chat) {
            continue;
        }
        if chat.get("compactSizeTokens").and_then(|v| v.as_u64()) == Some(clamped) {
            continue;
        }
        if let Some(cm) = chat.as_object_mut() {
            cm.insert("compactSizeTokens".into(), json!(clamped));
        }
        let _ = db.upsert_chat(&chat);
    }
}

pub(super) async fn get_org_settings_api(State(st): State<AppState>) -> Response {
    let settings = load_org_settings(&st.db);
    ok_json(json!({ "ok": true, "settings": settings.to_json() }))
}

pub(super) async fn put_org_settings_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let raw = body.get("settings").unwrap_or(&body);
    let parsed = match parse_org_settings(raw) {
        Ok(s) => s,
        Err(e) => return err_json(StatusCode::BAD_REQUEST, "INVALID_ORG_SETTINGS", e),
    };
    let val = parsed.to_json();
    match st.db.set_kv(ORG_SETTINGS_KV_KEY, &val) {
        Ok(()) => {
            let _ = super::org_workspace::sync_org_workspace_layout(&st.db);
            sync_compact_tokens_to_org_chats(&st.db, parsed.compact_size_tokens);
            ok_json(json!({ "ok": true, "settings": val }))
        }
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_disable_sub_agents_and_clamp_bounds() {
        let d = OrgSettings::default();
        assert!(!d.allow_sub_agents);
        assert_eq!(d.effective_max_sub_agents(), 0);
        assert_eq!(d.compact_size_tokens, 450_000);

        let clamped = parse_org_settings(&json!({
            "allowSubAgents": false,
            "maxSubAgents": 8,
            "compactSizeTokens": 5000,
            "defaultPermissionLevel": "full",
            "autoApproveRecruit": true,
            "autoApproveFire": false,
            "defaultCharacter": "direct"
        }))
        .expect("parse");
        assert_eq!(clamped.max_sub_agents, 0);
        assert_eq!(clamped.compact_size_tokens, 64_000);
        assert_eq!(clamped.default_permission_level, "standard");
        assert!(clamped.auto_approve_recruit);
        assert!(!clamped.auto_approve_fire);
        assert_eq!(clamped.default_character, "direct");

        let enabled = parse_org_settings(&json!({
            "allowSubAgents": true,
            "maxSubAgents": 0
        }))
        .expect("parse enabled");
        assert_eq!(enabled.effective_max_sub_agents(), 4);
    }

    #[test]
    fn syncs_selected_compact_tokens_to_all_org_chats_only() {
        let dir = std::env::temp_dir().join(format!("zeto-org-compact-{}", uuid::Uuid::new_v4().simple()));
        let _ = std::fs::create_dir_all(&dir);
        let db = ZetoDb::open(Some(dir.clone())).expect("db");

        db.upsert_chat(&json!({ "id": "org-ceo", "isOrgChat": true, "orgRole": "ceo", "compactSizeTokens": 450_000, "messages": [] })).unwrap();
        db.upsert_chat(&json!({ "id": "org-mgr", "isOrgChat": true, "orgRole": "manager", "compactSizeTokens": 450_000, "messages": [] })).unwrap();
        db.upsert_chat(&json!({ "id": "org-wrk", "isOrgChat": true, "orgRole": "worker", "compactSizeTokens": 450_000, "messages": [] })).unwrap();
        db.upsert_chat(&json!({ "id": "normal", "isOrgChat": false, "compactSizeTokens": 450_000, "messages": [] })).unwrap();

        sync_compact_tokens_to_org_chats(&db, 128_000);
        assert_eq!(db.get_chat("org-ceo").unwrap().unwrap()["compactSizeTokens"], json!(128_000));
        assert_eq!(db.get_chat("org-mgr").unwrap().unwrap()["compactSizeTokens"], json!(128_000));
        assert_eq!(db.get_chat("org-wrk").unwrap().unwrap()["compactSizeTokens"], json!(128_000));
        assert_eq!(db.get_chat("normal").unwrap().unwrap()["compactSizeTokens"], json!(450_000));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
