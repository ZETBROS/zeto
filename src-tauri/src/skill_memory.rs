use chrono::Utc;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

mod reflection;

pub use self::reflection::{
    build_reflection_prompt, compact_memory_file, extract_reflection_signals_heuristic,
    find_cross_domain_candidates, index_overview, list_pending, promote_or_merge, split_skill,
    write_pending_reflection,
};
const DEFAULT_INDEX_TEMPLATE: &str = r#"# Zeto Skill-Memory Index

Maintained strictly by the Main Assistant. Keep rows compact (~200 tokens total).
Use specific 2-level skill folders (`skills/<category>/<specific_skill>`). Never create single-level folders like `web_creation` or `game_creation`.

| Path | Keywords | Summary |
| --- | --- | --- |
"#;

const DEFAULT_USER_TEMPLATE: &str = r#"# User Profile

- Identity, OS, languages, and working style.
"#;

const DEFAULT_PREFERENCES_TEMPLATE: &str = r#"# Global Preferences

- Cross-domain rules (concise, lightweight, etc.).
"#;

const SKILL_FILES: &[&str] = &["SKILL.md", "lessons.md", "episodic.md"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexEntry {
    pub path: String,
    pub keywords: Vec<String>,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoutedSelection {
    pub skills: Vec<String>,
    pub project: Option<String>,
}

/// Returns `<data_dir>/memory`.
pub fn memory_root(data_dir: &Path) -> PathBuf {
    data_dir.join("memory")
}

/// Returns `<data_dir>/chats/<safe_chat_id>/memory_snapshot`.
pub fn chat_snapshot_dir(data_dir: &Path, chat_id: &str) -> PathBuf {
    data_dir
        .join("chats")
        .join(sanitize_chat_id(chat_id))
        .join("memory_snapshot")
}

pub fn sanitize_chat_id(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = clean.trim_matches('_');
    if trimmed.is_empty() {
        "default".to_string()
    } else {
        trimmed.chars().take(96).collect()
    }
}

/// Validates a slug segment (`[a-z0-9][a-z0-9_-]*`).
fn is_valid_slug(seg: &str) -> bool {
    if seg.is_empty() || seg.len() > 64 {
        return false;
    }
    let mut chars = seg.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// Normalize and validate a 2-level skill folder path: `skills/<category>/<specific_skill>`.
/// Rejects single-level paths like `web_creation` or `skills/web_creation`.
pub fn validate_skill_folder(raw: &str) -> Result<String, String> {
    let norm = raw
        .trim()
        .replace('\\', "/")
        .trim_matches('/')
        .to_ascii_lowercase();
    let stripped = norm.strip_prefix("skills/").unwrap_or(&norm);
    let parts: Vec<&str> = stripped.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() != 2 {
        return Err(format!(
            "Skill path '{raw}' must be a specific 2-level folder `<category>/<specific_skill>` (e.g. `web/cloudflare_d1_workers`). Single-level folders are rejected."
        ));
    }
    if !is_valid_slug(parts[0]) || !is_valid_slug(parts[1]) {
        return Err(format!(
            "Skill path '{raw}' contains invalid characters. Use lowercase letters, digits, '_' or '-'."
        ));
    }
    Ok(format!("skills/{}/{}", parts[0], parts[1]))
}

/// Normalize and validate a project folder path: `projects/<project_slug>`.
pub fn validate_project_folder(raw: &str) -> Result<String, String> {
    let norm = raw
        .trim()
        .replace('\\', "/")
        .trim_matches('/')
        .to_ascii_lowercase();
    let stripped = norm.strip_prefix("projects/").unwrap_or(&norm);
    let parts: Vec<&str> = stripped.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() != 1 || !is_valid_slug(parts[0]) {
        return Err(format!(
            "Project path '{raw}' must be `projects/<project_slug>` with lowercase slug characters."
        ));
    }
    Ok(format!("projects/{}", parts[0]))
}

/// Validate a relative markdown target under `memory/`.
pub fn validate_memory_target_file(raw: &str) -> Result<String, String> {
    let norm = raw
        .trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .trim_matches('/')
        .to_string();
    let norm_no_prefix = norm.strip_prefix("memory/").unwrap_or(&norm);
    let parts: Vec<&str> = norm_no_prefix.split('/').filter(|s| !s.is_empty()).collect();
    if parts.is_empty()
        || parts.iter().any(|p| *p == ".." || *p == ".")
        || norm_no_prefix.contains(':')
    {
        return Err(format!("Invalid memory target path: '{raw}'"));
    }
    match parts.as_slice() {
        ["global", "user.md"] => Ok("global/user.md".to_string()),
        ["global", "preferences.md"] => Ok("global/preferences.md".to_string()),
        ["INDEX.md"] | ["index.md"] => Ok("INDEX.md".to_string()),
        ["skills", cat, skill, file] => {
            let folder = validate_skill_folder(&format!("{cat}/{skill}"))?;
            let f_norm = match file.to_ascii_lowercase().as_str() {
                "skill.md" => "SKILL.md",
                "lessons.md" => "lessons.md",
                "episodic.md" => "episodic.md",
                _ => {
                    return Err(format!(
                        "Skill file '{file}' must be SKILL.md, lessons.md, or episodic.md."
                    ))
                }
            };
            Ok(format!("{folder}/{f_norm}"))
        }
        ["projects", slug, file] => {
            let folder = validate_project_folder(slug)?;
            if !file.eq_ignore_ascii_case("context.md") {
                return Err(format!(
                    "Project file '{file}' must be `context.md`."
                ));
            }
            Ok(format!("{folder}/context.md"))
        }
        _ => Err(format!(
            "Unsupported memory target '{raw}'. Use global/user.md, global/preferences.md, skills/<category>/<specific_skill>/{{SKILL.md|lessons.md|episodic.md}}, or projects/<slug>/context.md."
        )),
    }
}

fn ensure_safe_rel_path(raw: &str) -> Result<PathBuf, String> {
    let p = Path::new(raw);
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => out.push(seg),
            _ => return Err(format!("Unsafe relative path: '{raw}'")),
        }
    }
    if out.as_os_str().is_empty() {
        return Err("Relative path cannot be empty.".to_string());
    }
    Ok(out)
}

/// Redact API keys, Bearer tokens, .env values, passwords, and raw credentials before writing to disk.
pub fn redact_secrets(text: &str) -> String {
    static PATTERNS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    let list = PATTERNS.get_or_init(|| {
        vec![
            // Private key blocks
            (
                Regex::new(r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?-----END [A-Z0-9 ]*PRIVATE KEY-----").unwrap(),
                "[REDACTED_PRIVATE_KEY]",
            ),
            // Authorization / Bearer headers
            (
                Regex::new(r"(?i)(authorization\s*[:=]\s*bearer\s+)[A-Za-z0-9._\-~+/=]{8,}").unwrap(),
                "${1}[REDACTED]",
            ),
            (
                Regex::new(r"(?i)(bearer\s+)[A-Za-z0-9._\-~+/=]{16,}").unwrap(),
                "${1}[REDACTED]",
            ),
            // Well-known API key prefixes
            (Regex::new(r"\bsk-[A-Za-z0-9_\-]{12,}\b").unwrap(), "[REDACTED_KEY]"),
            (Regex::new(r"\bAIza[0-9A-Za-z_\-]{20,}\b").unwrap(), "[REDACTED_KEY]"),
            (Regex::new(r"\bAQ\.[A-Za-z0-9_\-\.]{16,}\b").unwrap(), "[REDACTED_KEY]"),
            (Regex::new(r"\bgh[pousr]_[A-Za-z0-9]{20,}\b").unwrap(), "[REDACTED_KEY]"),
            (Regex::new(r"\bgithub_pat_[A-Za-z0-9_]{20,}\b").unwrap(), "[REDACTED_KEY]"),
            (Regex::new(r"\bxox[baprs]-[A-Za-z0-9\-]{12,}\b").unwrap(), "[REDACTED_KEY]"),
            (Regex::new(r"\bAKIA[0-9A-Z]{16}\b").unwrap(), "[REDACTED_KEY]"),
            (Regex::new(r"\bpk_live_[A-Za-z0-9]{12,}\b").unwrap(), "[REDACTED_KEY]"),
            (Regex::new(r"\bsk_live_[A-Za-z0-9]{12,}\b").unwrap(), "[REDACTED_KEY]"),
            (Regex::new(r"\bmg-[0-9a-fA-F]{16,}\b").unwrap(), "[REDACTED_KEY]"),
            // .env / config assignments for secrets, keys, tokens, passwords
            (
                Regex::new(r#"(?im)^(\s*(?:export\s+)?[A-Z0-9_]*(?:API_KEY|APIKEY|SECRET|TOKEN|PASSWORD|PASSWD|PWD|PRIVATE_KEY|ACCESS_KEY|AUTH_KEY|CLIENT_SECRET|WEBHOOK_SECRET|DATABASE_URL|CONNECTION_STRING)[A-Z0-9_]*\s*[=:]\s*)("[^"]*"|'[^']*'|[^\s#]+)"#).unwrap(),
                "${1}[REDACTED]",
            ),
            // Inline JSON/prose key=value or key: value credentials
            (
                Regex::new(r#"(?i)("(?:api[_-]?key|access[_-]?token|refresh[_-]?token|client[_-]?secret|password|passwd|secret)"\s*:\s*")([^"]+)(")"#).unwrap(),
                "${1}[REDACTED]${3}",
            ),
            (
                Regex::new(r#"(?i)\b((?:password|passwd|api[_-]?key|secret|access[_-]?token|refresh[_-]?token)\s*[:=]\s*)("[^"]*"|'[^']*'|[^\s,;]+)"#).unwrap(),
                "${1}[REDACTED]",
            ),
        ]
    });
    let mut out = text.to_string();
    for (re, repl) in list {
        out = re.replace_all(&out, *repl).to_string();
    }
    out
}

/// Ensure the `memory/` directory tree and template files exist.
pub fn ensure_layout(data_dir: &Path) -> Result<PathBuf, String> {
    let root = memory_root(data_dir);
    for sub in ["global", "skills", "projects", "pending", "archive/pending"] {
        fs::create_dir_all(root.join(sub))
            .map_err(|e| format!("Failed to create memory/{sub}: {e}"))?;
    }
    let seeds = [
        ("INDEX.md", DEFAULT_INDEX_TEMPLATE),
        ("global/user.md", DEFAULT_USER_TEMPLATE),
        ("global/preferences.md", DEFAULT_PREFERENCES_TEMPLATE),
    ];
    for (rel, body) in seeds {
        let p = root.join(rel);
        if !p.exists() {
            fs::write(&p, body).map_err(|e| format!("Failed to seed memory/{rel}: {e}"))?;
        }
    }
    Ok(root)
}

pub fn parse_index_entries(index_md: &str) -> Vec<IndexEntry> {
    let mut out = Vec::new();
    for line in index_md.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            continue;
        }
        let cols: Vec<&str> = trimmed
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cols.len() < 2 {
            continue;
        }
        let raw_path = cols[0].trim_matches('`').trim();
        if raw_path.is_empty()
            || raw_path.eq_ignore_ascii_case("path")
            || raw_path.chars().all(|c| c == '-' || c == ':' || c == ' ')
        {
            continue;
        }
        let norm_path = raw_path.replace('\\', "/").trim_matches('/').to_string();
        if !(norm_path.starts_with("skills/") || norm_path.starts_with("projects/")) {
            continue;
        }
        let kw_raw = cols[1];
        let keywords: Vec<String> = kw_raw
            .split([',', ';'])
            .map(|k| k.trim().trim_matches('`').to_ascii_lowercase())
            .filter(|k| !k.is_empty())
            .collect();
        let summary = cols.get(2).copied().unwrap_or("").trim().to_string();
        out.push(IndexEntry {
            path: norm_path,
            keywords,
            summary,
        });
    }
    out
}

pub fn format_index_entries(entries: &[IndexEntry]) -> String {
    let mut out = String::from(
        "# Zeto Skill-Memory Index\n\n\
         Maintained strictly by the Main Assistant. Keep rows compact (~200 tokens total).\n\
         Use specific 2-level skill folders (`skills/<category>/<specific_skill>`). Never create single-level folders.\n\n\
         | Path | Keywords | Summary |\n\
         | --- | --- | --- |\n",
    );
    let mut sorted: Vec<&IndexEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    for e in sorted {
        let kw = e.keywords.join(", ");
        let sum = e.summary.replace('|', "/").replace('\n', " ");
        out.push_str(&format!("| `{}` | {} | {} |\n", e.path, kw, sum));
    }
    out
}

pub fn upsert_index_entry(
    root: &Path,
    entry_path: &str,
    keywords: &[String],
    summary: &str,
) -> Result<(), String> {
    let idx_path = root.join("INDEX.md");
    let raw = fs::read_to_string(&idx_path).unwrap_or_else(|_| DEFAULT_INDEX_TEMPLATE.to_string());
    let mut entries = parse_index_entries(&raw);
    let norm_kws: Vec<String> = {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for k in keywords {
            let kl = k.trim().to_ascii_lowercase();
            if !kl.is_empty() && seen.insert(kl.clone()) {
                out.push(kl);
            }
        }
        out
    };
    if let Some(existing) = entries.iter_mut().find(|e| e.path == entry_path) {
        for k in norm_kws {
            if !existing.keywords.contains(&k) {
                existing.keywords.push(k);
            }
        }
        if !summary.trim().is_empty() {
            existing.summary = summary.trim().to_string();
        }
    } else {
        entries.push(IndexEntry {
            path: entry_path.to_string(),
            keywords: norm_kws,
            summary: summary.trim().to_string(),
        });
    }
    let rendered = redact_secrets(&format_index_entries(&entries));
    fs::write(&idx_path, rendered).map_err(|e| format!("Failed to update INDEX.md: {e}"))
}

pub fn remove_index_entry(root: &Path, entry_path: &str) -> Result<(), String> {
    let idx_path = root.join("INDEX.md");
    let raw = fs::read_to_string(&idx_path).unwrap_or_else(|_| DEFAULT_INDEX_TEMPLATE.to_string());
    let entries: Vec<IndexEntry> = parse_index_entries(&raw)
        .into_iter()
        .filter(|e| e.path != entry_path)
        .collect();
    fs::write(&idx_path, format_index_entries(&entries))
        .map_err(|e| format!("Failed to update INDEX.md: {e}"))
}

fn tokenize_for_match(text: &str) -> BTreeSet<String> {
    text.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
        .filter(|s| s.len() >= 2)
        .map(ToString::to_string)
        .collect()
}

/// Read `memory/INDEX.md` and select at most 2 matching leaf skill folders and 1 matching project folder.
pub fn route_relevant_paths(
    data_dir: &Path,
    query_text: &str,
    workspace_path: Option<&str>,
) -> RoutedSelection {
    let Ok(root) = ensure_layout(data_dir) else {
        return RoutedSelection {
            skills: Vec::new(),
            project: None,
        };
    };
    let index_md = fs::read_to_string(root.join("INDEX.md")).unwrap_or_default();
    let entries = parse_index_entries(&index_md);
    let q_low = query_text.to_ascii_lowercase();
    let q_tokens = tokenize_for_match(query_text);
    let ws_name = workspace_path
        .and_then(|p| Path::new(p).file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let ws_slug = ws_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>();
    let ws_tokens = tokenize_for_match(&ws_name);

    let mut skill_scores: Vec<(i32, String)> = Vec::new();
    let mut project_scores: Vec<(i32, String)> = Vec::new();

    for e in entries {
        if e.path.starts_with("skills/") {
            // Only route valid 2-level leaf folders
            if validate_skill_folder(&e.path).is_err() {
                continue;
            }
            let mut score = 0i32;
            let slug_parts: Vec<&str> = e
                .path
                .strip_prefix("skills/")
                .unwrap_or("")
                .split('/')
                .collect();
            for part in slug_parts {
                for tok in tokenize_for_match(part) {
                    if q_tokens.contains(&tok) {
                        score += 3;
                    } else if tok.len() >= 3 && q_low.contains(&tok) {
                        score += 2;
                    }
                    if ws_tokens.contains(&tok) {
                        score += 1;
                    }
                }
            }
            for kw in &e.keywords {
                if kw.contains(' ') {
                    if q_low.contains(kw) {
                        score += 5;
                    }
                } else if q_tokens.contains(kw) {
                    score += 4;
                } else if kw.len() >= 3 && q_low.contains(kw) {
                    score += 2;
                }
                if !ws_name.is_empty() && (ws_name.contains(kw) || ws_tokens.contains(kw)) {
                    score += 2;
                }
            }
            if score > 0 {
                skill_scores.push((score, e.path));
            }
        } else if e.path.starts_with("projects/") {
            let slug = e.path.strip_prefix("projects/").unwrap_or("");
            let mut score = 0i32;
            if !ws_slug.is_empty() && (ws_slug == slug || ws_name.contains(slug)) {
                score += 10;
            }
            if slug.len() >= 3 && q_tokens.contains(slug) {
                score += 5;
            }
            for kw in &e.keywords {
                if !ws_name.is_empty() && ws_name.contains(kw) {
                    score += 6;
                }
                if q_tokens.contains(kw) || (kw.len() >= 3 && q_low.contains(kw)) {
                    score += 3;
                }
            }
            if score > 0 {
                project_scores.push((score, e.path));
            }
        }
    }

    skill_scores.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    project_scores.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    RoutedSelection {
        skills: skill_scores.into_iter().take(2).map(|(_, p)| p).collect(),
        project: project_scores.into_iter().next().map(|(_, p)| p),
    }
}

fn copy_if_exists(src: &Path, dst: &Path) -> Result<bool, String> {
    if !src.is_file() {
        return Ok(false);
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create snapshot dir: {e}"))?;
    }
    let body = fs::read_to_string(src).unwrap_or_default();
    fs::write(dst, redact_secrets(&body))
        .map_err(|e| format!("Failed to copy snapshot file: {e}"))?;
    Ok(true)
}

/// Snapshot global/user.md + global/preferences.md + matched leaf skill folder(s) + matched project context.md
/// into `chats/<chat_id>/memory_snapshot/`. Existing snapshot is preserved so chat-local tweaks stay isolated.
pub fn ensure_chat_snapshot(
    data_dir: &Path,
    chat_id: &str,
    query_text: &str,
    workspace_path: Option<&str>,
) -> Result<Value, String> {
    let root = ensure_layout(data_dir)?;
    let snap_dir = chat_snapshot_dir(data_dir, chat_id);
    let manifest_path = snap_dir.join("manifest.json");
    if manifest_path.is_file() {
        let raw = fs::read_to_string(&manifest_path).unwrap_or_default();
        if let Ok(parsed) = serde_json::from_str::<Value>(&raw) {
            return Ok(parsed);
        }
    }

    fs::create_dir_all(snap_dir.join("global")).map_err(|e| e.to_string())?;
    fs::create_dir_all(snap_dir.join("overrides")).map_err(|e| e.to_string())?;

    let mut copied_files: Vec<String> = Vec::new();
    for gfile in ["global/user.md", "global/preferences.md"] {
        if copy_if_exists(&root.join(gfile), &snap_dir.join(gfile))? {
            copied_files.push(gfile.to_string());
        }
    }

    let routed = route_relevant_paths(data_dir, query_text, workspace_path);
    for skill_dir in &routed.skills {
        for sf in SKILL_FILES {
            let rel = format!("{skill_dir}/{sf}");
            if copy_if_exists(&root.join(&rel), &snap_dir.join(&rel))? {
                copied_files.push(rel);
            }
        }
    }
    if let Some(ref proj_dir) = routed.project {
        let rel = format!("{proj_dir}/context.md");
        if copy_if_exists(&root.join(&rel), &snap_dir.join(&rel))? {
            copied_files.push(rel);
        }
    }

    let manifest = json!({
        "chatId": sanitize_chat_id(chat_id),
        "createdAt": Utc::now().to_rfc3339(),
        "routedSkills": routed.skills,
        "routedProject": routed.project,
        "inheritedFiles": copied_files,
    });
    fs::write(&manifest_path, serde_json::to_string_pretty(&manifest).unwrap_or_default())
        .map_err(|e| format!("Failed to write snapshot manifest: {e}"))?;
    Ok(manifest)
}

/// Write a chat-local memory override strictly inside `chats/<chat_id>/memory_snapshot/overrides/`.
/// NEVER mutates any file under `memory/`.
pub fn write_chat_snapshot_override(
    data_dir: &Path,
    chat_id: &str,
    rel_name: &str,
    content: &str,
) -> Result<PathBuf, String> {
    let _ = ensure_layout(data_dir)?;
    let snap_dir = chat_snapshot_dir(data_dir, chat_id);
    let overrides_dir = snap_dir.join("overrides");
    fs::create_dir_all(&overrides_dir).map_err(|e| e.to_string())?;
    let safe_rel = ensure_safe_rel_path(rel_name)?;
    let dst = overrides_dir.join(safe_rel);
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let clean = redact_secrets(content);
    fs::write(&dst, clean).map_err(|e| format!("Failed to write chat override: {e}"))?;
    Ok(dst)
}

fn collect_md_files_under(dir: &Path, prefix: &str, out: &mut Vec<(String, String)>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for ent in entries {
        let path = ent.path();
        let name = ent.file_name().to_string_lossy().to_string();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if path.is_dir() {
            collect_md_files_under(&path, &rel, out);
        } else if name.to_ascii_lowercase().ends_with(".md") {
            if let Ok(body) = fs::read_to_string(&path) {
                let trimmed = body.trim();
                if !trimmed.is_empty() {
                    out.push((rel, trimmed.to_string()));
                }
            }
        }
    }
}

fn is_placeholder_only_md(body: &str) -> bool {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed == DEFAULT_USER_TEMPLATE.trim() || trimmed == DEFAULT_PREFERENCES_TEMPLATE.trim() {
        return true;
    }
    trimmed.lines().all(|l| {
        let t = l.trim();
        t.is_empty() || t.starts_with('#') || (t.starts_with("<!--") && t.ends_with("-->"))
    })
}

/// Format the chat's isolated snapshot for system-prompt injection with explicit provenance labels:
/// `inherited_global` vs `chat_override`. Skips untouched default placeholder templates.
pub fn format_chat_snapshot_block(
    data_dir: &Path,
    chat_id: &str,
    query_text: &str,
    workspace_path: Option<&str>,
) -> Option<String> {
    let _ = ensure_chat_snapshot(data_dir, chat_id, query_text, workspace_path).ok()?;
    let snap_dir = chat_snapshot_dir(data_dir, chat_id);
    let mut sections: Vec<String> = Vec::new();

    for gfile in ["global/user.md", "global/preferences.md"] {
        if let Ok(body) = fs::read_to_string(snap_dir.join(gfile)) {
            let trimmed = body.trim();
            if !is_placeholder_only_md(trimmed) {
                sections.push(format!(
                    "### [provenance: inherited_global] {gfile}\n{trimmed}"
                ));
            }
        }
    }
    let mut skill_files = Vec::new();
    collect_md_files_under(&snap_dir.join("skills"), "skills", &mut skill_files);
    for (rel, body) in skill_files {
        sections.push(format!(
            "### [provenance: inherited_global] {rel}\n{body}"
        ));
    }
    let mut proj_files = Vec::new();
    collect_md_files_under(&snap_dir.join("projects"), "projects", &mut proj_files);
    for (rel, body) in proj_files {
        sections.push(format!(
            "### [provenance: inherited_global] {rel}\n{body}"
        ));
    }
    let mut override_files = Vec::new();
    collect_md_files_under(&snap_dir.join("overrides"), "overrides", &mut override_files);
    for (rel, body) in override_files {
        sections.push(format!(
            "### [provenance: chat_override] {rel}\n{body}"
        ));
    }
    if sections.is_empty() {
        None
    } else {
        Some(format!(
            "[Skill-Memory Snapshot (isolated to this chat; edits stay in chat_override)]\n{}",
            sections.join("\n\n")
        ))
    }
}
