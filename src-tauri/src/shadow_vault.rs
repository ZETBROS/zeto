#[path = "shadow_vault_fs.rs"]
mod fs_ops;

use crate::db::{now_local_stamp, ZetoDb};
use crate::shadow_diff::{build_binary_diff_lines, build_myers_diff_lines, format_bytes_short};
use fs_ops::{
    atomic_write_file, blob_path, file_mtime_ms, get_blob, has_ignored_dir_segment,
    is_path_within_ws, map_key_for, put_blob, remove_file_clearing_readonly,
    walk_workspace_manifest, MAX_BLOB_BYTES,
};
pub use fs_ops::{normalize_path_lexical, relative_display_path};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

const VAULT_META_PREFIX: &str = "shadow_vault_v1::";
const MAX_CHECKPOINTS: usize = 40;

fn vault_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileRef {
    pub sha256: String,
    pub size: u64,
    #[serde(default)]
    pub mtime_ms: i64,
    #[serde(default)]
    pub is_binary: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CheckpointRecord {
    pub id: String,
    pub label: String,
    pub trigger: String,
    pub created_at: String,
    pub created_at_ms: i64,
    pub files_changed: usize,
    pub added: i64,
    pub removed: i64,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub skipped_paths: BTreeSet<String>,
    pub manifest: BTreeMap<String, FileRef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct WorkspaceVault {
    #[serde(default)]
    initialized: bool,
    #[serde(default)]
    baseline: BTreeMap<String, Option<FileRef>>,
    #[serde(default)]
    display_paths: BTreeMap<String, String>,
    #[serde(default)]
    head: BTreeMap<String, FileRef>,
    #[serde(default)]
    checkpoints: Vec<CheckpointRecord>,
}

fn ws_kv_key(workspace_path: &str) -> String {
    let norm = normalize_path_lexical(workspace_path);
    format!("{VAULT_META_PREFIX}{}", if cfg!(windows) { norm.to_lowercase() } else { norm })
}

fn load_vault(db: &ZetoDb, workspace_path: &str) -> WorkspaceVault {
    db.get_kv(&ws_kv_key(workspace_path))
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

fn save_vault(db: &ZetoDb, workspace_path: &str, vault: &WorkspaceVault) -> Result<(), String> {
    let val = serde_json::to_value(vault).map_err(|e| e.to_string())?;
    db.set_kv(&ws_kv_key(workspace_path), &val)
}

fn push_checkpoint(vault: &mut WorkspaceVault, ckpt: CheckpointRecord) {
    vault.checkpoints.push(ckpt);
    if vault.checkpoints.len() > MAX_CHECKPOINTS {
        let drop_n = vault.checkpoints.len() - MAX_CHECKPOINTS;
        vault.checkpoints.drain(0..drop_n);
    }
}

fn manifest_delta_counts(
    db: &ZetoDb,
    old_m: &BTreeMap<String, FileRef>,
    new_m: &BTreeMap<String, FileRef>,
) -> (usize, i64, i64) {
    let mut keys: BTreeSet<&String> = BTreeSet::new();
    keys.extend(old_m.keys());
    keys.extend(new_m.keys());
    let mut files = 0usize;
    let mut total_add = 0i64;
    let mut total_rem = 0i64;
    for k in keys {
        let o = old_m.get(k);
        let n = new_m.get(k);
        if o.map(|x| &x.sha256) == n.map(|x| &x.sha256) { continue; }
        let is_bin = o.map(|x| x.is_binary).unwrap_or(false) || n.map(|x| x.is_binary).unwrap_or(false);
        if is_bin { files += 1; continue; }
        let old_b = match o { Some(x) => match get_blob(db, &x.sha256) { Some(b) => Some(b), None => { files += 1; continue; } }, None => None };
        let new_b = match n { Some(x) => match get_blob(db, &x.sha256) { Some(b) => Some(b), None => { files += 1; continue; } }, None => None };
        let (Ok(old_s), Ok(new_s)) = (
            old_b.as_deref().map(std::str::from_utf8).transpose(),
            new_b.as_deref().map(std::str::from_utf8).transpose(),
        ) else {
            files += 1;
            continue;
        };
        if let (Some(a), Some(b)) = (old_s, new_s) {
            if a.lines().eq(b.lines()) { continue; }
        }
        files += 1;
        let (a, r, _) = build_myers_diff_lines(old_s, new_s);
        total_add += a;
        total_rem += r;
    }
    (files, total_add, total_rem)
}

fn build_diff_item(
    db: &ZetoDb,
    idx: usize,
    rel_path: &str,
    old_ref: Option<&FileRef>,
    new_ref: Option<&FileRef>,
) -> Option<Value> {
    if old_ref.map(|x| &x.sha256) == new_ref.map(|x| &x.sha256) { return None; }
    let status = match (old_ref, new_ref) { (None, Some(_)) => "added", (Some(_), None) => "deleted", _ => "modified" };
    let is_bin = old_ref.map(|x| x.is_binary).unwrap_or(false) || new_ref.map(|x| x.is_binary).unwrap_or(false);
    if is_bin {
        let lines = build_binary_diff_lines(old_ref.map(|x| x.size), new_ref.map(|x| x.size));
        return Some(json!({ "id": format!("vault-{idx}-{status}-{rel_path}"), "path": rel_path, "status": status, "source": "tracked", "isBinary": true, "staged": false, "added": 0, "removed": 0, "lines": lines }));
    }
    let old_b = match old_ref {
        Some(x) => match get_blob(db, &x.sha256) {
            Some(b) => Some(b),
            None => return Some(json!({ "id": format!("vault-miss-{idx}-{rel_path}"), "path": rel_path, "status": status, "source": "tracked", "staged": false, "added": 0, "removed": 0, "lines": [{ "kind": "gap", "text": "Original snapshot blob is unavailable." }] })),
        },
        None => None,
    };
    let new_b = match new_ref {
        Some(x) => match get_blob(db, &x.sha256) {
            Some(b) => Some(b),
            None => return Some(json!({ "id": format!("vault-miss-{idx}-{rel_path}"), "path": rel_path, "status": status, "source": "tracked", "staged": false, "added": 0, "removed": 0, "lines": [{ "kind": "gap", "text": "Current snapshot blob is unavailable." }] })),
        },
        None => None,
    };
    let (Ok(old_s), Ok(new_s)) = (
        old_b.as_deref().map(std::str::from_utf8).transpose(),
        new_b.as_deref().map(std::str::from_utf8).transpose(),
    ) else {
        let lines = build_binary_diff_lines(old_ref.map(|x| x.size), new_ref.map(|x| x.size));
        return Some(json!({ "id": format!("vault-{idx}-{status}-{rel_path}"), "path": rel_path, "status": status, "source": "tracked", "isBinary": true, "staged": false, "added": 0, "removed": 0, "lines": lines }));
    };
    if let (Some(a), Some(b)) = (old_s, new_s) {
        if a.lines().eq(b.lines()) { return None; }
    }
    let (added, removed, lines) = build_myers_diff_lines(old_s, new_s);
    let sig = new_ref.map(|r| &r.sha256[..8.min(r.sha256.len())]).unwrap_or("del");
    Some(json!({ "id": format!("vault-{status}-{sig}-{rel_path}"), "path": rel_path, "status": status, "source": "tracked", "isBinary": false, "staged": false, "added": added, "removed": removed, "lines": lines }))
}

pub fn ensure_initialized(db: &ZetoDb, workspace_path: &str) {
    let ws = workspace_path.trim();
    if ws.is_empty() || !Path::new(ws).is_dir() { return; }
    let _guard = vault_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut vault = load_vault(db, ws);
    if vault.initialized { return; }
    let walked = walk_workspace_manifest(db, Path::new(ws), &vault.head);
    vault.head = walked.manifest;
    vault.display_paths.extend(walked.display_paths);
    vault.initialized = true;
    let _ = save_vault(db, ws, &vault);
}

pub fn record_direct_edit(
    db: &ZetoDb,
    workspace_path: &str,
    file_path: &Path,
    old_bytes: Option<&[u8]>,
    new_bytes: Option<&[u8]>,
) {
    let ws = workspace_path.trim();
    if ws.is_empty() { return; }
    let rel = relative_display_path(ws, file_path);
    if rel.is_empty() || has_ignored_dir_segment(&rel) { return; }
    let mkey = map_key_for(&rel);
    let _guard = vault_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut vault = load_vault(db, ws);

    match new_bytes {
        None => {
            vault.head.remove(&mkey);
            vault.baseline.remove(&mkey);
        }
        Some(nb) if nb.len() > MAX_BLOB_BYTES => {
            vault.head.remove(&mkey);
            vault.baseline.remove(&mkey);
        }
        Some(nb) => {
            let Ok(mut new_ref) = put_blob(db, nb) else { return };
            if let Ok(meta) = fs::metadata(file_path) { new_ref.mtime_ms = file_mtime_ms(&meta); }
            if !vault.baseline.contains_key(&mkey) {
                let base_ref = match old_bytes {
                    Some(ob) if ob.len() <= MAX_BLOB_BYTES => match put_blob(db, ob) { Ok(r) => Some(r), Err(_) => return },
                    Some(_) => {
                        vault.head.remove(&mkey);
                        let _ = save_vault(db, ws, &vault);
                        return;
                    }
                    None => None,
                };
                vault.baseline.insert(mkey.clone(), base_ref);
            }
            vault.display_paths.insert(mkey.clone(), rel);
            if vault.baseline.get(&mkey).and_then(|o| o.as_ref()).map(|f| &f.sha256) == Some(&new_ref.sha256) {
                vault.baseline.remove(&mkey);
            }
            vault.head.insert(mkey, new_ref);
        }
    }
    let _ = save_vault(db, ws, &vault);
}

pub fn capture_workspace_snapshot(db: &ZetoDb, workspace_path: &str, trigger: &str, label: &str) -> Option<Value> {
    let ws = workspace_path.trim();
    if ws.is_empty() || !Path::new(ws).is_dir() { return None; }
    let _guard = vault_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut vault = load_vault(db, ws);
    let prev_head = vault.head.clone();
    let walked = walk_workspace_manifest(db, Path::new(ws), &prev_head);
    let new_head = walked.manifest;
    let (files_changed, added, removed) = if vault.initialized { manifest_delta_counts(db, &prev_head, &new_head) } else { (0, 0, 0) };

    if vault.initialized {
        let mut all_keys: BTreeSet<&String> = BTreeSet::new();
        all_keys.extend(prev_head.keys());
        all_keys.extend(new_head.keys());
        for k in all_keys {
            if walked.truncated && !new_head.contains_key(k) { continue; }
            if walked.skipped_paths.contains(k) { continue; }
            let old_f = prev_head.get(k);
            let new_f = new_head.get(k);
            if old_f.map(|x| &x.sha256) == new_f.map(|x| &x.sha256) { continue; }
            match new_f {
                None => { vault.baseline.remove(k); }
                Some(nf) => {
                    vault.baseline.entry(k.clone()).or_insert_with(|| old_f.cloned());
                    if vault.baseline.get(k).and_then(|o| o.as_ref()).map(|x| &x.sha256) == Some(&nf.sha256) {
                        vault.baseline.remove(k);
                    }
                }
            }
        }
    }

    vault.display_paths.extend(walked.display_paths);
    vault.head = new_head.clone();
    let was_init = vault.initialized;
    vault.initialized = true;

    let mut created_summary = None;
    if trigger == "manual" || trigger == "rollback" || (was_init && files_changed > 0) {
        let id = format!("ckpt-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
        let clean_label: String = label.trim().chars().take(80).collect();
        let rec = CheckpointRecord {
            id: id.clone(),
            label: if clean_label.is_empty() { format!("{trigger} snapshot") } else { clean_label },
            trigger: trigger.to_string(),
            created_at: now_local_stamp(),
            created_at_ms: chrono::Utc::now().timestamp_millis(),
            files_changed,
            added,
            removed,
            truncated: walked.truncated,
            skipped_paths: walked.skipped_paths,
            manifest: new_head,
        };
        created_summary = Some(json!({
            "id": rec.id, "label": rec.label, "trigger": rec.trigger,
            "createdAt": rec.created_at, "createdAtMs": rec.created_at_ms,
            "filesChanged": rec.files_changed, "added": rec.added, "removed": rec.removed,
        }));
        push_checkpoint(&mut vault, rec);
    }
    let _ = save_vault(db, ws, &vault);
    created_summary
}

pub fn get_active_diffs(db: &ZetoDb, workspace_path: &str) -> (Vec<Value>, i64, i64) {
    let ws = workspace_path.trim();
    if ws.is_empty() { return (Vec::new(), 0, 0); }
    let _guard = vault_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut vault = load_vault(db, ws);
    if vault.baseline.is_empty() { return (Vec::new(), 0, 0); }
    let ws_root = Path::new(ws);
    let mut changed_meta = false;
    let keys: Vec<String> = vault.baseline.keys().cloned().collect();
    let mut out = Vec::new();
    let mut total_add = 0i64;
    let mut total_rem = 0i64;

    for (idx, mkey) in keys.iter().enumerate() {
        let rel = vault.display_paths.get(mkey).cloned().unwrap_or_else(|| mkey.clone());
        let fp = Path::new(&rel);
        let abs = if fp.is_absolute() { fp.to_path_buf() } else { ws_root.join(fp) };
        if !abs.exists() {
            vault.baseline.remove(mkey);
            vault.head.remove(mkey);
            changed_meta = true;
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&abs) else {
            out.push(json!({ "id": format!("vault-unavail-{idx}-{rel}"), "path": rel, "status": "modified", "source": "tracked", "staged": false, "added": 0, "removed": 0, "lines": [{ "kind": "gap", "text": "File cannot be read right now." }] }));
            continue;
        };
        if !meta.is_file() || meta.len() as usize > MAX_BLOB_BYTES {
            out.push(json!({ "id": format!("vault-large-{idx}-{rel}"), "path": rel, "status": "modified", "source": "tracked", "staged": false, "added": 0, "removed": 0, "lines": [{ "kind": "gap", "text": format!("File exceeds 5 MB limit or is not a regular file ({})", format_bytes_short(meta.len())) }] }));
            continue;
        }
        let mtime = file_mtime_ms(&meta);
        let cur_ref = match vault.head.get(mkey) {
            Some(h) if h.size == meta.len() && h.mtime_ms == mtime && blob_path(db, &h.sha256).exists() => Some(h.clone()),
            _ => match fs::read(&abs).ok().and_then(|b| put_blob(db, &b).ok()) {
                Some(mut r) => {
                    r.mtime_ms = mtime;
                    vault.head.insert(mkey.clone(), r.clone());
                    changed_meta = true;
                    Some(r)
                }
                None => None,
            },
        };
        let base_ref = vault.baseline.get(mkey).and_then(|o| o.as_ref());
        if let Some(item) = build_diff_item(db, idx, &rel, base_ref, cur_ref.as_ref()) {
            total_add += item["added"].as_i64().unwrap_or(0);
            total_rem += item["removed"].as_i64().unwrap_or(0);
            out.push(item);
        } else {
            // Identical content (including CRLF / trailing-newline-only match): prune baseline cleanly.
            vault.baseline.remove(mkey);
            changed_meta = true;
        }
    }
    if changed_meta { let _ = save_vault(db, ws, &vault); }
    (out, total_add, total_rem)
}

pub fn list_checkpoints(db: &ZetoDb, workspace_path: &str) -> Value {
    let _guard = vault_lock().lock().unwrap_or_else(|e| e.into_inner());
    let vault = load_vault(db, workspace_path);
    let items: Vec<Value> = vault.checkpoints.iter().rev().map(|c| {
        json!({
            "id": c.id, "label": c.label, "trigger": c.trigger,
            "createdAt": c.created_at, "createdAtMs": c.created_at_ms,
            "filesChanged": c.files_changed, "added": c.added, "removed": c.removed,
            "fileCount": c.manifest.len(), "truncated": c.truncated,
        })
    }).collect();
    json!({ "ok": true, "engine": "zeto-shadow-vault", "workspacePath": workspace_path, "checkpoints": items })
}

pub fn diff_checkpoint_vs_current(db: &ZetoDb, workspace_path: &str, ckpt_id: &str) -> Result<Value, String> {
    let ws = workspace_path.trim();
    let ws_root = Path::new(ws);
    if !ws_root.is_dir() { return Err(format!("Workspace directory not found: {ws}")); }
    let _guard = vault_lock().lock().unwrap_or_else(|e| e.into_inner());
    let vault = load_vault(db, ws);
    let ckpt = vault.checkpoints.iter().find(|c| c.id == ckpt_id).ok_or_else(|| format!("Checkpoint '{ckpt_id}' not found."))?;
    let walked = walk_workspace_manifest(db, ws_root, &vault.head);
    let mut keys: BTreeSet<&String> = BTreeSet::new();
    keys.extend(ckpt.manifest.keys());
    keys.extend(walked.manifest.keys());
    let mut files = Vec::new();
    let mut total_add = 0i64;
    let mut total_rem = 0i64;
    for (idx, k) in keys.into_iter().enumerate() {
        if ckpt.skipped_paths.contains(k) || walked.skipped_paths.contains(k) { continue; }
        let rel = walked.display_paths.get(k).or_else(|| vault.display_paths.get(k)).cloned().unwrap_or_else(|| k.clone());
        if let Some(item) = build_diff_item(db, idx, &rel, ckpt.manifest.get(k), walked.manifest.get(k)) {
            total_add += item["added"].as_i64().unwrap_or(0);
            total_rem += item["removed"].as_i64().unwrap_or(0);
            files.push(item);
        }
    }
    Ok(json!({ "ok": true, "checkpointId": ckpt_id, "label": ckpt.label, "files": files, "totals": { "files": files.len(), "added": total_add, "removed": total_rem } }))
}

pub fn restore_checkpoint(db: &ZetoDb, workspace_path: &str, ckpt_id: &str, dry_run: bool) -> Result<Value, String> {
    let ws = workspace_path.trim();
    let ws_root = Path::new(ws);
    if !ws_root.is_dir() { return Err(format!("Workspace directory not found: {ws}")); }
    let _guard = vault_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut vault = load_vault(db, ws);
    let ckpt = vault.checkpoints.iter().find(|c| c.id == ckpt_id).cloned().ok_or_else(|| format!("Checkpoint '{ckpt_id}' not found."))?;
    let walked = walk_workspace_manifest(db, ws_root, &vault.head);
    vault.display_paths.extend(walked.display_paths);

    let mut to_restore = Vec::new();
    let mut to_delete = Vec::new();
    for (k, fref) in &ckpt.manifest {
        if walked.manifest.get(k).map(|x| &x.sha256) != Some(&fref.sha256) {
            let rel = vault.display_paths.get(k).cloned().unwrap_or_else(|| k.clone());
            to_restore.push((k.clone(), rel, fref.clone()));
        }
    }
    // Never auto-delete files that may have been omitted due to scan truncation or >5MB/unreadable skip.
    if !ckpt.truncated {
        for k in walked.manifest.keys() {
            if !ckpt.manifest.contains_key(k) && !ckpt.skipped_paths.contains(k) {
                let rel = vault.display_paths.get(k).cloned().unwrap_or_else(|| k.clone());
                to_delete.push((k.clone(), rel));
            }
        }
    }
    if dry_run {
        return Ok(json!({
            "ok": true, "dryRun": true, "checkpointId": ckpt_id, "label": ckpt.label,
            "restoreCount": to_restore.len(), "deleteCount": to_delete.len(),
            "restoreFiles": to_restore.iter().map(|(_, r, _)| r).collect::<Vec<_>>(),
            "deleteFiles": to_delete.iter().map(|(_, r)| r).collect::<Vec<_>>(),
        }));
    }

    // Verify all blobs and workspace containment BEFORE mutating any file.
    let mut restore_payloads = Vec::with_capacity(to_restore.len());
    for (k, rel, fref) in &to_restore {
        let target = ws_root.join(rel);
        if !is_path_within_ws(ws_root, &target) { return Err(format!("Blocked unsafe restore path: {rel}")); }
        let bytes = get_blob(db, &fref.sha256).ok_or_else(|| format!("Missing snapshot blob for '{rel}'"))?;
        restore_payloads.push((k.clone(), rel.clone(), target, bytes));
    }

    // Persist the `"Before rollback"` safety checkpoint BEFORE mutating disk so partial failures are recoverable.
    let (fc, add, rem) = manifest_delta_counts(db, &vault.head, &walked.manifest);
    push_checkpoint(&mut vault, CheckpointRecord {
        id: format!("ckpt-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]),
        label: format!("Before rollback to {}", ckpt.label),
        trigger: "rollback".to_string(),
        created_at: now_local_stamp(),
        created_at_ms: chrono::Utc::now().timestamp_millis(),
        files_changed: fc, added: add, removed: rem,
        truncated: walked.truncated, skipped_paths: walked.skipped_paths,
        manifest: walked.manifest,
    });
    save_vault(db, ws, &vault)?;

    for (k, rel, target, bytes) in &restore_payloads {
        atomic_write_file(target, bytes, rel)?;
        vault.baseline.remove(k);
    }
    let mut actual_deleted = 0usize;
    for (k, rel) in &to_delete {
        let target = ws_root.join(rel);
        if is_path_within_ws(ws_root, &target) && remove_file_clearing_readonly(&target)? {
            actual_deleted += 1;
        }
        vault.baseline.remove(k);
    }
    vault.head = ckpt.manifest;
    save_vault(db, ws, &vault)?;
    Ok(json!({ "ok": true, "checkpointId": ckpt_id, "label": ckpt.label, "restoredCount": restore_payloads.len(), "deletedCount": actual_deleted }))
}

pub fn restore_single_file(db: &ZetoDb, workspace_path: &str, raw_file_path: &str, ckpt_id: Option<&str>) -> Result<Value, String> {
    let ws = workspace_path.trim();
    let ws_root = Path::new(ws);
    if !ws_root.is_dir() { return Err(format!("Workspace directory not found: {ws}")); }
    let rel = relative_display_path(ws, Path::new(raw_file_path));
    let mkey = map_key_for(&rel);
    let target = { let p = Path::new(&rel); if p.is_absolute() { p.to_path_buf() } else { ws_root.join(p) } };
    if !is_path_within_ws(ws_root, &target) { return Err(format!("Blocked unsafe restore path: {rel}")); }

    let _guard = vault_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut vault = load_vault(db, ws);
    let walked = walk_workspace_manifest(db, ws_root, &vault.head);
    vault.display_paths.extend(walked.display_paths);

    let explicit_ckpt = ckpt_id.filter(|s| !s.trim().is_empty());
    let target_ref: Option<FileRef> = if let Some(cid) = explicit_ckpt {
        let ckpt = vault.checkpoints.iter().find(|c| c.id == cid).ok_or_else(|| format!("Checkpoint '{cid}' not found."))?;
        let found = ckpt.manifest.get(&mkey).cloned();
        if found.is_none() && (ckpt.truncated || ckpt.skipped_paths.contains(&mkey)) {
            return Err(format!("Cannot safely infer deletion for '{rel}': checkpoint was truncated or skipped this file."));
        }
        found
    } else if let Some(base_opt) = vault.baseline.get(&mkey) {
        base_opt.clone()
    } else {
        return Err(format!("No saved baseline found for '{rel}'."));
    };

    let bytes_opt = match &target_ref {
        Some(fref) => Some(get_blob(db, &fref.sha256).ok_or_else(|| format!("Missing snapshot blob for '{rel}'"))?),
        None => None,
    };

    // Persist safety checkpoint BEFORE mutating disk.
    push_checkpoint(&mut vault, CheckpointRecord {
        id: format!("ckpt-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]),
        label: format!("Before revert {rel}"),
        trigger: "rollback".to_string(),
        created_at: now_local_stamp(),
        created_at_ms: chrono::Utc::now().timestamp_millis(),
        files_changed: 1, added: 0, removed: 0,
        truncated: walked.truncated, skipped_paths: walked.skipped_paths,
        manifest: walked.manifest,
    });
    save_vault(db, ws, &vault)?;

    let action = match (target_ref, bytes_opt) {
        (None, _) => {
            remove_file_clearing_readonly(&target)?;
            vault.head.remove(&mkey);
            vault.baseline.remove(&mkey);
            "deleted_added_file"
        }
        (Some(mut fref), Some(bytes)) => {
            atomic_write_file(&target, &bytes, &rel)?;
            if let Ok(meta) = fs::metadata(&target) { fref.mtime_ms = file_mtime_ms(&meta); }
            let matches_base = vault.baseline.get(&mkey).and_then(|o| o.as_ref()).map(|b| &b.sha256) == Some(&fref.sha256);
            if explicit_ckpt.is_none() || matches_base {
                vault.baseline.remove(&mkey);
            }
            vault.head.insert(mkey, fref);
            "restored"
        }
        _ => unreachable!(),
    };
    save_vault(db, ws, &vault)?;
    Ok(json!({ "ok": true, "path": rel, "action": action }))
}

pub fn clear_vault_baseline(db: &ZetoDb, workspace_path: &str) -> Result<(), String> {
    let _guard = vault_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut vault = load_vault(db, workspace_path);
    vault.baseline.clear();
    save_vault(db, workspace_path, &vault)
}

pub async fn ensure_turn_vault(db: &ZetoDb, ws: &Option<String>, is_agent_chat: bool) {
    if is_agent_chat { return; }
    let Some(ws_str) = ws.as_deref().map(str::trim).filter(|s| !s.is_empty()) else { return };
    if crate::edit_diffs::has_git_dir(Path::new(ws_str)) { return; }
    let (db_c, ws_c) = (db.clone(), ws_str.to_string());
    let _ = tokio::task::spawn_blocking(move || ensure_initialized(&db_c, &ws_c)).await;
}

pub async fn finish_turn_vault(db: &ZetoDb, ws: &Option<String>, label: &str, is_agent_chat: bool) {
    if is_agent_chat { return; }
    let Some(ws_str) = ws.as_deref().map(str::trim).filter(|s| !s.is_empty()) else { return };
    if crate::edit_diffs::has_git_dir(Path::new(ws_str)) { return; }
    let (db_c, ws_c) = (db.clone(), ws_str.to_string());
    let lbl: String = label.chars().take(72).collect();
    let _ = tokio::task::spawn_blocking(move || { capture_workspace_snapshot(&db_c, &ws_c, "turn", &lbl); }).await;
}

pub fn get_vault_stats(db: &ZetoDb, workspace_path: &str) -> Value {
    let _guard = vault_lock().lock().unwrap_or_else(|e| e.into_inner());
    let vault = load_vault(db, workspace_path);
    let mut unique_hashes: BTreeSet<String> = BTreeSet::new();
    let mut logical_bytes: u64 = 0;
    let mut add_ref = |f: &FileRef| {
        if blob_path(db, &f.sha256).exists() {
            unique_hashes.insert(f.sha256.clone());
            logical_bytes += f.size;
        }
    };
    for f in vault.head.values() { add_ref(f); }
    for b in vault.baseline.values().flatten() { add_ref(b); }
    for c in &vault.checkpoints { for f in c.manifest.values() { add_ref(f); } }
    let stored_bytes: u64 = unique_hashes.iter().filter_map(|h| fs::metadata(blob_path(db, h)).ok().map(|m| m.len())).sum();
    let saved_pct = if logical_bytes > 0 { ((1.0 - (stored_bytes as f64 / logical_bytes as f64)) * 100.0).max(0.0).round() } else { 0.0 };
    json!({
        "ok": true, "engine": "zeto-shadow-vault", "workspacePath": workspace_path,
        "checkpoints": vault.checkpoints.len(),
        "latestCheckpointId": vault.checkpoints.last().map(|c| c.id.as_str()),
        "trackedFiles": vault.baseline.len(), "uniqueBlobs": unique_hashes.len(),
        "logicalBytes": logical_bytes, "storedBytes": stored_bytes, "dedupSavedPct": saved_pct,
    })
}

#[cfg(test)]
#[path = "shadow_vault_tests.rs"]
mod tests;
