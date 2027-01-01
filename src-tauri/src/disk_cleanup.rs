use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Only these top-level disposable subdirectories inside `data_dir` are ever scanned.
/// Core state (`zeto.redb`, `credentials`, `skills`, `memories`, `snapshots`, user workspaces)
/// is strictly excluded.
pub const SAFE_CLEANUP_SUBDIRS: &[&str] = &["tool_cache", "screenshots", "crash_reports", "temp"];

const PROTECTED_NAMES: &[&str] = &[
    "zeto.redb",
    "zeto.redb.lock",
    "zeto.redb-wal",
    "zeto.redb-shm",
    "credentials",
    "credentials.json",
    "skills",
    "memories",
    "snapshots",
    "vault",
    "artifacts",
    "uploads",
    "backups",
    "workspaces",
    ".env",
    ".env.local",
    ".git",
];

const MAX_SCAN_DEPTH: usize = 16;
const MAX_SCAN_ENTRIES: usize = 20_000;
const SECS_PER_DAY: u64 = 86_400;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CleanupCandidate {
    pub category: String,
    pub path: String,
    pub relative_path: String,
    pub size_bytes: u64,
    pub age_days: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CleanupReport {
    pub dry_run: bool,
    pub max_age_days: u64,
    pub candidates: Vec<CleanupCandidate>,
    pub total_bytes: u64,
    pub deleted_count: usize,
    pub deleted_bytes: u64,
    pub skipped_symlinks: usize,
    pub errors: Vec<String>,
}

fn is_symlink_or_reparse(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    false
}

fn is_protected_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower.starts_with(".env.") || PROTECTED_NAMES.iter().any(|p| lower == *p)
}

/// Component-aware containment check (case-insensitive on Windows) to prevent prefix tricks
/// such as `data_dir_other` matching `data_dir`.
fn path_starts_with_components(child: &Path, parent: &Path) -> bool {
    let mut parent_it = parent.components();
    let mut child_it = child.components();
    loop {
        match (parent_it.next(), child_it.next()) {
            (None, _) => return true,
            (Some(_), None) => return false,
            (Some(p), Some(c)) => {
                if !components_equal(p, c) {
                    return false;
                }
            }
        }
    }
}

fn components_equal(a: Component<'_>, b: Component<'_>) -> bool {
    #[cfg(windows)]
    {
        a.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

fn file_age_days(meta: &fs::Metadata, now: SystemTime) -> u64 {
    meta.modified()
        .ok()
        .and_then(|mtime| now.duration_since(mtime).ok())
        .map(|d| d.as_secs() / SECS_PER_DAY)
        .unwrap_or(0)
}

fn is_eligible_by_age(meta: &fs::Metadata, now: SystemTime, max_age_days: u64) -> bool {
    if max_age_days == 0 {
        return true;
    }
    let cutoff = Duration::from_secs(max_age_days.saturating_mul(SECS_PER_DAY));
    match meta.modified() {
        Ok(mtime) => match now.duration_since(mtime) {
            Ok(elapsed) => elapsed >= cutoff,
            Err(_) => false,
        },
        Err(_) => false,
    }
}

pub fn scan_cleanup_targets(data_dir: &Path, max_age_days: u64) -> CleanupReport {
    run_internal(data_dir, max_age_days, true)
}

pub fn run_disk_cleanup(data_dir: &Path, max_age_days: u64, dry_run: bool) -> CleanupReport {
    run_internal(data_dir, max_age_days, dry_run)
}

fn run_internal(data_dir: &Path, max_age_days: u64, dry_run: bool) -> CleanupReport {
    let mut report = CleanupReport {
        dry_run,
        max_age_days,
        candidates: Vec::new(),
        total_bytes: 0,
        deleted_count: 0,
        deleted_bytes: 0,
        skipped_symlinks: 0,
        errors: Vec::new(),
    };

    let Ok(root_meta) = fs::symlink_metadata(data_dir) else {
        return report;
    };
    if is_symlink_or_reparse(&root_meta) {
        report.skipped_symlinks += 1;
        report
            .errors
            .push("Refused to scan symlinked data directory.".to_string());
        return report;
    }
    let Ok(canon_data_dir) = fs::canonicalize(data_dir) else {
        return report;
    };

    let now = SystemTime::now();
    let mut visited_entries: usize = 0;

    for &category in SAFE_CLEANUP_SUBDIRS {
        let target_dir = data_dir.join(category);
        let Ok(target_meta) = fs::symlink_metadata(&target_dir) else {
            continue;
        };
        if is_symlink_or_reparse(&target_meta) {
            report.skipped_symlinks += 1;
            continue;
        }
        if !target_meta.is_dir() {
            continue;
        }
        let Ok(canon_target) = fs::canonicalize(&target_dir) else {
            continue;
        };
        if !path_starts_with_components(&canon_target, &canon_data_dir) || canon_target == canon_data_dir {
            report
                .errors
                .push(format!("Skipped unsafe target outside data dir: {category}"));
            continue;
        }

        let mut stack: Vec<(PathBuf, usize)> = vec![(target_dir.clone(), 0)];
        let mut dirs_to_prune: Vec<PathBuf> = Vec::new();

        while let Some((dir, depth)) = stack.pop() {
            if depth > MAX_SCAN_DEPTH {
                continue;
            }
            let read_dir = match fs::read_dir(&dir) {
                Ok(rd) => rd,
                Err(e) => {
                    let rel_dir = dir.strip_prefix(data_dir).unwrap_or(&dir).to_string_lossy().replace('\\', "/");
                    report.errors.push(format!(
                        "Failed to read '{}': {}",
                        rel_dir,
                        crate::server::sanitize_error_message(&e.to_string())
                    ));
                    continue;
                }
            };
            for entry_res in read_dir {
                visited_entries += 1;
                if visited_entries > MAX_SCAN_ENTRIES {
                    report
                        .errors
                        .push("Scan stopped after reaching maximum entry limit.".to_string());
                    return report;
                }
                let entry = match entry_res {
                    Ok(e) => e,
                    Err(e) => {
                        report.errors.push(format!(
                            "Directory entry error: {}",
                            crate::server::sanitize_error_message(&e.to_string())
                        ));
                        continue;
                    }
                };
                let name = entry.file_name().to_string_lossy().to_string();
                if is_protected_name(&name) {
                    continue;
                }
                let path = entry.path();
                let meta = match fs::symlink_metadata(&path) {
                    Ok(m) => m,
                    Err(e) => {
                        let rel_p = path.strip_prefix(data_dir).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                        report.errors.push(format!(
                            "Metadata error for '{}': {}",
                            rel_p,
                            crate::server::sanitize_error_message(&e.to_string())
                        ));
                        continue;
                    }
                };
                if is_symlink_or_reparse(&meta) {
                    report.skipped_symlinks += 1;
                    continue;
                }
                if meta.is_dir() {
                    if let Ok(canon_dir) = fs::canonicalize(&path) {
                        if path_starts_with_components(&canon_dir, &canon_target) {
                            dirs_to_prune.push(path.clone());
                            stack.push((path, depth + 1));
                        } else {
                            report.skipped_symlinks += 1;
                        }
                    }
                    continue;
                }
                if !meta.is_file() || !is_eligible_by_age(&meta, now, max_age_days) {
                    continue;
                }

                let Ok(canon_file) = fs::canonicalize(&path) else {
                    continue;
                };
                if !path_starts_with_components(&canon_file, &canon_target) {
                    report.skipped_symlinks += 1;
                    continue;
                }

                let rel = path
                    .strip_prefix(data_dir)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let size_bytes = meta.len();
                let age_days = file_age_days(&meta, now);

                report.total_bytes = report.total_bytes.saturating_add(size_bytes);
                report.candidates.push(CleanupCandidate {
                    category: category.to_string(),
                    path: rel.clone(),
                    relative_path: rel.clone(),
                    size_bytes,
                    age_days,
                });

                if !dry_run {
                    // Re-check right before delete to guard against TOCTOU symlink swaps.
                    match fs::symlink_metadata(&path) {
                        Ok(recheck) if !is_symlink_or_reparse(&recheck) && recheck.is_file() => {
                            match fs::remove_file(&path) {
                                Ok(()) => {
                                    report.deleted_count += 1;
                                    report.deleted_bytes =
                                        report.deleted_bytes.saturating_add(size_bytes);
                                }
                                Err(e) => {
                                    report.errors.push(format!(
                                        "Failed to delete '{}': {}",
                                        rel,
                                        crate::server::sanitize_error_message(&e.to_string())
                                    ));
                                }
                            }
                        }
                        Ok(_) => report.skipped_symlinks += 1,
                        Err(e) => {
                            report.errors.push(format!(
                                "Failed to verify '{}': {}",
                                rel,
                                crate::server::sanitize_error_message(&e.to_string())
                            ));
                        }
                    }
                }
            }
        }

        if !dry_run {
            // Remove empty nested subdirs deepest-first; keep the top-level safe subdir intact.
            dirs_to_prune.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
            for dir in dirs_to_prune {
                if let Ok(meta) = fs::symlink_metadata(&dir) {
                    if !is_symlink_or_reparse(&meta) && meta.is_dir() {
                        let _ = fs::remove_dir(&dir);
                    }
                }
            }
        }
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_temp_dir(prefix: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("{prefix}-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn protects_core_data_and_cleans_only_safe_subdirs() {
        let dir = make_temp_dir("zeto-cleanup-safe");
        let outside = make_temp_dir("zeto-cleanup-outside");

        // Protected files and dirs MUST never be reported or deleted.
        let db_file = dir.join("zeto.redb");
        fs::write(&db_file, b"important-db").unwrap();
        let creds_dir = dir.join("credentials");
        fs::create_dir_all(&creds_dir).unwrap();
        let creds_file = creds_dir.join("secrets.json");
        fs::write(&creds_file, b"secret").unwrap();
        let skills_dir = dir.join("skills");
        fs::create_dir_all(&skills_dir).unwrap();
        let skill_file = skills_dir.join("helper.md");
        fs::write(&skill_file, b"skill").unwrap();
        let mem_dir = dir.join("memories");
        fs::create_dir_all(&mem_dir).unwrap();
        let mem_file = mem_dir.join("note.json");
        fs::write(&mem_file, b"memory").unwrap();
        let snap_dir = dir.join("snapshots");
        fs::create_dir_all(&snap_dir).unwrap();
        let snap_file = snap_dir.join("snap.bin");
        fs::write(&snap_file, b"snapshot").unwrap();
        let ws_dir = dir.join("workspaces");
        fs::create_dir_all(&ws_dir).unwrap();
        let ws_file = ws_dir.join("project.txt");
        fs::write(&ws_file, b"user-work").unwrap();

        // Safe disposable files.
        let cache_dir = dir.join("tool_cache").join("nested");
        fs::create_dir_all(&cache_dir).unwrap();
        let cache_file = cache_dir.join("item.tmp");
        fs::write(&cache_file, b"0123456789").unwrap();

        let temp_dir = dir.join("temp");
        fs::create_dir_all(&temp_dir).unwrap();
        let temp_file = temp_dir.join("scratch.log");
        fs::write(&temp_file, b"abcde").unwrap();
        // Protected filename placed inside temp must still be skipped.
        let sneaky_db = temp_dir.join("zeto.redb");
        fs::write(&sneaky_db, b"keep-me").unwrap();

        let outside_file = outside.join("precious.txt");
        fs::write(&outside_file, b"do-not-touch").unwrap();

        // Dry run reports only disposable files and deletes nothing.
        let dry = scan_cleanup_targets(&dir, 0);
        assert!(dry.dry_run);
        assert_eq!(dry.candidates.len(), 2);
        assert_eq!(dry.total_bytes, 15);
        assert_eq!(dry.deleted_count, 0);
        assert!(cache_file.exists());
        assert!(temp_file.exists());

        // Real cleanup deletes disposable files and empty nested dirs while keeping protected data.
        let real = run_disk_cleanup(&dir, 0, false);
        assert!(!real.dry_run);
        assert_eq!(real.deleted_count, 2);
        assert_eq!(real.deleted_bytes, 15);
        assert!(!cache_file.exists());
        assert!(!cache_dir.exists());
        assert!(!temp_file.exists());
        assert!(dir.join("tool_cache").exists());
        assert!(dir.join("temp").exists());

        // Protected files untouched.
        assert!(db_file.exists());
        assert!(creds_file.exists());
        assert!(skill_file.exists());
        assert!(mem_file.exists());
        assert!(snap_file.exists());
        assert!(ws_file.exists());
        assert!(sneaky_db.exists());
        assert!(outside_file.exists());

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn respects_max_age_days_cutoff() {
        let dir = make_temp_dir("zeto-cleanup-age");
        let crashes = dir.join("crash_reports");
        fs::create_dir_all(&crashes).unwrap();
        let fresh = crashes.join("recent.log");
        fs::write(&fresh, b"recent").unwrap();

        // Fresh file must not match a 7-day age filter.
        let report = run_disk_cleanup(&dir, 7, false);
        assert_eq!(report.candidates.len(), 0);
        assert_eq!(report.deleted_count, 0);
        assert!(fresh.exists());

        // Age 0 cleans it immediately.
        let report_now = run_disk_cleanup(&dir, 0, false);
        assert_eq!(report_now.deleted_count, 1);
        assert!(!fresh.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn skips_symlinked_target_and_nested_symlinks() {
        use std::os::unix::fs::symlink;
        let dir = make_temp_dir("zeto-cleanup-sym");
        let outside = make_temp_dir("zeto-cleanup-sym-out");
        let secret = outside.join("keep.txt");
        fs::write(&secret, b"keep").unwrap();

        symlink(&outside, dir.join("screenshots")).unwrap();
        let temp = dir.join("temp");
        fs::create_dir_all(&temp).unwrap();
        symlink(&secret, temp.join("link.txt")).unwrap();

        let report = run_disk_cleanup(&dir, 0, false);
        assert_eq!(report.deleted_count, 0);
        assert!(report.skipped_symlinks >= 2);
        assert!(secret.exists());

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }
}
