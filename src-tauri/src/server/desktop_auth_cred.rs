pub const DESKTOP_CRED_TARGET: &str = "com.zetbros.zeto/desktop-auth";
pub const DESKTOP_CRED_USER: &str = "zeto-desktop";

#[cfg(windows)]
mod win_cred {
    use std::ptr;

    const CRED_TYPE_GENERIC: u32 = 1;
    const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;

    #[repr(C)]
    struct FileTime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[repr(C)]
    struct CredentialW {
        flags: u32,
        cred_type: u32,
        target_name: *mut u16,
        comment: *mut u16,
        last_written: FileTime,
        credential_blob_size: u32,
        credential_blob: *mut u8,
        persist: u32,
        attribute_count: u32,
        attributes: *mut core::ffi::c_void,
        target_alias: *mut u16,
        user_name: *mut u16,
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn CredWriteW(credential: *const CredentialW, flags: u32) -> i32;
        fn CredReadW(
            target_name: *const u16,
            cred_type: u32,
            flags: u32,
            credential: *mut *mut CredentialW,
        ) -> i32;
        fn CredDeleteW(target_name: *const u16, cred_type: u32, flags: u32) -> i32;
        fn CredFree(buffer: *mut core::ffi::c_void);
    }

    fn to_wide_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn write(target: &str, user: &str, secret: &str) -> Result<(), String> {
        let mut target_w = to_wide_nul(target);
        let mut user_w = to_wide_nul(user);
        let blob = secret.as_bytes();
        let size = u32::try_from(blob.len())
            .map_err(|_| "Token exceeds credential size limit.".to_string())?;
        if size > 2560 {
            return Err("Token exceeds Windows Credential Manager size limit.".to_string());
        }
        let cred = CredentialW {
            flags: 0,
            cred_type: CRED_TYPE_GENERIC,
            target_name: target_w.as_mut_ptr(),
            comment: ptr::null_mut(),
            last_written: FileTime {
                dw_low_date_time: 0,
                dw_high_date_time: 0,
            },
            credential_blob_size: size,
            credential_blob: blob.as_ptr() as *mut u8,
            persist: CRED_PERSIST_LOCAL_MACHINE,
            attribute_count: 0,
            attributes: ptr::null_mut(),
            target_alias: ptr::null_mut(),
            user_name: user_w.as_mut_ptr(),
        };
        let ok = unsafe { CredWriteW(&cred, 0) };
        if ok == 0 {
            return Err("Failed to save sign-in token in Windows Credential Manager.".to_string());
        }
        Ok(())
    }

    pub fn read(target: &str) -> Option<String> {
        let target_w = to_wide_nul(target);
        let mut out_ptr: *mut CredentialW = ptr::null_mut();
        let ok = unsafe { CredReadW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut out_ptr) };
        if ok == 0 || out_ptr.is_null() {
            return None;
        }
        let token = unsafe {
            let cred = &*out_ptr;
            if cred.credential_blob.is_null() || cred.credential_blob_size == 0 {
                None
            } else {
                let bytes = std::slice::from_raw_parts(
                    cred.credential_blob,
                    cred.credential_blob_size as usize,
                );
                String::from_utf8(bytes.to_vec())
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            }
        };
        unsafe { CredFree(out_ptr as *mut core::ffi::c_void) };
        token
    }

    pub fn delete(target: &str) {
        let target_w = to_wide_nul(target);
        unsafe {
            let _ = CredDeleteW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0);
        }
    }
}

pub(crate) fn store_token_named(target: &str, token: &str) -> Result<(), String> {
    let clean = token.trim();
    if clean.is_empty() {
        return Err("Sign-in token is empty.".to_string());
    }
    #[cfg(windows)]
    {
        return win_cred::write(target, DESKTOP_CRED_USER, clean);
    }
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("/usr/bin/security")
            .args([
                "add-generic-password",
                "-U",
                "-s",
                target,
                "-a",
                DESKTOP_CRED_USER,
                "-w",
                clean,
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|_| "Failed to access macOS Keychain.".to_string())?;
        return if status.success() {
            Ok(())
        } else {
            Err("Failed to save sign-in token in macOS Keychain.".to_string())
        };
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::io::Write;
        let mut child = std::process::Command::new("secret-tool")
            .args([
                "store",
                "--label=Zeto Desktop Sign-In",
                "service",
                target,
                "account",
                DESKTOP_CRED_USER,
            ])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|_| "Failed to access system keyring (secret-tool).".to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(clean.as_bytes());
        }
        let ok = child.wait().map(|s| s.success()).unwrap_or(false);
        return if ok {
            Ok(())
        } else {
            Err("Failed to save sign-in token in system keyring.".to_string())
        };
    }
}

pub(crate) fn load_token_named(target: &str) -> Option<String> {
    #[cfg(windows)]
    {
        return win_cred::read(target);
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("/usr/bin/security")
            .args([
                "find-generic-password",
                "-s",
                target,
                "-a",
                DESKTOP_CRED_USER,
                "-w",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        return String::from_utf8(out.stdout)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let out = std::process::Command::new("secret-tool")
            .args(["lookup", "service", target, "account", DESKTOP_CRED_USER])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        return String::from_utf8(out.stdout)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
    }
}

pub(crate) fn delete_token_named(target: &str) {
    #[cfg(windows)]
    {
        win_cred::delete(target);
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("/usr/bin/security")
            .args([
                "delete-generic-password",
                "-s",
                target,
                "-a",
                DESKTOP_CRED_USER,
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("secret-tool")
            .args(["clear", "service", target, "account", DESKTOP_CRED_USER])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}
