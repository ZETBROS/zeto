use crate::db::ZetoDb;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MODELS_DEV_API_URL: &str = "https://models.dev/api.json";
pub const MODELS_DEV_CACHE_KV: &str = "models_dev_reasoning_cache_v1";
const CACHE_TTL_MS: u64 = 24 * 60 * 60 * 1000;

/// Ordered provider namespaces prioritized over multi-vendor aggregators/gateways.
const FIRST_PARTY_PROVIDERS: &[&str] = &[
    "openai",
    "google",
    "anthropic",
    "meta",
    "deepseek",
    "mistral",
    "moonshotai",
    "alibaba",
    "qwen",
    "cohere",
];

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn is_first_party(provider: &str) -> bool {
    FIRST_PARTY_PROVIDERS.contains(&provider)
}

/// Normalizes a reasoning effort string to `(id, display_label)`.
pub(crate) fn normalize_effort(raw: &str) -> Option<(String, String)> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "off" | "none" | "disabled" => Some(("off".into(), "Off".into())),
        "minimal" | "min" => Some(("minimal".into(), "Minimal".into())),
        "low" => Some(("low".into(), "Low".into())),
        "medium" | "med" | "default" | "balanced" => Some(("medium".into(), "Medium".into())),
        "high" => Some(("high".into(), "High".into())),
        "xhigh" | "extra_high" | "extra-high" | "x-high" => {
            Some(("xhigh".into(), "Extra High".into()))
        }
        "max" | "ultra" => Some(("max".into(), "Max".into())),
        "on" | "enabled" => Some(("on".into(), "Thinking On".into())),
        _ => None,
    }
}

/// Converts a raw array of strings OR `{ id, label }` objects into clean `{ id, label }` objects.
pub(crate) fn normalize_level_list(raw: &Value) -> Vec<Value> {
    let Some(arr) = raw.as_array() else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in arr {
        let s_opt = item
            .as_str()
            .or_else(|| item.get("id").and_then(|v| v.as_str()));
        if let Some(s) = s_opt {
            if let Some((id, label)) = normalize_effort(s) {
                if seen.insert(id.clone()) {
                    out.push(json!({ "id": id, "label": label }));
                }
            }
        }
    }
    out
}

pub(crate) fn pick_default_level(levels: &[Value]) -> Value {
    for pref in ["medium", "high", "low", "minimal", "xhigh", "max", "on"] {
        if let Some(found) = levels
            .iter()
            .find(|l| l.get("id").and_then(|v| v.as_str()) == Some(pref))
        {
            if let Some(id) = found.get("id") {
                return id.clone();
            }
        }
    }
    levels
        .first()
        .and_then(|l| l.get("id"))
        .cloned()
        .unwrap_or(Value::Null)
}

/// Parses `models.dev` `reasoning` + `reasoning_options` into a compact array of effort IDs.
/// Returns `Some(vec![])` when the model explicitly does not support reasoning,
/// `Some(levels)` when explicit levels are present, or `None` when unspecified.
pub(crate) fn extract_models_dev_entry(model_obj: &Value) -> Option<Vec<String>> {
    let reasoning_flag = model_obj.get("reasoning").and_then(|v| v.as_bool());
    if reasoning_flag == Some(false) {
        return Some(Vec::new());
    }

    let mut levels: Vec<String> = Vec::new();
    let mut has_toggle = false;
    let mut push_raw = |raw: &str| {
        if let Some((id, _)) = normalize_effort(raw) {
            if !levels.iter().any(|existing| existing == &id) {
                levels.push(id);
            }
        }
    };

    if let Some(opts) = model_obj.get("reasoning_options") {
        let items: Vec<&Value> = if let Some(arr) = opts.as_array() {
            arr.iter().collect()
        } else if opts.is_object() {
            vec![opts]
        } else {
            Vec::new()
        };
        for item in items {
            let ty = item
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if ty == "toggle" {
                has_toggle = true;
            } else if ty == "effort" {
                if let Some(vals) = item.get("values").and_then(|v| v.as_array()) {
                    for v in vals {
                        if let Some(s) = v.as_str() {
                            push_raw(s);
                        }
                    }
                }
            }
        }
    }

    if has_toggle {
        if !levels.iter().any(|x| x == "off") {
            levels.insert(0, "off".into());
        }
        if levels.len() == 1 {
            // Toggle-only reasoning without explicit effort tiers
            levels.push("on".into());
        }
    }

    if !levels.is_empty() {
        return Some(levels);
    }
    None
}

/// Builds a compact KV lookup map `{ "<provider>/<id>": [...], "<id>": [...] }` from `models.dev/api.json`.
pub(crate) fn build_compact_cache(feed: &Value) -> Value {
    let mut entries = Map::new();
    let mut fallback_bare = Map::new();

    if let Some(providers) = feed.as_object() {
        for (prov_key, prov_val) in providers {
            let pk = prov_key.trim().to_ascii_lowercase();
            let first = is_first_party(&pk);
            let Some(models) = prov_val.get("models").and_then(|v| v.as_object()) else {
                continue;
            };
            for (model_key, model_val) in models {
                let Some(levels) = extract_models_dev_entry(model_val) else {
                    continue;
                };
                let mk = model_key.trim().to_ascii_lowercase();
                if mk.is_empty() {
                    continue;
                }
                let lv = json!(levels);
                if first {
                    entries.insert(format!("{pk}/{mk}"), lv.clone());
                    let bare = mk.rsplit('/').next().unwrap_or(&mk);
                    entries.entry(bare.to_string()).or_insert_with(|| lv.clone());
                } else {
                    let bare = mk.rsplit('/').next().unwrap_or(&mk);
                    fallback_bare
                        .entry(format!("{pk}/{mk}"))
                        .or_insert_with(|| lv.clone());
                    fallback_bare
                        .entry(bare.to_string())
                        .or_insert_with(|| lv.clone());
                }
            }
        }
    }

    // Only fill bare IDs from non-first-party entries when no first-party definition exists.
    for (k, v) in fallback_bare {
        entries.entry(k).or_insert(v);
    }

    json!({
        "fetchedAtMs": now_ms(),
        "entries": entries
    })
}

fn candidate_keys(provider_hint: &str, model_id: &str) -> Vec<String> {
    let raw = model_id.trim().to_ascii_lowercase();
    let ph = provider_hint.trim().to_ascii_lowercase();
    let norm_provider = match ph.as_str() {
        "gemini" => "google",
        "kimi" | "moonshot" => "moonshotai",
        "qwen" => "alibaba",
        "muse" => "meta",
        other => other,
    };

    let mut out = Vec::new();
    let mut push = |s: String| {
        let clean = s.trim().to_string();
        if !clean.is_empty() && !out.contains(&clean) {
            out.push(clean);
        }
    };

    let base_no_region = raw.split('@').next().unwrap_or(&raw);
    let bare = base_no_region.rsplit('/').next().unwrap_or(base_no_region);
    let bare_dash = bare.replace('.', "-");
    let bare_dot = bare.replace('-', ".");

    if !norm_provider.is_empty() {
        push(format!("{norm_provider}/{bare}"));
        push(format!("{norm_provider}/{bare_dash}"));
        if norm_provider != ph && !ph.is_empty() {
            push(format!("{ph}/{bare}"));
        }
    }
    push(base_no_region.to_string());
    push(raw.clone());
    push(bare.to_string());
    push(bare_dash);
    push(bare_dot);
    out
}

/// Looks up exact per-model reasoning levels from the cached `models.dev` catalog.
/// Returns `Some((levels_array, default_reasoning))` when found.
pub(crate) fn lookup_reasoning_profile(
    db: &ZetoDb,
    provider_hint: &str,
    model_id: &str,
) -> Option<(Value, Value)> {
    let cached = db.get_kv(MODELS_DEV_CACHE_KV).ok().flatten()?;
    let entries = cached.get("entries").and_then(|v| v.as_object())?;
    for key in candidate_keys(provider_hint, model_id) {
        if let Some(val) = entries.get(&key) {
            let levels = normalize_level_list(val);
            if levels.is_empty() {
                return Some((json!([]), Value::Null));
            }
            let def = pick_default_level(&levels);
            return Some((Value::Array(levels), def));
        }
    }
    None
}

/// Refreshes the cached `models.dev` reasoning capability map if missing or older than 24 hours.
pub(crate) async fn refresh_cache_if_stale(db: &ZetoDb, force: bool) -> Result<usize, String> {
    if !force {
        if let Ok(Some(cached)) = db.get_kv(MODELS_DEV_CACHE_KV) {
            let fetched = cached
                .get("fetchedAtMs")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            if fetched > 0 && now_ms().saturating_sub(fetched) < CACHE_TTL_MS {
                let count = cached
                    .get("entries")
                    .and_then(|v| v.as_object())
                    .map(|m| m.len())
                    .unwrap_or(0);
                return Ok(count);
            }
        }
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let feed: Value = client
        .get(MODELS_DEV_API_URL)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let compact = build_compact_cache(&feed);
    let count = compact
        .get("entries")
        .and_then(|v| v.as_object())
        .map(|m| m.len())
        .unwrap_or(0);
    if count > 0 {
        db.set_kv(MODELS_DEV_CACHE_KV, &compact)?;
    }
    Ok(count)
}

/// Maps requested reasoning effort for OpenAI-compatible chat completions without clamping `xhigh`/`max`.
pub(crate) fn openai_effort_param(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "off" | "none" | "disabled" => Some("none"),
        "minimal" | "min" => Some("minimal"),
        "low" => Some("low"),
        "medium" | "med" => Some("medium"),
        "high" => Some("high"),
        "xhigh" | "extra_high" | "extra-high" | "x-high" => Some("xhigh"),
        "max" | "ultra" => Some("max"),
        _ => None,
    }
}

/// Parses supported effort tokens from an HTTP 400 body and chooses the closest supported level
/// at or below `requested` (falling back to the lowest advertised level if all are higher).
pub(crate) fn fallback_effort_from_400(requested: &str, lower_err: &str) -> Option<&'static str> {
    const ORDER: &[&str] = &["none", "minimal", "low", "medium", "high", "xhigh", "max"];
    let req_norm = openai_effort_param(requested).unwrap_or("medium");
    let req_idx = ORDER.iter().position(|x| *x == req_norm)?;

    let mut supported: Vec<usize> = Vec::new();
    for (idx, tok) in ORDER.iter().enumerate() {
        let quoted_dq = format!("\"{tok}\"");
        let quoted_sq = format!("'{tok}'");
        let quoted_bt = format!("`{tok}`");
        if lower_err.contains(&quoted_dq)
            || lower_err.contains(&quoted_sq)
            || lower_err.contains(&quoted_bt)
        {
            supported.push(idx);
        }
    }
    if supported.is_empty() {
        if lower_err.contains("'none'") || lower_err.contains("\"none\"") {
            return Some("none");
        }
        return None;
    }
    // Prefer highest supported value strictly below requested, or nearest above if none below.
    let pick = supported
        .iter()
        .copied()
        .filter(|i| *i < req_idx)
        .max()
        .or_else(|| supported.iter().copied().min())?;
    Some(ORDER[pick])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_object_array_and_non_reasoning_models_dev_entries() {
        let feed = json!({
            "openai": {
                "models": {
                    "model-a": {
                        "reasoning": true,
                        "reasoning_options": { "type": "effort", "values": ["low", "medium", "high", "xhigh", "max"] }
                    },
                    "model-plain": {
                        "reasoning": false
                    }
                }
            },
            "google": {
                "models": {
                    "model-b": {
                        "reasoning": true,
                        "reasoning_options": { "type": "effort", "values": ["low", "medium", "high", "xhigh"] }
                    },
                    "model-c": {
                        "reasoning": true,
                        "reasoning_options": { "type": "effort", "values": ["low", "medium", "high"] }
                    }
                }
            },
            "deepseek": {
                "models": {
                    "model-d": {
                        "reasoning": true,
                        "reasoning_options": [{ "type": "toggle" }, { "type": "effort", "values": ["low", "high", "max"] }]
                    }
                }
            },
            "aggregator": {
                "models": {
                    "model-c": {
                        "reasoning": true,
                        "reasoning_options": { "type": "effort", "values": ["none", "low", "medium", "high", "max"] }
                    }
                }
            }
        });

        let dir = std::env::temp_dir().join(format!("zeto-catalog-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).expect("temp db");
        let compact = build_compact_cache(&feed);
        db.set_kv(MODELS_DEV_CACHE_KV, &compact).unwrap();

        let (a_levels, a_def) = lookup_reasoning_profile(&db, "openai", "model-a").unwrap();
        assert_eq!(a_levels.as_array().unwrap().len(), 5);
        assert_eq!(a_levels[4], json!({ "id": "max", "label": "Max" }));
        assert_eq!(a_def, json!("medium"));

        let (b_levels, _) = lookup_reasoning_profile(&db, "gemini", "model-b").unwrap();
        assert_eq!(b_levels.as_array().unwrap().len(), 4);
        assert_eq!(b_levels[3], json!({ "id": "xhigh", "label": "Extra High" }));

        // First-party google entry must beat aggregator override
        let (c_levels, _) = lookup_reasoning_profile(&db, "google", "model-c").unwrap();
        assert_eq!(c_levels.as_array().unwrap().len(), 3);
        assert_eq!(c_levels[2], json!({ "id": "high", "label": "High" }));

        let (d_levels, _) = lookup_reasoning_profile(&db, "deepseek", "model-d").unwrap();
        let d_ids: Vec<&str> = d_levels
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|x| x.get("id").and_then(|v| v.as_str()))
            .collect();
        assert_eq!(d_ids, vec!["off", "low", "high", "max"]);

        let (plain_levels, plain_def) = lookup_reasoning_profile(&db, "openai", "model-plain").unwrap();
        assert_eq!(plain_levels, json!([]));
        assert!(plain_def.is_null());

        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn fallback_picks_nearest_supported_effort_from_400() {
        assert_eq!(
            fallback_effort_from_400("max", "unsupported value 'max'. supported values: 'low', 'medium', 'high'."),
            Some("high")
        );
        assert_eq!(
            fallback_effort_from_400("xhigh", "allowed: \"low\", \"medium\", \"high\""),
            Some("high")
        );
        assert_eq!(
            fallback_effort_from_400("minimal", "allowed: \"none\", \"low\", \"medium\", \"high\""),
            Some("none")
        );
        assert_eq!(fallback_effort_from_400("high", "invalid parameter reasoning_effort"), None);
    }
}
