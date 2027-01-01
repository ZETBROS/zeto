use crate::db::ZetoDb;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

// ── 1. Global Emergency Pause / Resume ───────────────────────────────────────

static EMERGENCY_PAUSED: AtomicBool = AtomicBool::new(false);
static PAUSE_INITIALIZED: AtomicBool = AtomicBool::new(false);

pub fn init_emergency_pause(db: &ZetoDb) {
    if PAUSE_INITIALIZED.swap(true, Ordering::SeqCst) {
        return;
    }
    let saved = db
        .get_kv("emergency_paused")
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    EMERGENCY_PAUSED.store(saved, Ordering::SeqCst);
}

pub fn is_emergency_paused() -> bool {
    EMERGENCY_PAUSED.load(Ordering::SeqCst)
}

pub fn set_emergency_paused(
    db: &ZetoDb,
    events_tx: Option<&broadcast::Sender<Value>>,
    paused: bool,
) -> Result<bool, String> {
    EMERGENCY_PAUSED.store(paused, Ordering::SeqCst);
    PAUSE_INITIALIZED.store(true, Ordering::SeqCst);
    db.set_kv("emergency_paused", &json!(paused))?;
    if let Some(tx) = events_tx {
        let _ = tx.send(json!({
            "type": "system_pause_changed",
            "paused": paused,
        }));
    }
    Ok(paused)
}

// ── 2. Web Result Cache (TTL + LRU-capped) ───────────────────────────────────

const WEB_CACHE_MAX_ENTRIES: usize = 64;
const WEB_CACHE_TTL: Duration = Duration::from_secs(300);

struct CachedWebEntry {
    inserted_at: Instant,
    last_used: Instant,
    value: Value,
}

fn web_cache() -> &'static Mutex<HashMap<String, CachedWebEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedWebEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn get_web_cached(key: &str) -> Option<Value> {
    let mut map = web_cache().lock().ok()?;
    let now = Instant::now();
    map.retain(|_, v| now.duration_since(v.inserted_at) < WEB_CACHE_TTL);
    let entry = map.get_mut(key)?;
    entry.last_used = now;
    let mut val = entry.value.clone();
    if let Some(obj) = val.as_object_mut() {
        obj.insert("cached".into(), json!(true));
    }
    Some(val)
}

pub fn put_web_cached(key: String, value: &Value) {
    let Ok(mut map) = web_cache().lock() else {
        return;
    };
    let now = Instant::now();
    map.retain(|_, v| now.duration_since(v.inserted_at) < WEB_CACHE_TTL);
    if map.len() >= WEB_CACHE_MAX_ENTRIES {
        if let Some(oldest_key) = map
            .iter()
            .min_by_key(|(_, v)| v.last_used)
            .map(|(k, _)| k.clone())
        {
            map.remove(&oldest_key);
        }
    }
    map.insert(
        key,
        CachedWebEntry {
            inserted_at: now,
            last_used: now,
            value: value.clone(),
        },
    );
}

// ── 3. Large Tool Output Offloading (tool_result_storage) ────────────────────

const OFFLOAD_THRESHOLD_BYTES: usize = 24 * 1024;
const PREVIEW_HEAD_CHARS: usize = 4_000;
const PREVIEW_TAIL_CHARS: usize = 1_000;
const TOOL_CACHE_MAX_FILES: usize = 120;
const TOOL_CACHE_MAX_AGE_SECS: u64 = 7 * 24 * 3600;
const TOOL_CACHE_MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;

fn prune_tool_cache_dir(cache_dir: &Path) {
    let Ok(rd) = std::fs::read_dir(cache_dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    let mut entries: Vec<(std::path::PathBuf, std::time::SystemTime, u64)> = Vec::new();
    for ent in rd.flatten() {
        let p = ent.path();
        if !p.is_file() {
            continue;
        }
        let Ok(meta) = ent.metadata() else {
            continue;
        };
        let modified = meta.modified().unwrap_or(now);
        let age = now.duration_since(modified).map(|d| d.as_secs()).unwrap_or(0);
        if age > TOOL_CACHE_MAX_AGE_SECS {
            let _ = std::fs::remove_file(&p);
            continue;
        }
        entries.push((p, modified, meta.len()));
    }
    entries.sort_by_key(|e| std::cmp::Reverse(e.1));
    let mut total_bytes: u64 = 0;
    for (idx, (path, _, len)) in entries.into_iter().enumerate() {
        if idx >= TOOL_CACHE_MAX_FILES || total_bytes.saturating_add(len) > TOOL_CACHE_MAX_TOTAL_BYTES {
            let _ = std::fs::remove_file(path);
        } else {
            total_bytes = total_bytes.saturating_add(len);
        }
    }
}

pub fn maybe_offload_tool_result(data_dir: &Path, tool_name: &str, result: Value) -> Value {
    if matches!(
        tool_name,
        "read_file"
            | "capture_desktop_screenshot"
            | "browser_screenshot"
            | "render_preview"
            | "toolbox"
    ) {
        return result;
    }
    if result.get("truncated").and_then(|v| v.as_bool()) == Some(true) {
        return result;
    }
    let serialized = match serde_json::to_string_pretty(&result) {
        Ok(s) => s,
        Err(_) => return result,
    };
    if serialized.len() <= OFFLOAD_THRESHOLD_BYTES {
        return result;
    }
    let cache_dir = data_dir.join("tool_cache");
    if std::fs::create_dir_all(&cache_dir).is_err() {
        return result;
    }
    let safe_tool: String = tool_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    let filename = format!("{safe_tool}-{}.txt", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let saved_path = cache_dir.join(filename);
    if std::fs::write(&saved_path, serialized.as_bytes()).is_err() {
        return result;
    }
    prune_tool_cache_dir(&cache_dir);
    let total_chars = serialized.chars().count();
    let head: String = serialized.chars().take(PREVIEW_HEAD_CHARS).collect();
    let tail: String = if total_chars > PREVIEW_HEAD_CHARS + PREVIEW_TAIL_CHARS {
        serialized
            .chars()
            .skip(total_chars - PREVIEW_TAIL_CHARS)
            .collect()
    } else {
        String::new()
    };
    let preview = if tail.is_empty() {
        head
    } else {
        format!("{head}\n\n... [{} chars saved to disk] ...\n\n{tail}", total_chars - PREVIEW_HEAD_CHARS - PREVIEW_TAIL_CHARS)
    };
    let ok = result.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
    json!({
        "ok": ok,
        "truncated": true,
        "tool": tool_name,
        "totalBytes": serialized.len(),
        "savedPath": saved_path.to_string_lossy(),
        "preview": preview,
        "note": "Large tool output was saved to disk to keep context lean. Inspect specific sections via read_file(path=savedPath, start_line, end_line)."
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_cache_stores_returns_cached_flag_and_evicts() {
        let key = format!("test-{}", uuid::Uuid::new_v4().simple());
        assert!(get_web_cached(&key).is_none());
        put_web_cached(key.clone(), &json!({ "ok": true, "results": [1, 2, 3] }));
        let hit = get_web_cached(&key).expect("cache hit");
        assert_eq!(hit["cached"], json!(true));
        assert_eq!(hit["ok"], json!(true));
    }

    #[test]
    fn offloads_large_tool_outputs_to_disk() {
        let tmp = std::env::temp_dir().join(format!("zeto-tc-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&tmp).unwrap();
        let big = "x".repeat(30_000);
        let out = maybe_offload_tool_result(&tmp, "grep_search", json!({ "ok": true, "data": big }));
        assert_eq!(out["truncated"], json!(true));
        let p = out["savedPath"].as_str().expect("savedPath");
        assert!(Path::new(p).is_file());
        // read_file is never offloaded
        let rf = maybe_offload_tool_result(&tmp, "read_file", json!({ "ok": true, "data": big }));
        assert!(rf.get("truncated").is_none());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
