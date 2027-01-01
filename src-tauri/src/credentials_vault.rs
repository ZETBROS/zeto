// ── Cross-Platform AES-256-GCM Envelope (macOS Keychain / Linux Secret Service) ──
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use rand::RngCore;

pub fn encrypt_with_key(key: &[u8; 32], plaintext: &[u8]) -> Result<String, String> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| format!("AES-GCM key init failed: {e}"))?;
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| format!("AES-GCM encryption failed: {e}"))?;
    let nonce_b64 = base64::engine::general_purpose::STANDARD.encode(nonce_bytes);
    let ct_b64 = base64::engine::general_purpose::STANDARD.encode(ciphertext);
    Ok(format!("aesgcm:v1:{nonce_b64}:{ct_b64}"))
}

pub fn decrypt_with_key(key: &[u8; 32], envelope: &str) -> Result<Vec<u8>, String> {
    let rest = envelope
        .strip_prefix("aesgcm:v1:")
        .ok_or_else(|| "Unsupported AES-GCM credential envelope.".to_string())?;
    let (nonce_b64, ct_b64) = rest
        .split_once(':')
        .ok_or_else(|| "Malformed AES-GCM credential envelope.".to_string())?;
    let nonce_raw = base64::engine::general_purpose::STANDARD
        .decode(nonce_b64.trim())
        .map_err(|e| format!("Invalid nonce encoding: {e}"))?;
    if nonce_raw.len() != 12 {
        return Err("Invalid AES-GCM nonce length.".to_string());
    }
    let ct_raw = base64::engine::general_purpose::STANDARD
        .decode(ct_b64.trim())
        .map_err(|e| format!("Invalid ciphertext encoding: {e}"))?;
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| format!("AES-GCM key init failed: {e}"))?;
    cipher
        .decrypt(Nonce::from_slice(&nonce_raw), ct_raw.as_ref())
        .map_err(|_| "AES-GCM decryption failed (key mismatch or tampered data).".to_string())
}

#[cfg_attr(windows, allow(dead_code))]
pub enum KeychainLookup {
    Found([u8; 32]),
    NotFound,
    Unavailable(String),
}

#[cfg(not(windows))]
fn cached_key_slot() -> &'static std::sync::Mutex<Option<[u8; 32]>> {
    use std::sync::{Mutex, OnceLock};
    static KEY: OnceLock<Mutex<Option<[u8; 32]>>> = OnceLock::new();
    KEY.get_or_init(|| Mutex::new(None))
}

#[cfg(not(windows))]
pub fn os_master_key(require_existing: bool) -> Result<[u8; 32], String> {
    // Held while resolving so two first-time saves cannot each create a different key.
    let mut slot = cached_key_slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(k) = *slot {
        return Ok(k);
    }
    let key_path = crate::db::resolve_data_dir().join(".vault.key");
    let resolved = resolve_master_key_with_backend(
        &key_path,
        require_existing,
        try_keychain_get,
        try_keychain_set,
    )?;
    *slot = Some(resolved);
    Ok(resolved)
}

#[cfg_attr(windows, allow(dead_code))]
pub fn decode_key_b64(raw: &str) -> Option<[u8; 32]> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw.trim())
        .ok()?;
    if bytes.len() == 32 {
        let mut arr = [0u8; 32];
        arr.copy_from_slice(&bytes);
        Some(arr)
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
fn try_keychain_get() -> KeychainLookup {
    let out = match std::process::Command::new("/usr/bin/security")
        .args([
            "find-generic-password",
            "-s",
            "com.zetbros.zeto",
            "-a",
            "vault-master-key-v1",
            "-w",
        ])
        .output()
    {
        Ok(o) => o,
        Err(e) => return KeychainLookup::Unavailable(format!("Keychain command unavailable: {e}")),
    };
    if out.status.success() {
        return match decode_key_b64(&String::from_utf8_lossy(&out.stdout)) {
            Some(k) => KeychainLookup::Found(k),
            None => KeychainLookup::Unavailable("Stored macOS Keychain vault key is malformed.".into()),
        };
    }
    // Exit code 44 is errSecItemNotFound on macOS `security`.
    if out.status.code() == Some(44) {
        KeychainLookup::NotFound
    } else {
        let detail = String::from_utf8_lossy(&out.stderr).trim().to_string();
        KeychainLookup::Unavailable(if detail.is_empty() {
            format!("macOS Keychain locked or unavailable (exit {:?}).", out.status.code())
        } else {
            detail
        })
    }
}

#[cfg(target_os = "macos")]
fn try_keychain_set(key_b64: &str) -> bool {
    std::process::Command::new("/usr/bin/security")
        .args([
            "add-generic-password",
            "-U",
            "-s",
            "com.zetbros.zeto",
            "-a",
            "vault-master-key-v1",
            "-w",
            key_b64,
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn try_keychain_get() -> KeychainLookup {
    let out = match std::process::Command::new("secret-tool")
        .args([
            "lookup",
            "service",
            "com.zetbros.zeto",
            "account",
            "vault-master-key-v1",
        ])
        .output()
    {
        Ok(o) => o,
        Err(e) => return KeychainLookup::Unavailable(format!("secret-tool unavailable: {e}")),
    };
    if out.status.success() {
        let stdout = String::from_utf8_lossy(&out.stdout);
        if stdout.trim().is_empty() {
            return KeychainLookup::NotFound;
        }
        return match decode_key_b64(&stdout) {
            Some(k) => KeychainLookup::Found(k),
            None => KeychainLookup::Unavailable("Stored Secret Service vault key is malformed.".into()),
        };
    }
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let lower = stderr.to_ascii_lowercase();
    if lower.is_empty() || lower.contains("no such item") || lower.contains("not found") {
        KeychainLookup::NotFound
    } else {
        KeychainLookup::Unavailable(stderr)
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn try_keychain_set(key_b64: &str) -> bool {
    use std::io::Write;
    let Ok(mut child) = std::process::Command::new("secret-tool")
        .args([
            "store",
            "--label=Zeto Credential Vault Key",
            "service",
            "com.zetbros.zeto",
            "account",
            "vault-master-key-v1",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(key_b64.as_bytes());
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
}

#[cfg_attr(windows, allow(dead_code))]
pub fn write_fallback_key_exclusive(key_path: &std::path::Path, key_b64: &str) -> Result<(), String> {
    use std::io::Write;
    if let Some(parent) = key_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create vault directory: {e}"))?;
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(key_path)
        .map_err(|e| format!("Failed to create fallback vault key file securely: {e}"))?;
    file.write_all(key_b64.as_bytes())
        .map_err(|e| format!("Failed to write fallback vault key file: {e}"))?;
    file.sync_all()
        .map_err(|e| format!("Failed to flush fallback vault key file: {e}"))?;
    Ok(())
}

#[cfg_attr(windows, allow(dead_code))]
pub fn resolve_master_key_with_backend<G, S>(
    key_path: &std::path::Path,
    require_existing: bool,
    get_key: G,
    set_key: S,
) -> Result<[u8; 32], String>
where
    G: FnOnce() -> KeychainLookup,
    S: FnOnce(&str) -> bool,
{
    let keyring_state = get_key();
    if let KeychainLookup::Found(k) = keyring_state {
        return Ok(k);
    }

    // Never overwrite or replace an existing fallback key file (even if unreadable or corrupt).
    if key_path.exists() {
        let raw = std::fs::read_to_string(key_path).map_err(|e| {
            format!("Fallback vault key exists but could not be read (existing credentials preserved): {e}")
        })?;
        return decode_key_b64(&raw).ok_or_else(|| {
            "Fallback vault key file is corrupted. Restore it or unlock your OS keyring before continuing.".to_string()
        });
    }

    if let KeychainLookup::Unavailable(reason) = keyring_state {
        return Err(format!(
            "OS credential keyring is locked or unavailable ({reason}). Unlock your keyring and retry so existing credentials are preserved."
        ));
    }

    if require_existing {
        return Err(
            "Vault master key is missing while encrypted credentials exist. Restore your OS keyring entry or .vault.key before unlocking.".to_string(),
        );
    }

    let mut fresh = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut fresh);
    let b64 = base64::engine::general_purpose::STANDARD.encode(fresh);
    if set_key(&b64) {
        return Ok(fresh);
    }
    write_fallback_key_exclusive(key_path, &b64)?;
    Ok(fresh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_existing_credentials_when_keyring_unavailable_or_corrupt() {
        let dir = std::env::temp_dir().join(format!("zeto-vault-key-{}", uuid::Uuid::new_v4().simple()));
        let key_path = dir.join(".vault.key");

        // 1. Keyring unavailable with no fallback key must refuse to create a fresh key.
        let err_unavail = resolve_master_key_with_backend(
            &key_path,
            false,
            || KeychainLookup::Unavailable("keyring locked".into()),
            |_| true,
        )
        .unwrap_err();
        assert!(err_unavail.contains("locked or unavailable"));
        assert!(!key_path.exists());

        // 2. Missing key when encrypted records already exist must refuse to rotate.
        let err_missing = resolve_master_key_with_backend(
            &key_path,
            true,
            || KeychainLookup::NotFound,
            |_| false,
        )
        .unwrap_err();
        assert!(err_missing.contains("missing while encrypted credentials exist"));
        assert!(!key_path.exists());

        // 3. First use creates fallback file exclusively and returns consistent key on restore.
        let k1 = resolve_master_key_with_backend(
            &key_path,
            false,
            || KeychainLookup::NotFound,
            |_| false,
        )
        .expect("initial fallback key");
        assert!(key_path.exists());
        let k2 = resolve_master_key_with_backend(
            &key_path,
            true,
            || KeychainLookup::Unavailable("daemon stopped".into()),
            |_| false,
        )
        .expect("existing fallback key still usable");
        assert_eq!(k1, k2);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // 4. Corrupt fallback file must error and never be overwritten.
        std::fs::write(&key_path, "not-valid-base64").unwrap();
        let err_corrupt = resolve_master_key_with_backend(
            &key_path,
            false,
            || KeychainLookup::NotFound,
            |_| false,
        )
        .unwrap_err();
        assert!(err_corrupt.contains("corrupted"));
        assert_eq!(std::fs::read_to_string(&key_path).unwrap(), "not-valid-base64");

        // 5. Restored OS keyring returns the original key cleanly.
        let restored = resolve_master_key_with_backend(
            &key_path,
            true,
            || KeychainLookup::Found(k1),
            |_| false,
        )
        .expect("restored keyring");
        assert_eq!(restored, k1);

        let _ = std::fs::remove_dir_all(dir);
    }
}
