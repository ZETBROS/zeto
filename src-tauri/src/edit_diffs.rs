use crate::db::ZetoDb;
use serde_json::Value;
use std::path::Path;

/// Fast check without spawning git: canonicalizes relative paths and walks parents for `.git`.
pub fn has_git_dir(workspace_path: &Path) -> bool {
    let abs = if workspace_path.is_absolute() {
        workspace_path.to_path_buf()
    } else if let Ok(c) = std::fs::canonicalize(workspace_path) {
        c
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(workspace_path)
    } else {
        workspace_path.to_path_buf()
    };
    let mut cur = Some(abs.as_path());
    while let Some(dir) = cur {
        if dir.join(".git").exists() {
            return true;
        }
        cur = dir.parent();
    }
    false
}

/// Delegates to the pure-Rust Myers diff engine with inline word-level segments.
pub fn build_diff_lines(old: Option<&str>, new: Option<&str>) -> (i64, i64, Vec<Value>) {
    crate::shadow_diff::build_myers_diff_lines(old, new)
}

pub fn diff_line_counts(old: Option<&str>, new: Option<&str>) -> (usize, usize) {
    let (a, r, _) = crate::shadow_diff::build_myers_diff_lines(old, new);
    (a.max(0) as usize, r.max(0) as usize)
}

pub const MAX_VAULT_BYTES: u64 = 5 * 1024 * 1024;

/// Reads an existing regular file up to 5 MB as raw bytes.
/// Returns `Ok(None)` if the path does not exist, `Ok(Some(bytes))` if readable and <= 5 MB,
/// or `Err(())` if the existing file is oversized, a directory, or unreadable.
pub fn read_existing_file_snapshot(path: &Path) -> Result<Option<Vec<u8>>, ()> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
        Ok(meta) if meta.is_file() && meta.len() <= MAX_VAULT_BYTES => {
            std::fs::read(path).map(Some).map_err(|_| ())
        }
        Ok(_) => Err(()),
    }
}

/// Records a direct file edit using raw bytes (safe for binary and >128 KB files).
pub fn record_file_edit_bytes(
    db: &ZetoDb,
    workspace_path: &str,
    file_path: &Path,
    old_bytes: Option<&[u8]>,
    new_bytes: Option<&[u8]>,
) {
    let ws_trimmed = workspace_path.trim();
    if ws_trimmed.is_empty() || has_git_dir(Path::new(ws_trimmed)) {
        return;
    }
    crate::shadow_vault::record_direct_edit(db, ws_trimmed, file_path, old_bytes, new_bytes);
}

/// Records a direct file edit in Zeto's content-addressed Shadow Vault for non-Git workspaces.
pub fn record_file_edit(
    db: &ZetoDb,
    workspace_path: &str,
    file_path: &Path,
    old_text: Option<&str>,
    new_text: Option<&str>,
) {
    record_file_edit_bytes(
        db,
        workspace_path,
        file_path,
        old_text.map(str::as_bytes),
        new_text.map(str::as_bytes),
    );
}

pub fn get_tracked_diff_files(db: &ZetoDb, workspace_path: &str) -> (Vec<Value>, i64, i64) {
    crate::shadow_vault::get_active_diffs(db, workspace_path)
}

pub fn clear_tracked_diffs(db: &ZetoDb, workspace_path: &str) -> Result<(), String> {
    crate::shadow_vault::clear_vault_baseline(db, workspace_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(tag: &str) -> (ZetoDb, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("zeto-ediff-{tag}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = ZetoDb::open(Some(dir.clone())).unwrap();
        (db, dir)
    }

    #[test]
    fn tracks_new_modified_accumulated_reverted_and_deleted_files() {
        let (db, dir) = temp_db("cycle");
        let ws = dir.join("proj");
        std::fs::create_dir_all(&ws).unwrap();
        let ws_str = ws.to_string_lossy().to_string();
        let f_new = ws.join("pattern.py");
        let f_mod = ws.join("app.py");
        std::fs::write(&f_new, "print(1)\nprint(2)\n").unwrap();
        std::fs::write(&f_mod, "a\nB\nc\nd\n").unwrap();

        record_file_edit(&db, &ws_str, &f_new, None, Some("print(1)\nprint(2)\n"));
        record_file_edit(&db, &ws_str, &f_mod, Some("a\nb\nc\n"), Some("a\nB\nc\n"));
        record_file_edit(&db, &ws_str, &f_mod, Some("a\nB\nc\n"), Some("a\nB\nc\nd\n"));

        let (files, add, rem) = get_tracked_diff_files(&db, &ws_str);
        assert_eq!(files.len(), 2);
        assert_eq!(add, 4);
        assert_eq!(rem, 1);

        let app_diff = files.iter().find(|v| v["path"] == "app.py").unwrap();
        assert_eq!(app_diff["status"], "modified");
        assert_eq!(app_diff["source"], "tracked");
        assert_eq!(app_diff["added"], 2);
        assert_eq!(app_diff["removed"], 1);

        // Reverting (even with CRLF / trailing-newline difference) drops the entry
        std::fs::write(&f_mod, "a\r\nb\r\nc").unwrap();
        record_file_edit(&db, &ws_str, &f_mod, Some("a\nB\nc\nd\n"), Some("a\r\nb\r\nc"));
        let (files_after_revert, _, _) = get_tracked_diff_files(&db, &ws_str);
        assert_eq!(files_after_revert.len(), 1);
        assert_eq!(files_after_revert[0]["path"], "pattern.py");

        // Deleting a tracked file removes its diff entry
        let _ = std::fs::remove_file(&f_new);
        record_file_edit(&db, &ws_str, &f_new, Some("print(1)\nprint(2)\n"), None);
        assert!(get_tracked_diff_files(&db, &ws_str).0.is_empty());

        // External deletion on disk auto-prunes on read
        let f_ext = ws.join("ext.py");
        std::fs::write(&f_ext, "hi\n").unwrap();
        record_file_edit(&db, &ws_str, &f_ext, None, Some("hi\n"));
        assert_eq!(get_tracked_diff_files(&db, &ws_str).0.len(), 1);
        std::fs::remove_file(&f_ext).unwrap();
        assert!(get_tracked_diff_files(&db, &ws_str).0.is_empty());

        // Keeping >60 tracked files locally without eviction
        for i in 0..65 {
            let fp = ws.join(format!("f{i}.py"));
            std::fs::write(&fp, "x\n").unwrap();
            record_file_edit(&db, &ws_str, &fp, None, Some("x\n"));
        }
        assert_eq!(get_tracked_diff_files(&db, &ws_str).0.len(), 65);

        clear_tracked_diffs(&db, &ws_str).unwrap();
        assert!(get_tracked_diff_files(&db, &ws_str).0.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn normalizes_paths_unicode_and_inserts_gap_markers() {
        assert_eq!(
            crate::shadow_vault::relative_display_path(
                r"\\?\D:\İstanbul\proj",
                Path::new(r"D:\İstanbul\proj\sub\..\a.py")
            ),
            "a.py"
        );
        assert_eq!(
            crate::shadow_vault::normalize_path_lexical(r"\\?\UNC\srv\share\dir\..\f.txt"),
            "//srv/share/f.txt"
        );
        let old_big: String = (0..450).map(|i| format!("line {i}\n")).collect();
        let new_big = old_big.replace("line 5\n", "LINE 5\n").replace("line 400\n", "LINE 400\n");
        let (a, r, lines) = build_diff_lines(Some(&old_big), Some(&new_big));
        assert_eq!((a, r), (2, 2));
        assert!(lines.iter().any(|l| l["kind"] == "gap"));
    }

    #[test]
    fn skips_git_repos() {
        let (db, dir) = temp_db("git");
        let ws = dir.join("repo");
        std::fs::create_dir_all(ws.join(".git")).unwrap();
        let ws_str = ws.to_string_lossy().to_string();
        record_file_edit(&db, &ws_str, &ws.join("a.txt"), None, Some("hello\n"));
        let (files, _, _) = get_tracked_diff_files(&db, &ws_str);
        assert!(files.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
