use super::{err_json, ok_json, AppState};
use crate::db::ZetoDb;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};
use tokio::sync::broadcast;

pub const ZETBROS_SELECTED_MODELS_KV: &str = "zetbros_selected_models_v1";
const AUTO_SYNC_INTERVAL_SECS: u64 = 60;

pub(crate) fn normalize_remote_models(raw: &Value) -> (Value, String) {
    let selected = raw
        .get("selectedModel")
        .or_else(|| raw.get("selected_model"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let arr_opt = raw
        .get("data")
        .or_else(|| raw.get("models"))
        .and_then(|v| v.as_array())
        .or_else(|| raw.as_array());
    let Some(arr) = arr_opt else {
        return (json!([]), selected);
    };
    let cleaned: Vec<Value> = arr
        .iter()
        .filter_map(|m| {
            let id = m.get("id").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty())?;
            let display_name = m
                .get("display_name")
                .or_else(|| m.get("displayName"))
                .or_else(|| m.get("name"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(id);
            let provider = m
                .get("owned_by")
                .or_else(|| m.get("provider"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            let provider_label = m
                .get("provider_label")
                .or_else(|| m.get("providerLabel"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(provider);
            let context_length = m
                .get("context_length")
                .or_else(|| m.get("contextLength"))
                .and_then(|v| v.as_u64());
            let supports_vision = m
                .get("supports_vision")
                .or_else(|| m.get("supportsVision"))
                .or_else(|| m.get("vision"))
                .and_then(|v| v.as_bool());
            let explicit_reasoning_flag = m
                .get("reasoning")
                .or_else(|| m.get("supports_reasoning"))
                .or_else(|| m.get("supportsReasoning"))
                .or_else(|| m.get("thinking"))
                .and_then(|v| v.as_bool());
            let explicit_raw = [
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
            ]
            .iter()
            .find_map(|ptr| m.pointer(ptr).filter(|v| v.is_array()));
            let (reasoning_levels, has_explicit_reasoning) = if let Some(arr_val) = explicit_raw {
                (crate::llm::model_catalog::normalize_level_list(arr_val), true)
            } else if explicit_reasoning_flag == Some(false) {
                (Vec::new(), true)
            } else if let Some(dev_levels) = crate::llm::model_catalog::extract_models_dev_entry(m) {
                let norm = crate::llm::model_catalog::normalize_level_list(&json!(dev_levels));
                (norm, true)
            } else {
                (Vec::new(), false)
            };
            let default_reasoning = m
                .get("default_reasoning")
                .or_else(|| m.get("defaultReasoning"))
                .and_then(|v| v.as_str())
                .and_then(|s| crate::llm::model_catalog::normalize_effort(s).map(|(id, _)| json!(id)))
                .unwrap_or_else(|| {
                    if !reasoning_levels.is_empty() {
                        crate::llm::model_catalog::pick_default_level(&reasoning_levels)
                    } else {
                        Value::Null
                    }
                });
            Some(json!({
                "id": id,
                "displayName": display_name,
                "provider": provider,
                "providerLabel": provider_label,
                "contextLength": context_length,
                "supportsVision": supports_vision,
                "reasoningLevels": reasoning_levels,
                "defaultReasoning": default_reasoning,
                "hasExplicitReasoning": has_explicit_reasoning
            }))
        })
        .collect();
    (Value::Array(cleaned), selected)
}

pub(crate) fn load_selected_model_ids(db: &ZetoDb) -> Vec<String> {
    let Ok(Some(Value::Array(arr))) = db.get_kv(ZETBROS_SELECTED_MODELS_KV) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for item in arr {
        if let Some(id) = item.as_str() {
            let clean = id.trim();
            if !clean.is_empty() && seen.insert(clean.to_ascii_lowercase()) {
                out.push(clean.to_string());
            }
        }
    }
    out
}

pub(crate) fn save_selected_model_ids(db: &ZetoDb, ids: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for raw in ids {
        let clean = raw.trim();
        if clean.is_empty() || clean.len() > 200 || clean.chars().any(|c| c.is_control()) {
            continue;
        }
        if seen.insert(clean.to_ascii_lowercase()) {
            out.push(clean.to_string());
        }
    }
    db.set_kv(ZETBROS_SELECTED_MODELS_KV, &json!(out))?;
    Ok(out)
}

fn is_desktop_signed_in(db: &ZetoDb) -> bool {
    let has_tok = super::desktop_auth::load_token_named(super::desktop_auth::DESKTOP_CRED_TARGET).is_some();
    if !has_tok {
        return false;
    }
    db.get_account()
        .ok()
        .and_then(|a| a.get("signedIn").and_then(|v| v.as_bool()))
        .unwrap_or(false)
}

pub(crate) fn enabled_zetbros_capabilities(db: &ZetoDb) -> Vec<Value> {
    if !is_desktop_signed_in(db) {
        return Vec::new();
    }
    let selected = load_selected_model_ids(db);
    if selected.is_empty() {
        return Vec::new();
    }
    let selected_lower: std::collections::HashSet<String> =
        selected.iter().map(|s| s.to_ascii_lowercase()).collect();
    let meta = db
        .get_kv(super::desktop_auth::DESKTOP_AUTH_META_KV)
        .ok()
        .flatten()
        .unwrap_or_else(|| json!({}));
    let synced_models = meta
        .get("models")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for m in &synced_models {
        let Some(id) = m.get("id").and_then(|v| v.as_str()).map(str::trim) else {
            continue;
        };
        let lo = id.to_ascii_lowercase();
        if !selected_lower.contains(&lo) || !seen.insert(lo) {
            continue;
        }
        let label = m
            .get("displayName")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(id);
        let supports_vision = m.get("supportsVision").and_then(|v| v.as_bool());
        let has_explicit = m
            .get("hasExplicitReasoning")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let (reasoning_levels, default_reasoning) = if has_explicit {
            let norm = m
                .get("reasoningLevels")
                .map(crate::llm::model_catalog::normalize_level_list)
                .unwrap_or_default();
            let def = m
                .get("defaultReasoning")
                .and_then(|v| v.as_str())
                .and_then(|s| crate::llm::model_catalog::normalize_effort(s).map(|(id, _)| json!(id)))
                .unwrap_or_else(|| crate::llm::model_catalog::pick_default_level(&norm));
            (Value::Array(norm), def)
        } else {
            // Show only reasoning levels returned directly by the API provider.
            (json!([]), Value::Null)
        };
        out.push(json!({
            "id": id,
            "label": label,
            "provider": "zetbros",
            "providerLabel": "ZetBros",
            "hint": "ZetBros",
            "reasoningLevels": reasoning_levels,
            "defaultReasoning": default_reasoning,
            "supportsVision": supports_vision,
            "source": "zetbros-cloud"
        }));
    }
    out
}

/// Hard-stops ZetBros Cloud generation once credits hit zero (when balance has been synced).
pub(crate) fn check_zetbros_credits_available(db: &ZetoDb) -> Result<(), String> {
    let meta = db
        .get_kv(super::desktop_auth::DESKTOP_AUTH_META_KV)
        .ok()
        .flatten()
        .unwrap_or_else(|| json!({}));
    let Some(credits) = meta.get("credits") else {
        return Ok(());
    };
    if let Some(micro) = credits.get("balanceMicroCredits").and_then(|v| v.as_i64()) {
        if micro <= 0 {
            return Err(
                "Your ZetBros credits are exhausted (0 credits remaining). Buy credits on zeto.zetbros.com or switch to an API / local model."
                    .to_string(),
            );
        }
        return Ok(());
    }
    if let Some(bal) = credits.get("balanceCredits").and_then(|v| v.as_f64()) {
        if bal <= 0.0 {
            return Err(
                "Your ZetBros credits are exhausted (0 credits remaining). Buy credits on zeto.zetbros.com or switch to an API / local model."
                    .to_string(),
            );
        }
    }
    Ok(())
}

/// Returns a synthetic OpenAI-compatible provider entry targeting ZetBros Cloud
/// when `model_id` is enabled in the user's ZetBros model selection (or as fallback
/// when `allow_any_enabled` is true). Never persists the Bearer token to redb.
pub(crate) fn resolve_zetbros_provider(
    db: &ZetoDb,
    model_id: &str,
    allow_any_enabled: bool,
) -> Result<Option<(Value, String)>, String> {
    let Some(token) = super::desktop_auth::load_token_named(super::desktop_auth::DESKTOP_CRED_TARGET) else {
        return Ok(None);
    };
    if !is_desktop_signed_in(db) {
        return Ok(None);
    }
    let enabled = load_selected_model_ids(db);
    if enabled.is_empty() {
        return Ok(None);
    }
    let Some(matched_model) = enabled
        .iter()
        .find(|m| m.eq_ignore_ascii_case(model_id))
        .cloned()
        .or_else(|| if allow_any_enabled { enabled.first().cloned() } else { None })
    else {
        return Ok(None);
    };

    check_zetbros_credits_available(db)?;

    let prov = json!({
        "id": "prov-zetbros-cloud",
        "name": "ZetBros",
        "provider": "openai",
        "apiKey": token,
        "hasKey": true,
        "endpoint": format!("{}/api/zeto/v1", super::desktop_auth::ZETBROS_API_BASE),
        "models": enabled
    });
    Ok(Some((prov, matched_model)))
}

/// Periodically syncs the `models.dev` reasoning catalog (24h cache) and, when signed in,
/// ZetBros credits, 30d usage, and cloud models (every 60s).
pub(crate) fn spawn_desktop_sync_ticker(db: ZetoDb, events_tx: broadcast::Sender<Value>) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        loop {
            let signed_in = is_desktop_signed_in(&db);
            if signed_in {
                let res = super::desktop_auth::sync_desktop_account_with_target(
                    &db,
                    super::desktop_auth::ZETBROS_API_BASE,
                    super::desktop_auth::DESKTOP_CRED_TARGET,
                )
                .await;
                let acc = db.get_account().unwrap_or_else(|_| json!({}));
                let billing = super::desktop_auth::build_desktop_billing_snapshot(&db);
                let _ = events_tx.send(json!({
                    "type": "account_auth_changed",
                    "signedIn": acc.get("signedIn").and_then(|v| v.as_bool()).unwrap_or(false),
                    "email": acc.get("email").and_then(|v| v.as_str()).unwrap_or(""),
                    "flowState": if res.is_ok() { "synced" } else { "error" },
                    "error": res.err().unwrap_or_default(),
                    "billing": billing
                }));
            }
            tokio::time::sleep(std::time::Duration::from_secs(AUTO_SYNC_INTERVAL_SECS)).await;
        }
    });
}

pub(super) async fn patch_selected_models_api(
    State(st): State<AppState>,
    Json(body): Json<Value>,
) -> Response {
    let Some(arr) = body.get("selectedModelIds").and_then(|v| v.as_array()) else {
        return err_json(
            StatusCode::BAD_REQUEST,
            "INVALID_SELECTION",
            "Expected 'selectedModelIds' array.",
        );
    };
    let ids: Vec<String> = arr
        .iter()
        .filter_map(|v| v.as_str().map(ToString::to_string))
        .collect();
    match save_selected_model_ids(&st.db, &ids) {
        Ok(saved) => ok_json(json!({
            "ok": true,
            "selectedModelIds": saved,
            "modelCapabilities": st.llm.model_capabilities()
        })),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "DB_ERROR", e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_dedups_and_filters_selected_zetbros_models() {
        let dir = std::env::temp_dir().join(format!("zeto-sel-models-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).expect("temp db");

        let saved = save_selected_model_ids(
            &db,
            &[
                "model-alpha".to_string(),
                "MODEL-ALPHA".to_string(),
                "  ".to_string(),
                "model-beta".to_string(),
            ],
        )
        .unwrap();
        assert_eq!(saved, vec!["model-alpha".to_string(), "model-beta".to_string()]);
        assert_eq!(load_selected_model_ids(&db), saved);

        db.set_kv(
            crate::server::desktop_auth::DESKTOP_AUTH_META_KV,
            &json!({ "credits": { "balanceCredits": 0, "balanceMicroCredits": 0 } }),
        )
        .unwrap();
        let err = check_zetbros_credits_available(&db).unwrap_err();
        assert!(err.contains("exhausted"));

        db.set_kv(
            crate::server::desktop_auth::DESKTOP_AUTH_META_KV,
            &json!({
                "credits": { "balanceCredits": 12.5, "balanceMicroCredits": 12500000 },
                "models": [{
                    "id": "model-alpha",
                    "displayName": "Model Alpha",
                    "provider": "openai",
                    "hasExplicitReasoning": true,
                    "reasoningLevels": ["low", "medium", "high", "xhigh", "max"],
                    "defaultReasoning": "medium"
                }]
            }),
        )
        .unwrap();
        assert!(check_zetbros_credits_available(&db).is_ok());
        // Verify normalized { id, label } object shape (never bare strings)
        let norm_lvls = crate::llm::model_catalog::normalize_level_list(&json!(["low", "medium", "high", "xhigh", "max"]));
        assert_eq!(norm_lvls.len(), 5);
        assert_eq!(norm_lvls[0], json!({ "id": "low", "label": "Low" }));
        assert_eq!(norm_lvls[4], json!({ "id": "max", "label": "Max" }));

        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
