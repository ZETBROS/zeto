use std::fs;
use std::path::{Path, PathBuf};

const PROTECTED_DB_EXACT: &[&str] = &[
    "zeto.redb",
    "zeto.redb-wal",
    "zeto.redb-shm",
    "zeto.redb.lock",
    "zeto.redb.bak",
];

const PROTECTED_CREDENTIAL_FILES: &[&str] = &[
    "credentials",
    "credentials.json",
    "credentials.enc",
    "credentials.redb",
    "auth.json",
];

const PROTECTED_KEY_DIRS: &[&str] = &["credentials", "vault_keys", "keys"];

const PROTECTED_KEY_EXTENSIONS: &[&str] = &["key", "pem", "p12", "pfx"];

/// Blocks writes or deletes that target Zeto's database, WAL/lock files,
/// credentials, vault keys, `.env` files under `data_dir`, or the running
/// Zeto executable / app bundle.
pub fn check_sensitive_target(
    target_path: &Path,
    data_dir: &Path,
    app_exe: Option<&Path>,
) -> Result<(), String> {
    check_sensitive_target_with_mode(target_path, data_dir, app_exe, cfg!(windows))
}

fn check_sensitive_target_with_mode(
    target_path: &Path,
    data_dir: &Path,
    app_exe: Option<&Path>,
    case_insensitive: bool,
) -> Result<(), String> {
    if target_path.as_os_str().is_empty() {
        return Err("Refusing operation on empty target path.".to_string());
    }

    let target_variants = collect_path_variants(target_path, case_insensitive);
    let data_variants = collect_path_variants(data_dir, case_insensitive);
    let exe_variants = app_exe
        .map(|p| collect_path_variants(p, case_insensitive))
        .unwrap_or_default();

    for t in &target_variants {
        // 1. Standalone database filenames anywhere on disk.
        if let Some(name) = t.file_name() {
            if is_protected_db_name(&name, case_insensitive) {
                return Err(format!(
                    "Blocked write/delete targeting protected database file '{}'.",
                    target_path.display()
                ));
            }
        }

        // 2. Checks relative to data_dir (including refusing to target an ancestor of data_dir).
        for d in &data_variants {
            if t.equals(d, case_insensitive) {
                return Err(format!(
                    "Blocked write/delete targeting Zeto data directory '{}'.",
                    target_path.display()
                ));
            }
            if let Some(rel) = t.strip_prefix(d, case_insensitive) {
                check_inside_data_dir(&rel, target_path, case_insensitive)?;
            }
            if let Some(rel_to_target) = d.strip_prefix(t, case_insensitive) {
                if !rel_to_target.is_empty() {
                    return Err(format!(
                        "Blocked write/delete targeting ancestor of Zeto data directory '{}'.",
                        target_path.display()
                    ));
                }
            }
        }

        // 3. Running Zeto executable, strict ancestor directories, and macOS .app bundle protection.
        for e in &exe_variants {
            if t.equals(e, case_insensitive) {
                return Err(format!(
                    "Blocked write/delete targeting running Zeto executable '{}'.",
                    target_path.display()
                ));
            }
            if let Some(rel_to_target) = e.strip_prefix(t, case_insensitive) {
                if !rel_to_target.is_empty() {
                    return Err(format!(
                        "Blocked write/delete targeting ancestor directory of running Zeto executable '{}'.",
                        target_path.display()
                    ));
                }
            }
            if let Some(bundle) = e.enclosing_app_bundle(case_insensitive) {
                if t.equals(&bundle, case_insensitive) || t.strip_prefix(&bundle, case_insensitive).is_some()
                {
                    return Err(format!(
                        "Blocked write/delete targeting Zeto app bundle '{}'.",
                        target_path.display()
                    ));
                }
            }
        }
    }

    Ok(())
}

fn check_inside_data_dir(
    rel_parts: &[String],
    original_target: &Path,
    case_insensitive: bool,
) -> Result<(), String> {
    if rel_parts.is_empty() {
        return Err(format!(
            "Blocked write/delete targeting Zeto data directory '{}'.",
            original_target.display()
        ));
    }

    let first = normalize_component(&rel_parts[0], case_insensitive);
    if PROTECTED_KEY_DIRS.contains(&first.as_str()) {
        return Err(format!(
            "Blocked write/delete targeting protected credential/key path '{}'.",
            original_target.display()
        ));
    }

    for part in rel_parts {
        let norm = normalize_component(part, case_insensitive);
        if is_protected_db_name(&norm, false) {
            return Err(format!(
                "Blocked write/delete targeting protected database file '{}'.",
                original_target.display()
            ));
        }
        if PROTECTED_CREDENTIAL_FILES.contains(&norm.as_str()) {
            return Err(format!(
                "Blocked write/delete targeting protected credential file '{}'.",
                original_target.display()
            ));
        }
        if norm == ".env" || norm.starts_with(".env.") {
            return Err(format!(
                "Blocked write/delete targeting protected environment file '{}'.",
                original_target.display()
            ));
        }
    }

    if let Some(leaf) = rel_parts.last() {
        let leaf_norm = normalize_component(leaf, case_insensitive);
        if leaf_norm == "keyfile" || has_extension(&leaf_norm, PROTECTED_KEY_EXTENSIONS) {
            return Err(format!(
                "Blocked write/delete targeting protected vault key file '{}'.",
                original_target.display()
            ));
        }
    }

    Ok(())
}

fn normalize_component(s: &str, case_insensitive: bool) -> String {
    let base = if case_insensitive {
        // Strip Windows NTFS alternate data stream suffixes (e.g. `zeto.redb::$DATA`)
        // and trailing dots/spaces that NTFS ignores when opening files.
        let no_ads = if let Some((head, _)) = s.split_once(':') {
            if !head.is_empty() {
                head
            } else {
                s
            }
        } else {
            s
        };
        no_ads.trim_end_matches(|c| c == '.' || c == ' ')
    } else {
        s
    };
    normalize_case(base, case_insensitive)
}

fn is_protected_db_name(name: &str, case_insensitive: bool) -> bool {
    let n = normalize_component(name, case_insensitive);
    PROTECTED_DB_EXACT.contains(&n.as_str())
        || n.starts_with("zeto.redb-")
        || n.starts_with("zeto.redb.")
}

fn has_extension(name: &str, exts: &[&str]) -> bool {
    let Some((_, ext)) = name.rsplit_once('.') else {
        return false;
    };
    exts.contains(&ext)
}

fn normalize_case(s: &str, case_insensitive: bool) -> String {
    if case_insensitive {
        s.to_ascii_lowercase()
    } else {
        s.to_string()
    }
}

#[derive(Debug, Clone)]
struct NormalizedPath {
    prefix: String,
    parts: Vec<String>,
}

impl NormalizedPath {
    fn from_raw(path: &Path) -> Self {
        let raw = strip_windows_verbatim(&path.to_string_lossy());
        let replaced = raw.replace('\\', "/");

        let (prefix, rest) = split_root_prefix(&replaced);
        let mut parts: Vec<String> = Vec::new();
        for seg in rest.split('/') {
            match seg {
                "" | "." => continue,
                ".." => {
                    if !parts.is_empty() && parts.last().map(|s| s.as_str()) != Some("..") {
                        parts.pop();
                    } else if prefix.is_empty() {
                        parts.push("..".to_string());
                    }
                }
                other => parts.push(other.to_string()),
            }
        }
        Self { prefix, parts }
    }

    fn file_name(&self) -> Option<String> {
        self.parts.last().cloned()
    }

    fn equals(&self, other: &Self, case_insensitive: bool) -> bool {
        normalize_case(&self.prefix, case_insensitive)
            == normalize_case(&other.prefix, case_insensitive)
            && self.parts.len() == other.parts.len()
            && self
                .parts
                .iter()
                .zip(other.parts.iter())
                .all(|(a, b)| {
                    normalize_component(a, case_insensitive)
                        == normalize_component(b, case_insensitive)
                })
    }

    fn strip_prefix(&self, base: &Self, case_insensitive: bool) -> Option<Vec<String>> {
        if normalize_case(&self.prefix, case_insensitive)
            != normalize_case(&base.prefix, case_insensitive)
        {
            return None;
        }
        if self.parts.len() < base.parts.len() {
            return None;
        }
        for (a, b) in self.parts.iter().zip(base.parts.iter()) {
            if normalize_component(a, case_insensitive)
                != normalize_component(b, case_insensitive)
            {
                return None;
            }
        }
        Some(self.parts[base.parts.len()..].to_vec())
    }

    fn enclosing_app_bundle(&self, case_insensitive: bool) -> Option<Self> {
        for (idx, part) in self.parts.iter().enumerate() {
            let norm = normalize_case(part, case_insensitive);
            if norm.ends_with(".app") && norm.len() > 4 {
                return Some(Self {
                    prefix: self.prefix.clone(),
                    parts: self.parts[..=idx].to_vec(),
                });
            }
        }
        None
    }
}

fn collect_path_variants(path: &Path, case_insensitive: bool) -> Vec<NormalizedPath> {
    let mut variants = Vec::with_capacity(3);
    let lexical = NormalizedPath::from_raw(path);
    variants.push(lexical);

    let abs_path = if path.is_relative() {
        std::env::current_dir().ok().map(|cwd| cwd.join(path))
    } else {
        None
    };
    if let Some(ref abs) = abs_path {
        let abs_norm = NormalizedPath::from_raw(abs);
        if !variants.iter().any(|v| v.equals(&abs_norm, case_insensitive)) {
            variants.push(abs_norm);
        }
    }

    let lookup = abs_path.as_deref().unwrap_or(path);
    if let Some(canon) = best_effort_canonicalize(lookup) {
        let canon_norm = NormalizedPath::from_raw(&canon);
        if !variants.iter().any(|v| v.equals(&canon_norm, case_insensitive)) {
            variants.push(canon_norm);
        }
    }
    variants
}

/// Canonicalizes `path` if it exists; otherwise canonicalizes the deepest
/// existing ancestor and re-appends the remaining relative segments so symlinked
/// parent directories cannot bypass the guard for not-yet-created files.
fn best_effort_canonicalize(path: &Path) -> Option<PathBuf> {
    if let Ok(canon) = fs::canonicalize(path) {
        return Some(canon);
    }
    let mut remainder: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = path;
    while let Some(name) = cur.file_name() {
        remainder.push(name.to_os_string());
        let Some(parent) = cur.parent() else {
            break;
        };
        if parent.as_os_str().is_empty() {
            break;
        }
        if let Ok(mut canon) = fs::canonicalize(parent) {
            for seg in remainder.into_iter().rev() {
                canon.push(seg);
            }
            return Some(canon);
        }
        cur = parent;
    }
    None
}

fn strip_windows_verbatim(raw: &str) -> String {
    if let Some(rest) = raw
        .strip_prefix(r"\\?\UNC\")
        .or_else(|| raw.strip_prefix(r"\\.\UNC\"))
    {
        format!(r"\\{rest}")
    } else if let Some(rest) = raw
        .strip_prefix(r"\\?\")
        .or_else(|| raw.strip_prefix(r"\\.\"))
    {
        rest.to_string()
    } else {
        raw.to_string()
    }
}

fn split_root_prefix(replaced: &str) -> (String, &str) {
    // Windows UNC path: //server/share/...
    if let Some(rest) = replaced.strip_prefix("//") {
        let mut iter = rest.splitn(3, '/');
        if let (Some(server), Some(share)) = (iter.next(), iter.next()) {
            if !server.is_empty() && !share.is_empty() {
                let consumed = 2 + server.len() + 1 + share.len();
                let tail = replaced.get(consumed..).unwrap_or("");
                return (format!("//{server}/{share}"), tail);
            }
        }
    }
    // Windows drive letter: C:/... or C:
    let bytes = replaced.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        if bytes.len() >= 3 && bytes[2] == b'/' {
            return (format!("{}:/", bytes[0] as char), &replaced[3..]);
        }
        return (format!("{}:", bytes[0] as char), &replaced[2..]);
    }
    // Unix root: /...
    if let Some(rest) = replaced.strip_prefix('/') {
        return ("/".to_string(), rest);
    }
    (String::new(), replaced)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_database_credentials_keys_and_env_under_data_dir() {
        let data = Path::new(r"C:\AppData\Zeto\data");
        let exe = Path::new(r"C:\Program Files\Zeto\zeto.exe");

        for bad in [
            r"C:\AppData\Zeto\data",
            r"C:\AppData\Zeto\data\zeto.redb",
            r"C:\AppData\Zeto\data\ZETO.REDB-WAL",
            r"C:\AppData\Zeto\data\zeto.redb::$DATA",
            r"C:\AppData\Zeto\data\zeto.redb. ",
            r"C:\AppData\Zeto\data\.env:$DATA",
            r"C:\AppData\Zeto\data\zeto.redb-shm",
            r"C:\AppData\Zeto\data\credentials",
            r"C:\AppData\Zeto\data\credentials\oauth.json",
            r"C:\AppData\Zeto\data\credentials.json",
            r"C:\AppData\Zeto\data\vault.key",
            r"C:\AppData\Zeto\data\keys\master.pem",
            r"C:\AppData\Zeto\data\.env",
            r"C:\AppData\Zeto\data\sub\.env.local",
            r"C:\AppData\Zeto\data\sub\..\zeto.redb",
            r"c:/appdata/zeto/data/sub/../.ENV",
            r"\\?\C:\AppData\Zeto\data\zeto.redb",
            r"\\.\C:\AppData\Zeto\data\.env",
            r"C:\AppData\Zeto\data \zeto.redb",
            r"C:\AppData\Zeto\data.\.env",
            r"C:\AppData\Zeto",
            r"C:\Program Files\Zeto\ZETO.EXE",
            r"C:\Program Files\Zeto",
            r"C:\Program Files",
        ] {
            assert!(
                check_sensitive_target_with_mode(Path::new(bad), data, Some(exe), true).is_err(),
                "expected block for {bad}"
            );
        }
    }

    #[test]
    fn enforces_component_boundaries_and_allows_safe_paths() {
        let data = Path::new("/var/zeto/data");
        let exe = Path::new("/Applications/Zeto.app/Contents/MacOS/zeto");

        // Prefix collision must NOT falsely block /var/zeto/data_backup/.env
        assert!(check_sensitive_target_with_mode(
            Path::new("/var/zeto/data_backup/notes.txt"),
            data,
            Some(exe),
            false
        )
        .is_ok());

        // Safe user file inside data dir (e.g. artifacts/report.md) is allowed.
        assert!(check_sensitive_target_with_mode(
            Path::new("/var/zeto/data/artifacts/report.md"),
            data,
            Some(exe),
            false
        )
        .is_ok());

        // macOS app bundle contents are blocked.
        assert!(check_sensitive_target_with_mode(
            Path::new("/Applications/Zeto.app/Contents/Info.plist"),
            data,
            Some(exe),
            false
        )
        .is_err());

        // Unix case-sensitive distinction holds when case_insensitive = false.
        assert!(check_sensitive_target_with_mode(
            Path::new("/var/zeto/data/notes.txt"),
            data,
            Some(exe),
            false
        )
        .is_ok());
        assert!(check_sensitive_target_with_mode(
            Path::new("/var/zeto/data/ZETO.REDB"),
            data,
            Some(exe),
            true
        )
        .is_err());

        // Empty target rejected.
        assert!(check_sensitive_target(Path::new(""), data, None).is_err());
    }

    #[test]
    fn blocks_lexical_traversal_into_sensitive_targets() {
        let data = Path::new("/tmp/zeto-data");
        assert!(check_sensitive_target_with_mode(
            Path::new("/tmp/work/../zeto-data/vault_keys/id.key"),
            data,
            None,
            false
        )
        .is_err());
        assert!(check_sensitive_target_with_mode(
            Path::new("/tmp/other/zeto.redb-wal"),
            data,
            None,
            false
        )
        .is_err());

        // Relative not-yet-created sensitive path inside CWD (simulated using current_dir).
        if let Ok(cwd) = std::env::current_dir() {
            assert!(check_sensitive_target(Path::new(".env"), &cwd, None).is_err());
        }
    }
}
