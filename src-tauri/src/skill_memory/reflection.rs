use super::*;
use std::collections::BTreeMap;
/// Build the post-chat reflection prompt extracting the 4 concrete signals.
pub fn build_reflection_prompt(
    chat_id: &str,
    workspace_path: Option<&str>,
    transcript: &str,
    tool_logs: &str,
) -> String {
    let ws = workspace_path.unwrap_or("(none)");
    format!(
        "You are Zeto's post-chat reflection pass (read-only candidate generator — do NOT write global memory directly).\n\
         Analyze this chat (`{chat_id}`, workspace: `{ws}`) and extract ONLY concrete, reusable lessons into Markdown.\n\
         Never include API keys, tokens, passwords, or `.env` values.\n\n\
         Output strictly these 4 sections (1-3 crisp bullets each, or `- (none)` if empty):\n\
         ## What went wrong / user corrections\n\
         ## Where it struggled\n\
         ## How it fixed it\n\
         ## What the user liked\n\
         ## Suggested target\n\
         (Single specific 2-level path like `skills/android/audio_tts_stt/lessons.md` or `projects/<slug>/context.md` — never single-level folders like `web_creation`.)\n\n\
         [Transcript]\n{transcript}\n\n[Tool Logs]\n{tool_logs}"
    )
}

/// Deterministic fallback reflection extractor (used offline or when LLM reflection fails).
pub fn extract_reflection_signals_heuristic(messages: &[Value]) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
    let mut wrong = Vec::new();
    let mut struggled = Vec::new();
    let mut fixed = Vec::new();
    let mut liked = Vec::new();
    for m in messages {
        let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("");
        let text = m.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
        let low = text.to_ascii_lowercase();
        if role == "user" && !text.is_empty() {
            if low.starts_with("no")
                || low.contains("wrong")
                || low.contains("don't")
                || low.contains("redo")
                || low.contains("instead")
                || low.contains("fix ")
            {
                wrong.push(text.chars().take(180).collect::<String>());
            }
            if low.contains("good")
                || low.contains("nice")
                || low.contains("great")
                || low.contains("perfect")
                || low.contains("works")
                || low.contains("liked")
            {
                liked.push(text.chars().take(180).collect::<String>());
            }
        }
        if let Some(steps) = m.get("steps").and_then(|v| v.as_array()) {
            for s in steps {
                let label = s.get("label").and_then(|v| v.as_str()).unwrap_or("");
                let detail = s.get("detail").and_then(|v| v.as_str()).unwrap_or("");
                let combined = format!("{label} {detail}");
                let clow = combined.to_ascii_lowercase();
                if clow.contains("failed") || clow.contains("error") || clow.contains("blocked") || clow.contains("timeout") {
                    struggled.push(combined.trim().chars().take(180).collect::<String>());
                } else if label.starts_with("Edited ") || label.starts_with("Ran ") {
                    fixed.push(combined.trim().chars().take(180).collect::<String>());
                }
            }
        }
    }
    wrong.truncate(5);
    struggled.truncate(5);
    fixed.truncate(5);
    liked.truncate(5);
    (wrong, struggled, fixed, liked)
}

/// Write a candidate post-chat reflection diff into `memory/pending/<chat_id>_<timestamp>.md`
/// with full secrets redaction.
pub fn write_pending_reflection(
    data_dir: &Path,
    chat_id: &str,
    suggested_target: &str,
    signals_markdown: &str,
    source_summary: &str,
) -> Result<Value, String> {
    let root = ensure_layout(data_dir)?;
    let safe_id = sanitize_chat_id(chat_id);
    let ts = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let filename = format!("{safe_id}_{ts}.md");
    let path = root.join("pending").join(&filename);
    let clean_target = redact_secrets(suggested_target.trim());
    let clean_body = redact_secrets(signals_markdown.trim());
    let clean_summary = redact_secrets(source_summary.trim());

    let content = format!(
        "---\nchat_id: {safe_id}\ncreated_at: {}\nsuggested_target: {}\nstatus: pending\n---\n\n\
         # Pending Reflection: {safe_id}\n\n\
         {}\n\n\
         {}\n",
        Utc::now().to_rfc3339(),
        if clean_target.is_empty() { "global/preferences.md" } else { clean_target.as_str() },
        if clean_summary.is_empty() { String::new() } else { format!("Summary: {clean_summary}") },
        clean_body
    );
    fs::write(&path, redact_secrets(&content))
        .map_err(|e| format!("Failed to write pending reflection: {e}"))?;
    Ok(json!({
        "ok": true,
        "file": filename,
        "path": format!("memory/pending/{filename}"),
        "suggestedTarget": clean_target,
    }))
}

pub fn list_pending(data_dir: &Path) -> Result<Vec<Value>, String> {
    let root = ensure_layout(data_dir)?;
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(root.join("pending")) else {
        return Ok(out);
    };
    let mut files: Vec<_> = rd.flatten().collect();
    files.sort_by_key(|e| e.file_name());
    for ent in files {
        let p = ent.path();
        if !p.is_file() {
            continue;
        }
        let name = ent.file_name().to_string_lossy().to_string();
        if !name.to_ascii_lowercase().ends_with(".md") {
            continue;
        }
        let body = fs::read_to_string(&p).unwrap_or_default();
        let mut suggested = String::new();
        let mut chat_id = String::new();
        for line in body.lines().take(12) {
            if let Some(v) = line.strip_prefix("suggested_target:") {
                suggested = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("chat_id:") {
                chat_id = v.trim().to_string();
            }
        }
        let preview: String = body.chars().take(600).collect();
        out.push(json!({
            "file": name,
            "chatId": chat_id,
            "suggestedTarget": suggested,
            "lines": body.lines().count(),
            "preview": preview,
        }));
    }
    Ok(out)
}

fn normalize_rule_key(line: &str) -> String {
    static CORR_SUFFIX: OnceLock<Regex> = OnceLock::new();
    let re = CORR_SUFFIX.get_or_init(|| Regex::new(r"\s*\*\(correction\s+[0-9-]+\)\*\s*$").unwrap());
    let base = line.trim().trim_start_matches(['-', '*', '+']).trim();
    let stripped = re.replace(base, "");
    stripped
        .trim()
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Main Assistant gatekeeper: deduplicate & merge rules into a target Markdown file,
/// update `INDEX.md` for skill/project paths, and archive/delete processed pending reflection.
pub fn promote_or_merge(
    data_dir: &Path,
    target_rel: &str,
    rules: &[String],
    keywords: &[String],
    summary: &str,
    pending_file: Option<&str>,
    is_explicit_correction: bool,
    delete_pending: bool,
) -> Result<Value, String> {
    let root = ensure_layout(data_dir)?;
    let valid_rel = validate_memory_target_file(target_rel)?;
    let dst = root.join(&valid_rel);
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create target dir: {e}"))?;
    }

    let existing = fs::read_to_string(&dst).unwrap_or_else(|_| {
        let heading = valid_rel
            .rsplit('/')
            .next()
            .unwrap_or("memory")
            .trim_end_matches(".md");
        format!("# {heading}\n\n")
    });
    let mut existing_keys: BTreeSet<String> = existing
        .lines()
        .filter(|l| l.trim_start().starts_with("- ") || l.trim_start().starts_with("* "))
        .map(normalize_rule_key)
        .filter(|k| !k.is_empty())
        .collect();

    let mut added = Vec::new();
    let mut skipped_dups = 0usize;
    let stamp = Utc::now().format("%Y-%m-%d").to_string();
    let is_episodic = valid_rel.ends_with("/episodic.md");

    for raw_rule in rules {
        let clean = redact_secrets(raw_rule.trim().trim_start_matches(['-', '*', '+']).trim());
        if clean.is_empty() {
            continue;
        }
        let key = normalize_rule_key(&clean);
        if existing_keys.contains(&key) {
            skipped_dups += 1;
            continue;
        }
        existing_keys.insert(key);
        let formatted = if is_episodic && !clean.starts_with('[') {
            format!("- [{stamp}] {clean}")
        } else if is_explicit_correction {
            format!("- {clean} *(correction {stamp})*")
        } else {
            format!("- {clean}")
        };
        added.push(formatted);
    }

    let mut final_body = existing.trim_end().to_string();
    if !added.is_empty() {
        if !final_body.is_empty() {
            final_body.push('\n');
        }
        final_body.push_str(&added.join("\n"));
        final_body.push('\n');
    } else if !final_body.ends_with('\n') {
        final_body.push('\n');
    }
    fs::write(&dst, redact_secrets(&final_body))
        .map_err(|e| format!("Failed to write memory/{valid_rel}: {e}"))?;

    // Update INDEX.md when targeting a skill leaf folder or project folder.
    if let Some((folder, _)) = valid_rel.rsplit_once('/') {
        if folder.starts_with("skills/") || folder.starts_with("projects/") {
            let mut kws = keywords.to_vec();
            if kws.is_empty() {
                if let Some(last) = folder.rsplit('/').next() {
                    kws.extend(tokenize_for_match(last));
                }
            }
            upsert_index_entry(&root, folder, &kws, summary)?;
        }
    }

    // Archive or delete processed pending file.
    let mut processed_pending = None;
    if let Some(pf) = pending_file.map(str::trim).filter(|s| !s.is_empty()) {
        let safe_name = ensure_safe_rel_path(pf)?;
        let src_p = root.join("pending").join(&safe_name);
        if src_p.is_file() {
            if delete_pending {
                let _ = fs::remove_file(&src_p);
                processed_pending = Some("deleted".to_string());
            } else {
                let arch_dir = root.join("archive/pending");
                fs::create_dir_all(&arch_dir).map_err(|e| e.to_string())?;
                let dst_p = arch_dir.join(&safe_name);
                let _ = fs::rename(&src_p, &dst_p).or_else(|_| {
                    let b = fs::read_to_string(&src_p).unwrap_or_default();
                    fs::write(&dst_p, redact_secrets(&b))?;
                    fs::remove_file(&src_p)
                });
                processed_pending = Some(format!("archive/pending/{}", safe_name.to_string_lossy()));
            }
        }
    }

    let cross_domain = find_cross_domain_candidates(&root).unwrap_or_default();
    Ok(json!({
        "ok": true,
        "target": valid_rel,
        "addedCount": added.len(),
        "skippedDuplicates": skipped_dups,
        "pendingAction": processed_pending,
        "crossDomainCandidates": cross_domain,
    }))
}

/// Split an overloaded skill folder into two specific 2-level leaf folders and update INDEX.md.
pub fn split_skill(
    data_dir: &Path,
    source_skill: &str,
    target_a: &str,
    keywords_a: &[String],
    summary_a: &str,
    rules_a: &[String],
    target_b: &str,
    keywords_b: &[String],
    summary_b: &str,
    rules_b: &[String],
    archive_source: bool,
) -> Result<Value, String> {
    let root = ensure_layout(data_dir)?;
    let src_folder = validate_skill_folder(source_skill)?;
    let folder_a = validate_skill_folder(target_a)?;
    let folder_b = validate_skill_folder(target_b)?;
    if folder_a == folder_b {
        return Err("Split targets must be two distinct 2-level skill folders.".to_string());
    }

    promote_or_merge(
        data_dir,
        &format!("{folder_a}/SKILL.md"),
        rules_a,
        keywords_a,
        summary_a,
        None,
        false,
        false,
    )?;
    promote_or_merge(
        data_dir,
        &format!("{folder_b}/SKILL.md"),
        rules_b,
        keywords_b,
        summary_b,
        None,
        false,
        false,
    )?;

    if archive_source {
        let src_dir = root.join(&src_folder);
        if src_dir.is_dir() && src_folder != folder_a && src_folder != folder_b {
            let stamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
            let arch_dst = root.join("archive").join(format!("{src_folder}_{stamp}"));
            if let Some(parent) = arch_dst.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::rename(&src_dir, &arch_dst);
            remove_index_entry(&root, &src_folder)?;
        }
    }

    Ok(json!({
        "ok": true,
        "source": src_folder,
        "created": [folder_a, folder_b],
        "archivedSource": archive_source,
    }))
}

/// Compact a memory `.md` file to a soft cap (default 120 lines, clamped 40..=200),
/// archiving older bullet entries under `memory/archive/<rel>`.
pub fn compact_memory_file(
    data_dir: &Path,
    target_rel: &str,
    max_lines: usize,
) -> Result<Value, String> {
    let root = ensure_layout(data_dir)?;
    let valid_rel = validate_memory_target_file(target_rel)?;
    let path = root.join(&valid_rel);
    if !path.is_file() {
        return Ok(json!({ "ok": true, "target": valid_rel, "compacted": false, "reason": "File not found." }));
    }
    let cap = max_lines.clamp(40, 200);
    let body = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let lines: Vec<&str> = body.lines().collect();
    if lines.len() <= cap {
        return Ok(json!({
            "ok": true,
            "target": valid_rel,
            "compacted": false,
            "linesBefore": lines.len(),
            "linesAfter": lines.len(),
        }));
    }

    // Preserve header lines up to first blank/bullet, deduplicate bullets keeping most recent entries within cap.
    let mut header: Vec<String> = Vec::new();
    let mut bullets: Vec<String> = Vec::new();
    let mut in_bullets = false;
    for l in &lines {
        let t = l.trim_start();
        if t.starts_with("- ") || t.starts_with("* ") {
            in_bullets = true;
            bullets.push((*l).to_string());
        } else if !in_bullets {
            header.push((*l).to_string());
        } else if !l.trim().is_empty() {
            bullets.push((*l).to_string());
        }
    }

    let keep_budget = cap.saturating_sub(header.len()).max(10);
    let split_idx = bullets.len().saturating_sub(keep_budget);
    let archived = &bullets[..split_idx];
    let kept = &bullets[split_idx..];

    let mut archived_rel = None;
    if !archived.is_empty() {
        let arch_path = root.join("archive").join(&valid_rel);
        if let Some(parent) = arch_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let prev_arch = fs::read_to_string(&arch_path).unwrap_or_default();
        let block = format!(
            "{}\n\n## Archived {}\n{}\n",
            prev_arch.trim_end(),
            Utc::now().format("%Y-%m-%d %H:%M UTC"),
            archived.join("\n")
        );
        fs::write(&arch_path, redact_secrets(block.trim_start()))
            .map_err(|e| format!("Failed to write archive: {e}"))?;
        archived_rel = Some(format!("archive/{valid_rel}"));
    }

    let mut next_body = header.join("\n");
    if !next_body.ends_with('\n') {
        next_body.push('\n');
    }
    if !kept.is_empty() {
        next_body.push_str(&kept.join("\n"));
        next_body.push('\n');
    }
    fs::write(&path, redact_secrets(&next_body))
        .map_err(|e| format!("Failed to write compacted file: {e}"))?;

    Ok(json!({
        "ok": true,
        "target": valid_rel,
        "compacted": true,
        "linesBefore": lines.len(),
        "linesAfter": next_body.lines().count(),
        "archivedCount": archived.len(),
        "archivePath": archived_rel,
    }))
}

/// Detect rules repeated across 2+ distinct leaf skill folders (candidates for `global/preferences.md`).
pub fn find_cross_domain_candidates(root: &Path) -> Result<Vec<Value>, String> {
    let skills_root = root.join("skills");
    if !skills_root.is_dir() {
        return Ok(Vec::new());
    }
    let mut rule_sources: BTreeMap<String, (String, BTreeSet<String>)> = BTreeMap::new();
    let Ok(cats) = fs::read_dir(&skills_root) else {
        return Ok(Vec::new());
    };
    for cat in cats.flatten() {
        if !cat.path().is_dir() {
            continue;
        }
        let cat_name = cat.file_name().to_string_lossy().to_string();
        let Ok(leaves) = fs::read_dir(cat.path()) else {
            continue;
        };
        for leaf in leaves.flatten() {
            if !leaf.path().is_dir() {
                continue;
            }
            let leaf_name = leaf.file_name().to_string_lossy().to_string();
            let folder = format!("skills/{cat_name}/{leaf_name}");
            for sf in ["SKILL.md", "lessons.md"] {
                if let Ok(body) = fs::read_to_string(leaf.path().join(sf)) {
                    for line in body.lines() {
                        let t = line.trim();
                        if !t.starts_with("- ") && !t.starts_with("* ") {
                            continue;
                        }
                        let key = normalize_rule_key(t);
                        if key.len() < 12 {
                            continue;
                        }
                        let entry = rule_sources
                            .entry(key)
                            .or_insert_with(|| (t.trim_start_matches(['-', '*', ' ']).to_string(), BTreeSet::new()));
                        entry.1.insert(folder.clone());
                    }
                }
            }
        }
    }
    let mut candidates = Vec::new();
    for (_, (text, sources)) in rule_sources {
        if sources.len() >= 2 {
            candidates.push(json!({
                "rule": text,
                "folders": sources.into_iter().collect::<Vec<_>>(),
            }));
        }
    }
    Ok(candidates)
}

pub fn index_overview(data_dir: &Path) -> Result<Value, String> {
    let root = ensure_layout(data_dir)?;
    let index_md = fs::read_to_string(root.join("INDEX.md")).unwrap_or_default();
    let entries = parse_index_entries(&index_md);
    let pending = list_pending(data_dir)?;
    let cross_domain = find_cross_domain_candidates(&root)?;
    Ok(json!({
        "ok": true,
        "memoryRoot": root.to_string_lossy(),
        "entryCount": entries.len(),
        "pendingCount": pending.len(),
        "crossDomainCandidates": cross_domain,
        "index": index_md,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_data_dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("zeto-skillmem-{tag}-{}", uuid::Uuid::new_v4().simple()))
    }

    #[test]
    fn rejects_single_level_skill_folders() {
        assert!(validate_skill_folder("web_creation").is_err());
        assert!(validate_skill_folder("skills/web_creation").is_err());
        assert!(validate_skill_folder("game_creation").is_err());
        assert_eq!(
            validate_skill_folder("web/cloudflare_d1_workers").unwrap(),
            "skills/web/cloudflare_d1_workers"
        );
        assert_eq!(
            validate_skill_folder("skills/android/audio_tts_stt").unwrap(),
            "skills/android/audio_tts_stt"
        );
    }

    #[test]
    fn chat_snapshot_edits_never_modify_global_files() {
        let dir = temp_data_dir("isolation");
        let root = ensure_layout(&dir).unwrap();
        // Untouched placeholder templates should be skipped from the prompt block.
        assert!(format_chat_snapshot_block(&dir, "chat-empty", "general chat", None).is_none());

        fs::write(root.join("global/preferences.md"), "- Concise answers.\n").unwrap();
        let orig_pref = fs::read_to_string(root.join("global/preferences.md")).unwrap();

        let _ = write_chat_snapshot_override(&dir, "chat-alpha", "preferences.md", "- Use tabs in this chat only.")
            .unwrap();
        let global_after = fs::read_to_string(root.join("global/preferences.md")).unwrap();
        assert_eq!(orig_pref, global_after);

        let block = format_chat_snapshot_block(&dir, "chat-alpha", "general chat", None).unwrap();
        assert!(block.contains("provenance: inherited_global"));
        assert!(block.contains("Concise answers."));
        assert!(block.contains("provenance: chat_override"));
        assert!(block.contains("Use tabs in this chat only."));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn index_routing_only_loads_matching_leaf_folders() {
        let dir = temp_data_dir("routing");
        promote_or_merge(
            &dir,
            "skills/android/audio_tts_stt/SKILL.md",
            &["Use SpeechRecognizer on Android for offline STT.".to_string()],
            &["android".to_string(), "tts".to_string(), "stt".to_string(), "audio".to_string()],
            "Android voice & TTS/STT",
            None,
            false,
            false,
        )
        .unwrap();
        promote_or_merge(
            &dir,
            "skills/animation_blender/pipeline_keyframes/SKILL.md",
            &["Keep keyframe interpolation bezier for smooth motion.".to_string()],
            &["blender".to_string(), "keyframes".to_string(), "animation".to_string()],
            "Blender animation pipeline",
            None,
            false,
            false,
        )
        .unwrap();
        promote_or_merge(
            &dir,
            "projects/aiko/context.md",
            &["Main backend runs on Cloudflare Workers D1.".to_string()],
            &["aiko".to_string()],
            "AIKO project context",
            None,
            false,
            false,
        )
        .unwrap();

        let block = format_chat_snapshot_block(
            &dir,
            "chat-android",
            "fix android tts audio latency",
            Some(r"D:\Projects\aiko"),
        )
        .unwrap();
        assert!(block.contains("skills/android/audio_tts_stt/SKILL.md"));
        assert!(block.contains("projects/aiko/context.md"));
        assert!(!block.contains("animation_blender/pipeline_keyframes"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn secrets_redaction_strips_keys_tokens_and_env_values() {
        let dir = temp_data_dir("redact");
        let raw = "OPENAI_API_KEY=sk-1234567890abcdefghijklmnop\nAuthorization: Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.abc.def\npassword=superSecret99!\nGOOGLE_KEY=AIzaSyDummySecretValue1234567890";
        let res = write_pending_reflection(
            &dir,
            "chat-sec",
            "skills/security_linux/bash_killercoda/lessons.md",
            raw,
            "Attempted login test",
        )
        .unwrap();
        let file_name = res.get("file").and_then(|v| v.as_str()).unwrap();
        let saved = fs::read_to_string(memory_root(&dir).join("pending").join(file_name)).unwrap();
        assert!(!saved.contains("sk-1234567890abcdefghijklmnop"));
        assert!(!saved.contains("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9"));
        assert!(!saved.contains("superSecret99!"));
        assert!(!saved.contains("AIzaSyDummySecretValue1234567890"));
        assert!(saved.contains("[REDACTED"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn promote_dedups_splits_compacts_and_detects_cross_domain() {
        let dir = temp_data_dir("ops");
        let pending = write_pending_reflection(
            &dir,
            "chat-1",
            "skills/web/cloudflare_d1_workers/lessons.md",
            "- Always run wrangler d1 migrations before deploy",
            "Migration lesson",
        )
        .unwrap();
        let pfile = pending.get("file").and_then(|v| v.as_str()).unwrap();

        let merged = promote_or_merge(
            &dir,
            "skills/web/cloudflare_d1_workers/lessons.md",
            &[
                "Keep replies concise and lightweight.".to_string(),
                "keep replies concise and lightweight.".to_string(),
            ],
            &["cloudflare".to_string(), "d1".to_string(), "workers".to_string()],
            "Cloudflare D1 Workers rules",
            Some(pfile),
            true,
            false,
        )
        .unwrap();
        assert_eq!(merged.get("addedCount").and_then(|v| v.as_u64()), Some(1));
        assert_eq!(merged.get("skippedDuplicates").and_then(|v| v.as_u64()), Some(1));
        assert!(list_pending(&dir).unwrap().is_empty());

        // Add same rule in a second skill folder to verify cross-domain detection
        promote_or_merge(
            &dir,
            "skills/security_linux/bash_killercoda/lessons.md",
            &["Keep replies concise and lightweight.".to_string()],
            &["linux".to_string(), "bash".to_string()],
            "Bash Killercoda lessons",
            None,
            false,
            false,
        )
        .unwrap();
        let cross = find_cross_domain_candidates(&memory_root(&dir)).unwrap();
        assert!(!cross.is_empty());

        // Split skill into two leaf folders
        let split = split_skill(
            &dir,
            "skills/web/cloudflare_d1_workers",
            "skills/web/cloudflare_workers",
            &["workers".to_string()],
            "Workers runtime",
            &["Keep handlers stateless.".to_string()],
            "skills/web/cloudflare_d1",
            &["d1".to_string(), "sqlite".to_string()],
            "D1 SQL migrations",
            &["Index foreign keys.".to_string()],
            true,
        )
        .unwrap();
        assert_eq!(split.get("ok").and_then(|v| v.as_bool()), Some(true));

        // Compact large file down to soft cap and archive older lines
        let many: Vec<String> = (1..=140).map(|i| format!("Lesson item number {i} for compaction test")).collect();
        promote_or_merge(
            &dir,
            "skills/web/cloudflare_d1/lessons.md",
            &many,
            &["d1".to_string()],
            "D1 lessons",
            None,
            false,
            false,
        )
        .unwrap();
        let comp = compact_memory_file(&dir, "skills/web/cloudflare_d1/lessons.md", 60).unwrap();
        assert_eq!(comp.get("compacted").and_then(|v| v.as_bool()), Some(true));
        assert!(comp.get("linesAfter").and_then(|v| v.as_u64()).unwrap() <= 62);
        assert!(memory_root(&dir).join("archive/skills/web/cloudflare_d1/lessons.md").is_file());

        let _ = fs::remove_dir_all(&dir);
    }
}
