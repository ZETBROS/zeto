use crate::db::ZetoDb;
use crate::shadow_vault::FileRef;
use sha2::{Digest, Sha256};
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const MAX_BLOB_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_SCAN_FILES: usize = 4_000;

const IGNORED_DIRS: &[&str] = &[
    ".git", "node_modules", "target", "dist", "build", "__pycache__",
    ".venv", "venv", ".next", ".nuxt", ".cache", ".cargo", "vendor",
    ".idea", ".vscode", "coverage", ".pytest_cache", ".mypy_cache",
];

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub fn normalize_path_lexical(raw: &str) -> String {
    let trimmed = raw.trim();
    let (is_unc, body) = if let Some(rest) = trimmed.strip_prefix(r"\\?\UNC\") {
        (true, rest.replace('\\', "/"))
    } else if let Some(rest) = trimmed.strip_prefix(r"\\?\") {
        (false, rest.replace('\\', "/"))
    } else {
        let slashed = trimmed.replace('\\', "/");
        if let Some(rest) = slashed.strip_prefix("//") { (true, rest.to_string()) } else { (false, slashed) }
    };
    let has_leading_slash = !is_unc && body.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in body.split('/') {
        if seg.is_empty() || seg == "." { continue; }
        if seg == ".." {
            if let Some(last) = parts.last() {
                let is_drive = last.len() == 2 && last.as_bytes()[1] == b':';
                if !is_drive && *last != ".." { parts.pop(); continue; }
            }
            if !has_leading_slash && !is_unc { parts.push(".."); }
            continue;
        }
        parts.push(seg);
    }
    let joined = parts.join("/");
    if is_unc { format!("//{joined}") } else if has_leading_slash { format!("/{joined}") } else { joined }
}

pub fn component_eq(a: &str, b: &str) -> bool {
    if cfg!(windows) { a.to_lowercase() == b.to_lowercase() } else { a == b }
}

pub fn relative_display_path(workspace_path: &str, file_path: &Path) -> String {
    let ws_norm = normalize_path_lexical(workspace_path);
    let fp_norm = normalize_path_lexical(&file_path.to_string_lossy());
    if ws_norm.is_empty() { return fp_norm; }
    let ws_segs: Vec<&str> = ws_norm.split('/').filter(|s| !s.is_empty()).collect();
    let fp_segs: Vec<&str> = fp_norm.split('/').filter(|s| !s.is_empty()).collect();
    if fp_segs.len() > ws_segs.len() && ws_segs.iter().zip(fp_segs.iter()).all(|(a, b)| component_eq(a, b)) {
        fp_segs[ws_segs.len()..].join("/")
    } else {
        fp_norm
    }
}

pub fn has_ignored_dir_segment(rel_path: &str) -> bool {
    let segs: Vec<&str> = rel_path.split('/').filter(|s| !s.is_empty()).collect();
    segs.iter().take(segs.len().saturating_sub(1)).any(|s| is_ignored_dir_name(s))
        || segs.last().map(|s| s.eq_ignore_ascii_case(".git")).unwrap_or(false)
}

pub fn is_ignored_dir_name(name: &str) -> bool {
    IGNORED_DIRS.iter().any(|d| d.eq_ignore_ascii_case(name))
}

pub fn is_path_within_ws(ws_root: &Path, candidate: &Path) -> bool {
    let ws_norm = normalize_path_lexical(&ws_root.to_string_lossy());
    let cand_norm = normalize_path_lexical(&candidate.to_string_lossy());
    let ws_segs: Vec<&str> = ws_norm.split('/').filter(|s| !s.is_empty()).collect();
    let cand_segs: Vec<&str> = cand_norm.split('/').filter(|s| !s.is_empty()).collect();
    if !(cand_segs.len() > ws_segs.len() && ws_segs.iter().zip(cand_segs.iter()).all(|(a, b)| component_eq(a, b))) {
        return false;
    }
    // Reject symlinked existing parent directories escaping the workspace.
    if let (Ok(ws_canon), Some(parent)) = (fs::canonicalize(ws_root), candidate.parent()) {
        if let Ok(p_canon) = fs::canonicalize(parent) {
            let wn = normalize_path_lexical(&ws_canon.to_string_lossy());
            let pn = normalize_path_lexical(&p_canon.to_string_lossy());
            let ws_c: Vec<&str> = wn.split('/').filter(|s| !s.is_empty()).collect();
            let p_c: Vec<&str> = pn.split('/').filter(|s| !s.is_empty()).collect();
            return p_c.len() >= ws_c.len() && ws_c.iter().zip(p_c.iter()).all(|(a, b)| component_eq(a, b));
        }
    }
    true
}

pub fn map_key_for(rel_path: &str) -> String {
    if cfg!(windows) { rel_path.to_lowercase() } else { rel_path.to_string() }
}

pub fn file_mtime_ms(meta: &fs::Metadata) -> i64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn blob_path(db: &ZetoDb, hash: &str) -> PathBuf {
    let prefix = if hash.len() >= 2 { &hash[..2] } else { "00" };
    db.data_dir.join("snapshots").join("blobs").join(prefix).join(format!("{hash}.z"))
}

pub fn put_blob(db: &ZetoDb, bytes: &[u8]) -> Result<FileRef, String> {
    let hash = sha256_hex(bytes);
    let target = blob_path(db, &hash);
    if !target.exists() {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed to create blob dir: {e}"))?;
        }
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(bytes).map_err(|e| format!("Compress failed: {e}"))?;
        let compressed = enc.finish().map_err(|e| format!("Compress finish failed: {e}"))?;
        let tmp = target.with_extension(format!("tmp-{}", uuid::Uuid::new_v4().simple()));
        fs::write(&tmp, &compressed).map_err(|e| format!("Blob temp write failed: {e}"))?;
        if let Err(e) = fs::rename(&tmp, &target) {
            let _ = fs::remove_file(&tmp);
            if !target.exists() { return Err(format!("Blob commit failed: {e}")); }
        }
    }
    let is_binary = bytes.contains(&0) || std::str::from_utf8(bytes).is_err();
    Ok(FileRef { sha256: hash, size: bytes.len() as u64, mtime_ms: 0, is_binary })
}

pub fn get_blob(db: &ZetoDb, hash: &str) -> Option<Vec<u8>> {
    let compressed = fs::read(blob_path(db, hash)).ok()?;
    let mut dec = ZlibDecoder::new(&compressed[..]);
    let mut out = Vec::new();
    dec.read_to_end(&mut out).ok()?;
    Some(out)
}

pub fn atomic_write_file(target: &Path, bytes: &[u8], rel: &str) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir failed for '{rel}': {e}"))?;
    }
    if target.is_dir() {
        return Err(format!("Cannot overwrite directory '{rel}' with a file."));
    }
    if let Ok(meta) = fs::metadata(target) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(target, perms);
        }
    }
    let tmp = target.with_extension(format!("zeto-tmp-{}", uuid::Uuid::new_v4().simple()));
    fs::write(&tmp, bytes).map_err(|e| format!("write failed for '{rel}': {e}"))?;
    fs::rename(&tmp, target).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("rename failed for '{rel}': {e}")
    })
}

pub fn remove_file_clearing_readonly(target: &Path) -> Result<bool, String> {
    if !target.exists() { return Ok(false); }
    if !target.is_file() { return Err(format!("Refusing to delete non-file '{}'", target.display())); }
    if let Ok(meta) = fs::metadata(target) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(target, perms);
        }
    }
    fs::remove_file(target).map(|_| true).map_err(|e| format!("delete failed for '{}': {e}", target.display()))
}

pub struct WalkResult {
    pub manifest: BTreeMap<String, FileRef>,
    pub display_paths: BTreeMap<String, String>,
    pub truncated: bool,
    pub skipped_paths: BTreeSet<String>,
}

pub fn walk_workspace_manifest(
    db: &ZetoDb,
    ws_root: &Path,
    cache: &BTreeMap<String, FileRef>,
) -> WalkResult {
    let mut manifest = BTreeMap::new();
    let mut display_paths = BTreeMap::new();
    let mut skipped_paths = BTreeSet::new();
    let mut truncated = false;
    if !ws_root.is_dir() {
        return WalkResult { manifest, display_paths, truncated, skipped_paths };
    }
    let ws_str = ws_root.to_string_lossy().to_string();
    let mut stack = vec![ws_root.to_path_buf()];
    let mut seen = 0usize;

    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for ent in entries {
            let path = ent.path();
            let Ok(ft) = ent.file_type() else { continue };
            if ft.is_symlink() { continue; }
            let name = ent.file_name().to_string_lossy().to_string();
            if ft.is_dir() {
                if !is_ignored_dir_name(&name) { stack.push(path); }
                continue;
            }
            if !ft.is_file() { continue; }
            let rel = relative_display_path(&ws_str, &path);
            let mkey = map_key_for(&rel);
            let Ok(meta) = ent.metadata() else {
                skipped_paths.insert(mkey);
                continue;
            };
            let size = meta.len();
            if size as usize > MAX_BLOB_BYTES {
                skipped_paths.insert(mkey);
                continue;
            }
            if seen >= MAX_SCAN_FILES {
                truncated = true;
                return WalkResult { manifest, display_paths, truncated, skipped_paths };
            }
            seen += 1;
            let mtime = file_mtime_ms(&meta);
            if let Some(prev) = cache.get(&mkey) {
                if prev.size == size && prev.mtime_ms == mtime && blob_path(db, &prev.sha256).exists() {
                    manifest.insert(mkey.clone(), prev.clone());
                    display_paths.insert(mkey, rel);
                    continue;
                }
            }
            let Ok(bytes) = fs::read(&path) else {
                skipped_paths.insert(mkey);
                continue;
            };
            if let Ok(mut fref) = put_blob(db, &bytes) {
                fref.mtime_ms = mtime;
                manifest.insert(mkey.clone(), fref);
                display_paths.insert(mkey, rel);
            } else {
                skipped_paths.insert(mkey);
            }
        }
    }
    WalkResult { manifest, display_paths, truncated, skipped_paths }
}
