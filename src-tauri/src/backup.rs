use crate::db::ZetoDb;
use serde_json::{json, Value};
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

fn write_json_entry<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    name: &str,
    value: &Value,
    opts: SimpleFileOptions,
) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    zip.start_file(name, opts).map_err(|e| e.to_string())?;
    zip.write_all(&bytes).map_err(|e| e.to_string())
}

fn add_dir_recursive<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    root: &Path,
    cur: &Path,
    prefix: &str,
    opts: SimpleFileOptions,
) -> Result<(), String> {
    if !cur.is_dir() {
        return Ok(());
    }
    let Ok(entries) = std::fs::read_dir(cur) else {
        return Ok(());
    };
    for ent in entries.flatten() {
        let p = ent.path();
        if p.is_dir() {
            add_dir_recursive(zip, root, &p, prefix, opts)?;
        } else if p.is_file() {
            let rel = p
                .strip_prefix(root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            if rel.is_empty() || rel.ends_with(".tmp") {
                continue;
            }
            let meta = std::fs::metadata(&p).ok();
            if meta.map(|m| m.len() > 4 * 1024 * 1024).unwrap_or(true) {
                continue;
            }
            let data = std::fs::read(&p).map_err(|e| e.to_string())?;
            zip.start_file(format!("{prefix}/{rel}"), opts)
                .map_err(|e| e.to_string())?;
            zip.write_all(&data).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Exports a portable, secret-free backup ZIP (excludes API keys, OAuth tokens, and credential vaults).
pub fn export_backup_zip(db: &ZetoDb) -> Result<Vec<u8>, String> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let manifest = json!({
            "format": "zeto-backup-v1",
            "createdAt": crate::db::now_local_stamp(),
            "excludesSecrets": true,
        });
        write_json_entry(&mut zip, "manifest.json", &manifest, opts)?;
        write_json_entry(&mut zip, "data/chats.json", &json!(db.list_chats().unwrap_or_default()), opts)?;
        write_json_entry(&mut zip, "data/groupies.json", &json!(db.list_groupies().unwrap_or_default()), opts)?;
        write_json_entry(&mut zip, "data/goals.json", &json!(db.list_goals().unwrap_or_default()), opts)?;
        write_json_entry(&mut zip, "data/plans.json", &json!(db.list_plans().unwrap_or_default()), opts)?;
        write_json_entry(&mut zip, "data/tasks.json", &json!(db.list_tasks().unwrap_or_default()), opts)?;
        write_json_entry(&mut zip, "data/automations.json", &json!(db.list_automations().unwrap_or_default()), opts)?;
        write_json_entry(&mut zip, "data/workflows.json", &json!(crate::workflows::list_workflows(db)), opts)?;
        write_json_entry(&mut zip, "data/hooks.json", &json!(crate::hooks::list_saved_hooks(db)), opts)?;
        write_json_entry(&mut zip, "data/assistant.json", &db.get_assistant().unwrap_or_else(|_| json!({})), opts)?;
        let mem_dir = db.data_dir.join("memory");
        add_dir_recursive(&mut zip, &mem_dir, &mem_dir, "memory", opts)?;
        let skills_dir = db.data_dir.join("skills");
        add_dir_recursive(&mut zip, &skills_dir, &skills_dir, "skills", opts)?;
        zip.finish().map_err(|e| e.to_string())?;
    }
    Ok(buf.into_inner())
}

fn is_safe_rel_path(rel: &str) -> bool {
    let p = Path::new(rel);
    !p.is_absolute()
        && p.components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

pub fn import_backup_zip(db: &ZetoDb, bytes: &[u8]) -> Result<Value, String> {
    const MAX_ENTRY_BYTES: u64 = 16 * 1024 * 1024;
    const MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Invalid backup zip: {e}"))?;
    let mut restored_items = 0usize;
    let mut restored_files = 0usize;
    let mut skipped_errors: Vec<String> = Vec::new();
    let mut total_bytes: u64 = 0;

    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        if !is_safe_rel_path(&name) {
            return Err(format!("Unsafe archive path rejected: {name}"));
        }
        let mut content = Vec::new();
        entry
            .take(MAX_ENTRY_BYTES + 1)
            .read_to_end(&mut content)
            .map_err(|e| e.to_string())?;
        if content.len() as u64 > MAX_ENTRY_BYTES {
            return Err(format!("Archive entry exceeds size limit (16 MB): {name}"));
        }
        total_bytes = total_bytes.saturating_add(content.len() as u64);
        if total_bytes > MAX_TOTAL_BYTES {
            return Err("Archive total uncompressed size exceeds 128 MB limit.".to_string());
        }
        if name.starts_with("memory/") || name.starts_with("skills/") {
            if name.ends_with(".md") || name.ends_with(".json") || name.ends_with(".txt") {
                if name.starts_with("skills/") || name.starts_with("memory/skills/") {
                    let text = String::from_utf8_lossy(&content);
                    let guard = crate::skill_guard::scan_skill(&name, &text);
                    if guard.get("safe").and_then(|v| v.as_bool()) == Some(false) {
                        skipped_errors.push(format!("Blocked unsafe skill file: {name}"));
                        continue;
                    }
                }
                let dest = db.data_dir.join(&name);
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                std::fs::write(&dest, &content).map_err(|e| e.to_string())?;
                restored_files += 1;
            } else {
                skipped_errors.push(format!("Skipped disallowed file extension: {name}"));
            }
            continue;
        }
        if name.starts_with("data/") && name.ends_with(".json") {
            let val: Value = serde_json::from_slice(&content).map_err(|e| format!("Invalid JSON in {name}: {e}"))?;
            match name.as_str() {
                "data/assistant.json" => {
                    if val.is_object() {
                        match db.save_assistant(&val) {
                            Ok(_) => restored_items += 1,
                            Err(e) => skipped_errors.push(format!("assistant: {e}")),
                        }
                    }
                }
                "data/chats.json" => {
                    for it in val.as_array().into_iter().flatten() {
                        match db.upsert_chat(it) {
                            Ok(_) => restored_items += 1,
                            Err(e) => skipped_errors.push(format!("chat: {e}")),
                        }
                    }
                }
                "data/groupies.json" => {
                    for it in val.as_array().into_iter().flatten() {
                        match db.upsert_groupie(it) {
                            Ok(_) => restored_items += 1,
                            Err(e) => skipped_errors.push(format!("groupie: {e}")),
                        }
                    }
                }
                "data/goals.json" => {
                    for it in val.as_array().into_iter().flatten() {
                        match db.upsert_goal(it) {
                            Ok(_) => restored_items += 1,
                            Err(e) => skipped_errors.push(format!("goal: {e}")),
                        }
                    }
                }
                "data/plans.json" => {
                    for it in val.as_array().into_iter().flatten() {
                        match db.upsert_plan(it) {
                            Ok(_) => restored_items += 1,
                            Err(e) => skipped_errors.push(format!("plan: {e}")),
                        }
                    }
                }
                "data/tasks.json" => {
                    for it in val.as_array().into_iter().flatten() {
                        match db.upsert_task(it) {
                            Ok(_) => restored_items += 1,
                            Err(e) => skipped_errors.push(format!("task: {e}")),
                        }
                    }
                }
                "data/automations.json" => {
                    for it in val.as_array().into_iter().flatten() {
                        match db.upsert_automation(it) {
                            Ok(_) => restored_items += 1,
                            Err(e) => skipped_errors.push(format!("automation: {e}")),
                        }
                    }
                }
                "data/workflows.json" => {
                    for it in val.as_array().into_iter().flatten() {
                        let existing_id = it.get("id").and_then(|v| v.as_str());
                        match crate::workflows::upsert_workflow(db, it, existing_id) {
                            Ok(_) => restored_items += 1,
                            Err(e) => skipped_errors.push(format!("workflow: {e}")),
                        }
                    }
                }
                "data/hooks.json" => {
                    if let Some(arr) = val.as_array() {
                        let mut parsed: Vec<crate::hooks::LifecycleHook> = Vec::new();
                        for it in arr {
                            match serde_json::from_value::<crate::hooks::LifecycleHook>(it.clone()) {
                                Ok(mut h) => {
                                    // Never silently activate executable hooks from an imported archive.
                                    h.enabled = false;
                                    parsed.push(h);
                                }
                                Err(e) => skipped_errors.push(format!("hook: {e}")),
                            }
                        }
                        match crate::hooks::save_hooks(db, &parsed) {
                            Ok(_) => restored_items += parsed.len(),
                            Err(e) => skipped_errors.push(format!("hooks: {e}")),
                        }
                    }
                }
                _ => {}
            }
        }
    }
    Ok(json!({
        "ok": skipped_errors.is_empty(),
        "restoredItems": restored_items,
        "restoredFiles": restored_files,
        "errors": skipped_errors,
    }))
}
