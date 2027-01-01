use crate::db::{now_iso, ZetoDb};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const CRASH_CONFIG_KV: &str = "crash_report_config";
const MAX_LOCAL_REPORTS: usize = 50;
const MAX_MESSAGE_CHARS: usize = 2_000;
const MAX_STACK_CHARS: usize = 8_000;
const MAX_LOCATION_CHARS: usize = 400;

static CRASH_DB: OnceLock<ZetoDb> = OnceLock::new();
static HOOK_INSTALLED: OnceLock<()> = OnceLock::new();
static IO_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn io_guard() -> std::sync::MutexGuard<'static, ()> {
    IO_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashReportConfig {
    pub enabled: bool,
    pub auto_send: bool,
    pub endpoint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashReportRecord {
    pub id: String,
    pub source: String,
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub timestamp: String,
    pub message: String,
    pub location: String,
    pub stack: String,
    pub sent: bool,
    pub sent_at: Option<String>,
    pub last_send_error: Option<String>,
}

pub fn built_in_endpoint() -> Option<String> {
    if let Ok(env_url) = std::env::var("ZETO_CRASH_REPORT_ENDPOINT") {
        let t = env_url.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    if let Some(baked) = option_env!("ZETO_CRASH_REPORT_ENDPOINT") {
        let t = baked.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    None
}

pub fn default_config() -> CrashReportConfig {
    let env_ep = built_in_endpoint().unwrap_or_default();
    let auto_send = !env_ep.is_empty();
    CrashReportConfig {
        enabled: true,
        auto_send,
        endpoint: env_ep,
    }
}

pub fn validate_endpoint(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|e| format!("Invalid crash report endpoint URL: {e}"))?;
    let scheme = parsed.scheme();
    let host = parsed.host_str().unwrap_or("");
    let is_loopback = host == "127.0.0.1" || host == "localhost" || host == "::1";
    if scheme == "https" || (scheme == "http" && is_loopback) {
        Ok(trimmed.to_string())
    } else {
        Err("Crash report endpoint must use https:// (or http://localhost for local testing).".into())
    }
}

pub fn load_config(db: &ZetoDb) -> CrashReportConfig {
    let mut cfg = db
        .get_kv(CRASH_CONFIG_KV)
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_value::<CrashReportConfig>(v).ok())
        .unwrap_or_else(default_config);
    if cfg.endpoint.trim().is_empty() {
        if let Some(env_ep) = built_in_endpoint() {
            cfg.endpoint = env_ep;
        }
    }
    cfg
}

pub fn save_config(db: &ZetoDb, patch: &Value) -> Result<CrashReportConfig, String> {
    let mut cur = load_config(db);
    if let Some(enabled) = patch.get("enabled").and_then(|v| v.as_bool()) {
        cur.enabled = enabled;
    }
    if let Some(auto_send) = patch.get("autoSend").and_then(|v| v.as_bool()) {
        cur.auto_send = auto_send;
    }
    if let Some(ep_raw) = patch.get("endpoint").and_then(|v| v.as_str()) {
        cur.endpoint = validate_endpoint(ep_raw)?;
    }
    let val = serde_json::to_value(&cur).map_err(|e| e.to_string())?;
    db.set_kv(CRASH_CONFIG_KV, &val)?;
    Ok(cur)
}

pub fn bug_reports_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("bug-reports")
}

pub fn crashes_dir(data_dir: &Path) -> PathBuf {
    bug_reports_dir(data_dir)
}

pub fn ensure_bug_reports_dir(data_dir: &Path) -> Result<PathBuf, String> {
    let dir = bug_reports_dir(data_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create bug-reports folder: {e}"))?;
    Ok(dir)
}

pub fn open_bug_reports_folder(db: &ZetoDb) -> Result<PathBuf, String> {
    let dir = ensure_bug_reports_dir(&db.data_dir)?;
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Could not open bug-reports folder: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Could not open bug-reports folder: {e}"))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map_err(|e| format!("Could not open bug-reports folder: {e}"))?;
    }
    Ok(dir)
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let head: String = text.chars().take(max_chars).collect();
    format!("{head}\n...[truncated {} chars]", count - max_chars)
}

fn strip_home_paths(input: &str, home_dir: &str) -> String {
    let home = home_dir.trim().trim_end_matches(['/', '\\']);
    if home.len() < 4 {
        return input.to_string();
    }
    let mut out = input.to_string();
    let alt_slash = home.replace('\\', "/");
    let alt_backslash = home.replace('/', "\\");
    for needle in [home, alt_slash.as_str(), alt_backslash.as_str()] {
        if needle.is_empty() {
            continue;
        }
        #[cfg(windows)]
        {
            out = replace_ascii_ci(&out, needle, "~");
        }
        #[cfg(not(windows))]
        {
            if out.contains(needle) {
                out = out.replace(needle, "~");
            }
        }
    }
    out
}

#[cfg(windows)]
fn replace_ascii_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    let h_lower = haystack.to_ascii_lowercase();
    let n_lower = needle.to_ascii_lowercase();
    if h_lower.len() != haystack.len() || n_lower.len() != needle.len() || n_lower.is_empty() {
        return haystack.replace(needle, replacement);
    }
    let mut result = String::with_capacity(haystack.len());
    let mut last = 0;
    for (idx, _) in h_lower.match_indices(&n_lower) {
        if idx < last {
            continue;
        }
        result.push_str(&haystack[last..idx]);
        result.push_str(replacement);
        last = idx + n_lower.len();
    }
    result.push_str(&haystack[last..]);
    result
}

pub fn sanitize_text(db: Option<&ZetoDb>, raw: &str, max_chars: usize) -> String {
    let mut out = raw.to_string();
    if let Some(db_ref) = db {
        let secrets = crate::credentials::collect_secret_values(db_ref);
        out = crate::credentials::redact_string(&out, &secrets);
    }
    static URL_RE: OnceLock<regex::Regex> = OnceLock::new();
    let url_re = URL_RE.get_or_init(|| regex::Regex::new(r#"https?://[^\s"'<>\)]+"#).unwrap());
    out = url_re
        .replace_all(&out, |caps: &regex::Captures| {
            crate::credentials::redact_url_query_secrets(&caps[0])
        })
        .into_owned();
    out = crate::credentials::redact_inline_secret_patterns(&out);
    let home = crate::db::default_home_dir();
    out = strip_home_paths(&out, &home);
    // Strip common Windows/POSIX user profile prefixes even if env differs (handles spaces in Windows profile names).
    static USER_PATH_RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = USER_PATH_RE.get_or_init(|| {
        regex::Regex::new(r#"(?i)(?:[A-Z]:\\Users\\[^\\/\r\n"']+|/Users/[^/\r\n"'\s]+|/home/[^/\r\n"'\s]+)"#).unwrap()
    });
    out = re.replace_all(&out, "~").into_owned();
    truncate_chars(&out, max_chars)
}

pub fn sanitize_source(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "rust_panic" => "rust_panic".into(),
        "frontend_error" => "frontend_error".into(),
        "unhandled_rejection" => "unhandled_rejection".into(),
        "react_boundary" => "react_boundary".into(),
        "manual_test" => "manual_test".into(),
        "user_report" => "user_report".into(),
        _ => "runtime_error".into(),
    }
}

pub fn build_report(
    db: Option<&ZetoDb>,
    source: &str,
    message: &str,
    location: &str,
    stack: &str,
) -> CrashReportRecord {
    CrashReportRecord {
        id: format!("cr-{}", uuid::Uuid::new_v4().simple()),
        source: sanitize_source(source),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        timestamp: now_iso(),
        message: sanitize_text(db, message, MAX_MESSAGE_CHARS),
        location: sanitize_text(db, location, MAX_LOCATION_CHARS),
        stack: sanitize_text(db, stack, MAX_STACK_CHARS),
        sent: false,
        sent_at: None,
        last_send_error: None,
    }
}

fn write_report_file(dir: &Path, report: &CrashReportRecord) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("Failed to create crashes dir: {e}"))?;
    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ");
    let target = dir.join(format!("{stamp}-{}.json", report.id));
    let encoded = serde_json::to_string_pretty(report).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!(".{}.tmp", report.id));
    fs::write(&tmp, encoded).map_err(|e| format!("Failed to write crash report: {e}"))?;
    fs::rename(&tmp, &target).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Failed to finalize crash report: {e}")
    })?;
    prune_old_reports(dir);
    Ok(target)
}

fn find_report_path(dir: &Path, id: &str) -> Option<PathBuf> {
    let suffix = format!("-{id}.json");
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(&suffix) {
            return Some(entry.path());
        }
    }
    None
}

fn update_report_file(dir: &Path, report: &CrashReportRecord) -> Result<(), String> {
    if let Some(path) = find_report_path(dir, &report.id) {
        let encoded = serde_json::to_string_pretty(report).map_err(|e| e.to_string())?;
        let tmp = dir.join(format!(".{}.upd", report.id));
        fs::write(&tmp, encoded).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            e.to_string()
        })?;
    }
    Ok(())
}

fn prune_old_reports(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".json") && !name.starts_with('.') {
                Some((name, e.path()))
            } else {
                None
            }
        })
        .collect();
    if files.len() <= MAX_LOCAL_REPORTS {
        return;
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let remove_count = files.len() - MAX_LOCAL_REPORTS;
    for (_, path) in files.into_iter().take(remove_count) {
        let _ = fs::remove_file(path);
    }
}

pub fn record_crash_report(
    db: &ZetoDb,
    source: &str,
    message: &str,
    location: &str,
    stack: &str,
    force_record: bool,
) -> Result<Option<CrashReportRecord>, String> {
    let cfg = load_config(db);
    if !force_record && !cfg.enabled {
        return Ok(None);
    }
    let report = build_report(Some(db), source, message, location, stack);
    let _g = io_guard();
    let dir = crashes_dir(&db.data_dir);
    write_report_file(&dir, &report)?;
    Ok(Some(report))
}

pub fn list_reports(db: &ZetoDb) -> Vec<CrashReportRecord> {
    let _g = io_guard();
    let mut reports = Vec::new();
    let dirs = [bug_reports_dir(&db.data_dir), db.data_dir.join("crashes")];
    let mut seen_ids = std::collections::HashSet::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.ends_with(".json") || name.starts_with('.') {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(entry.path()) {
                if let Ok(rec) = serde_json::from_str::<CrashReportRecord>(&raw) {
                    if seen_ids.insert(rec.id.clone()) {
                        reports.push(rec);
                    }
                }
            }
        }
    }
    reports.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    reports
}

pub fn clear_reports(db: &ZetoDb) -> Result<usize, String> {
    let _g = io_guard();
    let mut removed = 0usize;
    for dir in [bug_reports_dir(&db.data_dir), db.data_dir.join("crashes")] {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".json") && fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    Ok(removed)
}

pub async fn send_report_http(endpoint: &str, report: &CrashReportRecord) -> Result<(), String> {
    let valid_url = validate_endpoint(endpoint)?;
    if valid_url.is_empty() {
        return Err("No crash report endpoint configured.".into());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let resp = client
        .post(&valid_url)
        .header("X-Zeto-Version", &report.app_version)
        .header("X-Zeto-Report-Id", &report.id)
        .json(report)
        .send()
        .await
        .map_err(|e| format!("Network error sending crash report: {e}"))?;
    if resp.status().is_success() {
        Ok(())
    } else {
        let code = resp.status().as_u16();
        Err(format!("Endpoint returned HTTP {code}"))
    }
}

pub async fn send_pending_reports(db: &ZetoDb, only_id: Option<&str>) -> Value {
    let cfg = load_config(db);
    let endpoint = match validate_endpoint(&cfg.endpoint) {
        Ok(ep) if !ep.is_empty() => ep,
        Ok(_) => {
            return json!({
                "ok": false,
                "error": "No crash report receiver is configured in this build. Reports remain saved safely in your local bug-reports folder.",
                "sent": 0,
                "failed": 0,
                "errors": [],
                "reports": list_reports(db),
            });
        }
        Err(e) => {
            return json!({
                "ok": false,
                "error": e,
                "sent": 0,
                "failed": 0,
                "errors": [e],
                "reports": list_reports(db),
            });
        }
    };

    let targets: Vec<CrashReportRecord> = list_reports(db)
        .into_iter()
        .filter(|r| match only_id {
            Some(id) => r.id == id,
            None => !r.sent,
        })
        .collect();

    let mut sent = 0usize;
    let mut failed = 0usize;
    let mut errors: Vec<String> = Vec::new();
    let dir = crashes_dir(&db.data_dir);

    for mut rec in targets {
        match send_report_http(&endpoint, &rec).await {
            Ok(()) => {
                rec.sent = true;
                rec.sent_at = Some(now_iso());
                rec.last_send_error = None;
                let _g = io_guard();
                let _ = update_report_file(&dir, &rec);
                sent += 1;
            }
            Err(err) => {
                rec.last_send_error = Some(err.clone());
                let _g = io_guard();
                let _ = update_report_file(&dir, &rec);
                errors.push(format!("{}: {err}", rec.id));
                failed += 1;
            }
        }
    }

    json!({
        "ok": failed == 0,
        "sent": sent,
        "failed": failed,
        "errors": errors,
        "reports": list_reports(db),
    })
}

pub fn spawn_pending_crash_upload(db: ZetoDb) {
    let cfg = load_config(&db);
    if !cfg.enabled || !cfg.auto_send || cfg.endpoint.trim().is_empty() {
        return;
    }
    let has_pending = list_reports(&db).iter().any(|r| !r.sent);
    if !has_pending {
        return;
    }
    tokio::spawn(async move {
        let _ = send_pending_reports(&db, None).await;
    });
}

/// Installs the global Rust panic hook once. Persists sanitized crash JSON to
/// `<data_dir>/crashes/` synchronously (zero network I/O inside panic context);
/// unsent reports are uploaded on next startup when `autoSend` is enabled.
pub fn install_panic_hook(db: ZetoDb) {
    let _ = ensure_bug_reports_dir(&db.data_dir);
    let _ = CRASH_DB.set(db);
    HOOK_INSTALLED.get_or_init(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "Unknown Rust panic".to_string()
            };
            let loc = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_default();
            let bt = std::backtrace::Backtrace::force_capture().to_string();

            if let Some(db_ref) = CRASH_DB.get() {
                if load_config(db_ref).enabled {
                    let report = build_report(None, "rust_panic", &payload, &loc, &bt);
                    let dir = crashes_dir(&db_ref.data_dir);
                    let _ = write_report_file(&dir, &report);
                }
            }
            prev(info);
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_redacts_secrets_and_home_paths() {
        let sample = "Error calling https://api.example.com?api_key=abcdef123456 with Bearer sk-test-1234567890abcdef at C:\\Users\\Alice Example\\proj\\main.rs and /home/alice/app/lib.rs";
        let out = sanitize_text(None, sample, 2000);
        assert!(!out.contains("abcdef123456"));
        assert!(!out.contains("sk-test-1234567890abcdef"));
        assert!(!out.contains("Alice Example"));
        assert!(!out.contains("/home/alice"));
        assert!(out.contains("[REDACTED]"));
        assert!(out.contains("~\\proj\\main.rs"), "got: {out}");
        assert!(out.contains("~/app/lib.rs"), "got: {out}");
    }

    #[test]
    fn endpoint_validation_enforces_https_or_loopback() {
        assert_eq!(validate_endpoint("").unwrap(), "");
        assert!(validate_endpoint("https://zetbros.com/api/crash-reports").is_ok());
        assert!(validate_endpoint("http://127.0.0.1:8080/crash").is_ok());
        assert!(validate_endpoint("http://localhost:3000/crash").is_ok());
        assert!(validate_endpoint("http://insecure.example.com/crash").is_err());
        assert!(validate_endpoint("ftp://zetbros.com/crash").is_err());
        assert!(validate_endpoint("not-a-url").is_err());
    }

    #[test]
    fn record_list_prune_and_clear_roundtrip() {
        let dir = std::env::temp_dir().join(format!("zeto-cr-test-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");
        let rec = record_crash_report(&db, "frontend_error", "Boom sk-secret-999999999999", "App.tsx:10", "stack trace", true)
            .expect("record")
            .expect("created");
        assert!(!rec.sent);
        assert!(rec.message.contains("[REDACTED]"));

        let list = list_reports(&db);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, rec.id);

        let cleared = clear_reports(&db).expect("clear");
        assert_eq!(cleared, 1);
        assert!(list_reports(&db).is_empty());

        let _ = fs::remove_dir_all(dir);
    }
}
