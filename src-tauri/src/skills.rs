use chrono::Utc;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::process::Command;

mod builtin_core;
mod registry;

pub use self::builtin_core::{
    format_core_skills_index, get_any_skill, is_builtin_core_skill, list_all_skills_summary,
    list_builtin_core_skills, read_skill_reference,
};
pub use self::registry::{
    create_mcp_server, delete_custom_skill, delete_mcp_server, enrich_mcp_servers_with_pool,
    format_mcp_status_block, get_custom_skill, is_mcp_server, is_native_skill_plugin,
    is_ref_in_list, list_custom_skills, list_custom_skills_summary, list_mcp_servers_summary,
    list_plugins_and_mcp, parse_skill_file, resolve_mcp_server, save_custom_skill,
    save_hierarchical_skill, save_skill_from_file,
};
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[cfg(windows)]
mod win32_enumerate {
    use serde_json::{json, Value};

    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    type EnumWindowsProc = unsafe extern "system" fn(hwnd: isize, lparam: isize) -> i32;

    extern "system" {
        fn EnumWindows(lpEnumFunc: EnumWindowsProc, lParam: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn GetWindowTextLengthW(hwnd: isize) -> i32;
        fn GetWindowTextW(hwnd: isize, lpString: *mut u16, nMaxCount: i32) -> i32;
        fn GetWindowRect(hwnd: isize, lpRect: *mut Rect) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, lpdwProcessId: *mut u32) -> u32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn ShowWindow(hwnd: isize, nCmdShow: i32) -> i32;
        fn keybd_event(bVk: u8, bScan: u8, dwFlags: u32, dwExtraInfo: usize);
    }

    unsafe extern "system" fn enum_cb(hwnd: isize, lparam: isize) -> i32 {
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return 1;
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if copied <= 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&buf[..copied as usize]).trim().to_string();
        if title.is_empty()
            || title == "Program Manager"
            || title == "Windows Input Experience"
            || title == "Default IME"
            || title == "MSCTFIME UI"
            || title.ends_with("-siw")
        {
            return 1;
        }
        let mut r = Rect::default();
        if GetWindowRect(hwnd, &mut r) == 0 {
            return 1;
        }
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        if w < 40 || h < 40 {
            return 1;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let list = &mut *(lparam as *mut Vec<Value>);
        list.push(json!({
            "hwnd": hwnd,
            "pid": pid,
            "title": title,
            "x": r.left,
            "y": r.top,
            "width": w,
            "height": h
        }));
        if list.len() >= 40 {
            return 0;
        }
        1
    }

    pub fn list_visible_windows() -> Vec<Value> {
        let mut items: Vec<Value> = Vec::new();
        unsafe {
            EnumWindows(enum_cb, (&mut items as *mut Vec<Value>) as isize);
        }
        items
    }

    pub fn focus_window_by_title(query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return false;
        }
        for w in list_visible_windows() {
            let title = w.get("title").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
            if title.contains(&q) {
                if let Some(hwnd) = w.get("hwnd").and_then(|v| v.as_i64()) {
                    unsafe {
                        ShowWindow(hwnd as isize, 9); // SW_RESTORE
                        SetForegroundWindow(hwnd as isize);
                    }
                    return true;
                }
            }
        }
        false
    }

    pub fn trigger_voice_typing() -> bool {
        const VK_LWIN: u8 = 0x5B;
        const VK_H: u8 = 0x48;
        const KEYEVENTF_KEYUP: u32 = 0x0002;
        unsafe {
            keybd_event(VK_LWIN, 0, 0, 0);
            keybd_event(VK_H, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(35));
            keybd_event(VK_H, 0, KEYEVENTF_KEYUP, 0);
            keybd_event(VK_LWIN, 0, KEYEVENTF_KEYUP, 0);
        }
        true
    }
}

#[cfg(windows)]
mod win32_input;

pub fn trigger_voice_typing() -> bool {
    #[cfg(windows)]
    {
        win32_enumerate::trigger_voice_typing()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn list_windows() -> Value {
    #[cfg(windows)]
    {
        let arr = win32_enumerate::list_visible_windows();
        json!({ "ok": true, "count": arr.len(), "windows": arr })
    }
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("osascript")
            .args([
                "-e",
                "tell application \"System Events\" to get name of every process whose visible is true",
            ])
            .output();
        let arr: Vec<Value> = match out {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
                .split(',')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .enumerate()
                .map(|(idx, name)| json!({ "hwnd": idx + 1, "title": name }))
                .collect(),
            _ => Vec::new(),
        };
        json!({ "ok": true, "count": arr.len(), "windows": arr })
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let out = Command::new("wmctrl").arg("-l").output();
        let arr: Vec<Value> = match out {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter_map(|line| {
                    let mut parts = line.splitn(4, char::is_whitespace);
                    let id = parts.next()?.trim();
                    let _desk = parts.next()?;
                    let _host = parts.next()?;
                    let title = parts.next()?.trim();
                    if title.is_empty() { None } else { Some(json!({ "hwnd": id, "title": title })) }
                })
                .collect(),
            _ => Vec::new(),
        };
        json!({ "ok": true, "count": arr.len(), "windows": arr })
    }
}

pub fn read_screen_elements(window_title: Option<&str>) -> Value {
    #[cfg(not(windows))]
    {
        let _ = window_title;
        return json!({
            "ok": false,
            "elements": [],
            "error": "UI Automation element reading is currently implemented for Windows; use capture_desktop_screenshot on macOS/Linux."
        });
    }
    #[cfg(windows)]
    {
    let target = window_title.unwrap_or("").trim().replace('\'', "''");
    let script = format!(
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
         Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes; \
         $root = [System.Windows.Automation.AutomationElement]::RootElement; \
         $win = $null; \
         if ('{target}' -ne '') {{ \
           $children = $root.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition); \
           foreach ($c in $children) {{ \
             $n = $c.Current.Name; \
             if ($n -and $n.IndexOf('{target}', [System.StringComparison]::OrdinalIgnoreCase) -ge 0) {{ $win = $c; break }} \
           }} \
         }}; \
         if ($win -eq $null) {{ \
           $f = [System.Windows.Automation.AutomationElement]::FocusedElement; \
           if ($f -ne $null) {{ \
             $cur = $f; \
             while ($cur -ne $null) {{ \
               try {{ \
                 $p = [System.Windows.Automation.TreeWalker]::RawViewWalker.GetParent($cur); \
                 if ($p -eq $null -or $p -eq $root) {{ $win = $cur; break }} \
                 $cur = $p; \
               }} catch {{ break }} \
             }} \
           }} \
         }}; \
         if ($win -eq $null) {{ \
           @{{ ok = $false; error = 'No accessible active or matching window found on current desktop'; elements = @() }} | ConvertTo-Json -Compress; exit 0 \
         }}; \
         $all = $win.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition); \
         $els = New-Object System.Collections.ArrayList; \
         foreach ($el in $all) {{ \
           if ($els.Count -ge 65) {{ break }}; \
           try {{ \
             $cur = $el.Current; \
             if ($cur.IsOffscreen) {{ continue }}; \
             $name = ($cur.Name -replace '[\\x00-\\x1F\\x7F]+', ' ').Trim(); \
             if ([string]::IsNullOrWhiteSpace($name)) {{ continue }}; \
             $rect = $cur.BoundingRectangle; \
             if ($rect.Width -le 1 -or $rect.Height -le 1) {{ continue }}; \
             $ct = $cur.ControlType.ProgrammaticName -replace '^ControlType\\.',''; \
             [void]$els.Add([pscustomobject]@{{ \
               name = $name.Substring(0, [Math]::Min(140, $name.Length)); \
               controlType = $ct; \
               x = [int]($rect.X + $rect.Width / 2); \
               y = [int]($rect.Y + $rect.Height / 2); \
               width = [int]$rect.Width; \
               height = [int]$rect.Height \
             }}); \
           }} catch {{}} \
         }}; \
         $winName = ($win.Current.Name -replace '[\\x00-\\x1F\\x7F]+', ' ').Trim(); \
         @{{ ok = $true; windowTitle = $winName; count = $els.Count; elements = $els }} | ConvertTo-Json -Depth 4 -Compress"
    );
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoLogo", "-NoProfile", "-Command", &script]);
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(out) => {
            let raw = String::from_utf8_lossy(&out.stdout);
            let clean = raw.trim_start_matches('\u{feff}').trim();
            if clean.is_empty() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                json!({ "ok": false, "elements": [], "error": if err.is_empty() { "No UI Automation output".into() } else { err } })
            } else {
                let sanitized = sanitize_json_control_chars(clean);
                serde_json::from_str::<Value>(&sanitized)
                    .unwrap_or_else(|e| json!({ "ok": false, "elements": [], "error": e.to_string() }))
            }
        }
        Err(e) => json!({ "ok": false, "elements": [], "error": e.to_string() }),
    }
    }
}

/// Escapes or replaces unescaped ASCII control characters (U+0000..=U+001F)
/// inside JSON string literals so `serde_json::from_str` does not fail on raw
/// PowerShell `ConvertTo-Json` / Win32 UI Automation output.
fn sanitize_json_control_chars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_str = false;
    let mut escaped = false;
    for ch in input.chars() {
        if in_str {
            if escaped {
                out.push(ch);
                escaped = false;
                continue;
            }
            match ch {
                '\\' => {
                    out.push('\\');
                    escaped = true;
                }
                '"' => {
                    out.push('"');
                    in_str = false;
                }
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) <= 0x1F || c == '\x7F' => out.push(' '),
                c => out.push(c),
            }
        } else {
            if ch == '"' {
                in_str = true;
                out.push('"');
            } else if (ch as u32) <= 0x1F && !matches!(ch, '\n' | '\r' | '\t') {
                continue;
            } else {
                out.push(ch);
            }
        }
    }
    out
}

pub fn temp_screenshots_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("Zeto").join("screenshots");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn prune_temp_screenshots() {
    const MAX_PICS: usize = 100;
    const MAX_AGE_SECS: u64 = 10 * 24 * 60 * 60; // 10 days

    let dir = temp_screenshots_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    let mut kept: Vec<(std::path::PathBuf, std::time::SystemTime)> = Vec::new();

    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
            continue;
        }
        let mtime = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(std::time::UNIX_EPOCH);
        let too_old = now
            .duration_since(mtime)
            .map(|d| d.as_secs() >= MAX_AGE_SECS)
            .unwrap_or(false);
        if too_old {
            let _ = std::fs::remove_file(&path);
        } else {
            kept.push((path, mtime));
        }
    }

    if kept.len() > MAX_PICS {
        // Sort newest first, delete everything beyond MAX_PICS
        kept.sort_by(|a, b| b.1.cmp(&a.1));
        for (path, _) in kept.into_iter().skip(MAX_PICS) {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn capture_desktop_screenshot(_artifacts_dir: &Path) -> Value {
    let dir = temp_screenshots_dir();
    let ts = chrono::Utc::now().timestamp_millis();
    let out_path = dir.join(format!("desktop-{ts}.png"));

    #[cfg(windows)]
    let out_res = {
        let escaped = out_path.to_string_lossy().replace('\'', "''");
        let script = format!(
            "Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class ZetoDpi {{ [DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware(); [DllImport(\"user32.dll\")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v); }}'; \
             try {{ [ZetoDpi]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null }} catch {{ try {{ [ZetoDpi]::SetProcessDPIAware() | Out-Null }} catch {{}} }}; \
             Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
             $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; \
             $bmp = New-Object System.Drawing.Bitmap($b.Width, $b.Height); \
             $g = [System.Drawing.Graphics]::FromImage($bmp); \
             $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); \
             $bmp.Save('{escaped}', [System.Drawing.Imaging.ImageFormat]::Png); \
             $g.Dispose(); $bmp.Dispose();"
        );
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoLogo", "-NoProfile", "-Command", &script]);
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.output()
    };

    #[cfg(target_os = "macos")]
    let out_res = Command::new("screencapture")
        .args(["-x", out_path.to_string_lossy().as_ref()])
        .output();

    #[cfg(all(unix, not(target_os = "macos")))]
    let out_res = {
        let p = out_path.to_string_lossy().to_string();
        Command::new("grim")
            .arg(&p)
            .output()
            .or_else(|_| Command::new("scrot").arg(&p).output())
            .or_else(|_| Command::new("gnome-screenshot").args(["-f", &p]).output())
            .or_else(|_| Command::new("import").args(["-window", "root", &p]).output())
    };

    match out_res {
        Ok(out) if out.status.success() && out_path.exists() => {
            prune_temp_screenshots();
            json!({
                "ok": true,
                "filePath": out_path.to_string_lossy().to_string(),
                "url": format!("/api/docs/desktop-{ts}.png")
            })
        }
        Ok(out) => json!({
            "ok": false,
            "error": String::from_utf8_lossy(&out.stderr).to_string()
        }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

pub fn computer_action(
    action: &str,
    x: Option<i32>,
    y: Option<i32>,
    text: Option<&str>,
    window_title: Option<&str>,
    permission_level: &str,
) -> Value {
    let level = crate::permissions::PermissionLevel::parse(permission_level);
    if let Err(err) = crate::permissions::check_tool("computer_action", level) {
        return json!({
            "ok": false,
            "blocked": true,
            "error": err
        });
    }

    #[cfg(target_os = "macos")]
    {
        let _ = (x, y);
        return match action {
            "focus_window" => {
                let title = window_title
                    .or(text)
                    .unwrap_or("")
                    .replace('\\', "\\\\")
                    .replace('"', "\\\"");
                if title.is_empty() {
                    return json!({ "ok": false, "error": "window_title is required for focus_window." });
                }
                match Command::new("osascript")
                    .args(["-e", &format!("tell application \"{title}\" to activate")])
                    .output()
                {
                    Ok(o) if o.status.success() => json!({ "ok": true, "action": "focus_window", "window": title }),
                    Ok(o) => json!({ "ok": false, "error": String::from_utf8_lossy(&o.stderr).trim().to_string() }),
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                }
            }
            "type" => {
                let raw = text.unwrap_or("").replace('\\', "\\\\").replace('"', "\\\"");
                if raw.is_empty() {
                    return json!({ "ok": false, "error": "text is required for type actions." });
                }
                match Command::new("osascript")
                    .args(["-e", &format!("tell application \"System Events\" to keystroke \"{raw}\"")])
                    .output()
                {
                    Ok(o) if o.status.success() => json!({ "ok": true, "action": "type" }),
                    Ok(o) => json!({ "ok": false, "error": String::from_utf8_lossy(&o.stderr).trim().to_string() }),
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                }
            }
            other => json!({
                "ok": false,
                "error": format!("Desktop action '{other}' is not supported natively on macOS yet (supported: focus_window, type).")
            }),
        };
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        return match action {
            "click" | "double_click" | "right_click" => {
                let (Some(px), Some(py)) = (x, y) else {
                    return json!({ "ok": false, "error": "x and y coordinates are required for click actions." });
                };
                let btn = if action == "right_click" { "3" } else { "1" };
                let mut cmd = Command::new("xdotool");
                cmd.args(["mousemove", &px.to_string(), &py.to_string(), "click"]);
                if action == "double_click" {
                    cmd.args(["--repeat", "2", btn]);
                } else {
                    cmd.arg(btn);
                }
                match cmd.output() {
                    Ok(o) if o.status.success() => json!({ "ok": true, "action": action }),
                    Ok(o) => json!({ "ok": false, "error": String::from_utf8_lossy(&o.stderr).trim().to_string() }),
                    Err(e) => json!({ "ok": false, "error": format!("xdotool required on Linux for click actions: {e}") }),
                }
            }
            "type" => {
                let raw = text.unwrap_or("");
                if raw.is_empty() {
                    return json!({ "ok": false, "error": "text is required for type actions." });
                }
                match Command::new("xdotool").args(["type", "--clearmodifiers", raw]).output() {
                    Ok(o) if o.status.success() => json!({ "ok": true, "action": "type" }),
                    Ok(o) => json!({ "ok": false, "error": String::from_utf8_lossy(&o.stderr).trim().to_string() }),
                    Err(e) => json!({ "ok": false, "error": format!("xdotool required on Linux for type actions: {e}") }),
                }
            }
            "focus_window" => {
                let title = window_title.or(text).unwrap_or("");
                if title.is_empty() {
                    return json!({ "ok": false, "error": "window_title is required for focus_window." });
                }
                match Command::new("wmctrl").args(["-a", title]).output() {
                    Ok(o) if o.status.success() => json!({ "ok": true, "action": "focus_window", "window": title }),
                    Ok(o) => json!({ "ok": false, "error": String::from_utf8_lossy(&o.stderr).trim().to_string() }),
                    Err(e) => json!({ "ok": false, "error": format!("wmctrl required on Linux for focus_window: {e}") }),
                }
            }
            other => json!({
                "ok": false,
                "error": format!("Unsupported computer_action on Linux: {other}.")
            }),
        };
    }

    #[cfg(windows)]
    {
    if matches!(action, "click" | "double_click" | "right_click") {
        let (Some(px), Some(py)) = (x, y) else {
            return json!({ "ok": false, "error": "x and y coordinates are required for click actions." });
        };
        return match win32_input::perform_mouse_click(action, px, py) {
            Ok(()) => json!({ "ok": true, "action": action, "x": px, "y": py }),
            Err(err) => json!({ "ok": false, "action": action, "x": px, "y": py, "error": err }),
        };
    }

    let script = match action {
        "type" | "hotkey" => {
            let raw = text.unwrap_or("");
            if raw.is_empty() {
                return json!({ "ok": false, "error": "text is required for type/hotkey actions." });
            }
            let escaped = raw.replace('\'', "''");
            format!(
                "Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.SendKeys]::SendWait('{escaped}')"
            )
        }
        "focus_window" => {
            let title = window_title.or(text).unwrap_or("");
            if title.is_empty() {
                return json!({ "ok": false, "error": "window_title is required for focus_window." });
            }
            if win32_enumerate::focus_window_by_title(title) {
                return json!({ "ok": true, "action": "focus_window", "window": title });
            }
            let escaped = title.replace('\'', "''");
            format!(
                "$ws = New-Object -ComObject WScript.Shell; $ok = $ws.AppActivate('{escaped}'); if (-not $ok) {{ throw 'Window not found' }}"
            )
        }
        other => {
            return json!({ "ok": false, "error": format!("Unsupported computer_action: {other}. Use click, double_click, right_click, type, hotkey, or focus_window.") });
        }
    };

    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoLogo", "-NoProfile", "-Command", &script]);
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(out) if out.status.success() => json!({ "ok": true, "action": action }),
        Ok(out) => json!({
            "ok": false,
            "action": action,
            "error": String::from_utf8_lossy(&out.stderr).trim().to_string()
        }),
        Err(e) => json!({ "ok": false, "action": action, "error": e.to_string() }),
    }
    }
}

fn find_native_browser_exe() -> Option<String> {
    crate::browser::find_chromium_binary().map(|(_, path)| path)
}

fn check_ip_public(ip: std::net::IpAddr) -> Result<(), String> {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let oct = v4.octets();
            let is_cgnat = oct[0] == 100 && (oct[1] & 0xC0) == 64;
            if v4.is_loopback()
                || v4.is_unspecified()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_broadcast()
                || v4.is_documentation()
                || is_cgnat
            {
                return Err(format!("Blocked non-public IPv4 address '{v4}'."));
            }
            Ok(())
        }
        std::net::IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return check_ip_public(std::net::IpAddr::V4(v4));
            }
            let seg0 = v6.segments()[0];
            let is_ula = (seg0 & 0xFE00) == 0xFC00;
            let is_ll = (seg0 & 0xFFC0) == 0xFE80;
            if v6.is_loopback() || v6.is_unspecified() || v6.is_multicast() || is_ula || is_ll {
                return Err(format!("Blocked non-public IPv6 address '{v6}'."));
            }
            Ok(())
        }
    }
}

pub fn validate_public_http_url(url: &str) -> Result<reqwest::Url, String> {
    use std::net::ToSocketAddrs;
    let trimmed = url.trim();
    let parsed = reqwest::Url::parse(trimmed).map_err(|e| format!("Invalid URL '{trimmed}': {e}"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(format!("Blocked URL scheme '{other}'. Only http:// and https:// are allowed.")),
    }
    let Some(host) = parsed.host_str() else {
        return Err("URL is missing a host.".to_string());
    };
    let hl = host.trim_matches(['[', ']']).to_ascii_lowercase();
    if hl == "localhost" || hl.ends_with(".localhost") || hl.ends_with(".local") || hl == "::1" || hl == "0.0.0.0" {
        return Err(format!("Blocked loopback/local host '{host}'."));
    }
    if let Ok(ip) = hl.parse::<std::net::IpAddr>() {
        check_ip_public(ip)?;
    } else if let Some(port) = parsed.port_or_known_default() {
        if let Ok(addrs) = (hl.as_str(), port).to_socket_addrs() {
            for addr in addrs {
                check_ip_public(addr.ip())?;
            }
        }
    }
    Ok(parsed)
}

pub fn build_safe_public_http_client(timeout_secs: u64) -> reqwest::Client {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("Too many redirects.");
        }
        if let Err(reason) = validate_public_http_url(attempt.url().as_str()) {
            return attempt.error(reason);
        }
        attempt.follow()
    });
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .redirect(policy)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

pub fn strip_html_to_text(html: &str) -> (String, String) {
    let title = regex::Regex::new(r"(?is)<title[^>]*>(.*?)</title>")
        .ok()
        .and_then(|re| re.captures(html))
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str().trim().to_string())
        .unwrap_or_default();

    let mut out = String::with_capacity(html.len().min(16_384));
    let mut in_tag = false;
    let mut skip_block = false;
    let mut tag_buf = String::new();
    for ch in html.chars() {
        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
            continue;
        }
        if ch == '>' && in_tag {
            in_tag = false;
            let t = tag_buf.trim().to_lowercase();
            if t.starts_with("script") || t.starts_with("style") || t.starts_with("noscript") {
                skip_block = true;
            } else if t.starts_with("/script") || t.starts_with("/style") || t.starts_with("/noscript") {
                skip_block = false;
            } else if t.starts_with("p") || t.starts_with("div") || t.starts_with("br") || t.starts_with("li") || t.starts_with("h") || t.starts_with("tr") {
                out.push('\n');
            }
            continue;
        }
        if in_tag {
            if tag_buf.len() < 32 {
                tag_buf.push(ch);
            }
            continue;
        }
        if !skip_block {
            out.push(ch);
            if out.len() >= 16_000 {
                break;
            }
        }
    }

    let cleaned = out
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    (title, cleaned)
}

pub fn browser_render_dom(url: &str) -> Value {
    if let Err(reason) = validate_public_http_url(url) {
        return json!({ "ok": false, "url": url, "error": reason });
    }
    let Some(exe) = find_native_browser_exe() else {
        return json!({ "ok": false, "error": "No native Edge or Chrome binary found." });
    };
    let mut cmd = Command::new(&exe);
    cmd.args([
        "--headless=new",
        "--disable-gpu",
        "--virtual-time-budget=4000",
        "--dump-dom",
        url,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(out) if out.status.success() => {
            let html = String::from_utf8_lossy(&out.stdout).to_string();
            let (title, text) = strip_html_to_text(&html);
            json!({
                "ok": true,
                "url": url,
                "title": title,
                "text": text.chars().take(12_000).collect::<String>(),
                "engine": "native-chromium-headless"
            })
        }
        Ok(out) => json!({
            "ok": false,
            "url": url,
            "error": String::from_utf8_lossy(&out.stderr).trim().to_string()
        }),
        Err(e) => json!({ "ok": false, "url": url, "error": e.to_string() }),
    }
}

pub fn browser_screenshot(_artifacts_dir: &Path, url: &str) -> Value {
    if let Err(reason) = validate_public_http_url(url) {
        return json!({ "ok": false, "url": url, "error": reason });
    }
    let Some(exe) = find_native_browser_exe() else {
        return json!({ "ok": false, "error": "No native Edge or Chrome binary found." });
    };
    let dir = temp_screenshots_dir();
    let ts = chrono::Utc::now().timestamp_millis();
    let out_path = dir.join(format!("web-{ts}.png"));
    let mut cmd = Command::new(&exe);
    cmd.args([
        "--headless=new",
        "--disable-gpu",
        "--window-size=1440,900",
        "--virtual-time-budget=4000",
        &format!("--screenshot={}", out_path.to_string_lossy()),
        url,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(out) if out.status.success() && out_path.exists() => {
            prune_temp_screenshots();
            json!({
                "ok": true,
                "url": url,
                "filePath": out_path.to_string_lossy().to_string(),
                "artifactUrl": format!("/api/docs/web-{ts}.png")
            })
        }
        Ok(out) => json!({
            "ok": false,
            "url": url,
            "error": String::from_utf8_lossy(&out.stderr).trim().to_string()
        }),
        Err(e) => json!({ "ok": false, "url": url, "error": e.to_string() }),
    }
}

pub fn build_render_preview_html(code: &str, kind: &str, theme: &str, width: u32, height: u32) -> String {
    let is_light = theme.eq_ignore_ascii_case("light");
    let bg = if is_light { "#ffffff" } else { "#1c1c1e" };
    let bg_card = if is_light { "#f4f7f5" } else { "#232326" };
    let ink = if is_light { "#122226" } else { "#ececec" };
    let muted = if is_light { "#708287" } else { "#8b8b95" };
    let border = if is_light { "rgba(16,40,44,0.12)" } else { "rgba(255,255,255,0.12)" };
    let accent = if is_light { "#006875" } else { "#22c5d4" };
    let trimmed = code.trim();
    let lower = trimmed.to_ascii_lowercase();
    let has_doc = lower.starts_with("<!doctype") || lower.contains("<html");
    let err_trap = "<script>(function(){var e=[];window.addEventListener('error',function(ev){var m=String(ev.message||ev.error||'Error');console.error('ZETO_PREVIEW_JSERR:'+m);e.push(m);});window.addEventListener('unhandledrejection',function(ev){var m=String(ev.reason||'Rejection');console.error('ZETO_PREVIEW_JSERR:'+m);e.push(m);});var orig=console.error;console.error=function(){try{orig.apply(console,arguments);}catch(_){}};})();</script>";
    if has_doc {
        if let Some(idx) = lower.find("<head>") {
            let mut out = String::with_capacity(trimmed.len() + err_trap.len());
            out.push_str(&trimmed[..idx + 6]);
            out.push_str(err_trap);
            out.push_str(&trimmed[idx + 6..]);
            return out;
        }
        return format!("{err_trap}{trimmed}");
    }
    let is_svg = kind.eq_ignore_ascii_case("svg") || lower.starts_with("<svg");
    // Pin the stage explicitly to (width x height) at (0,0) because Windows --headless=new
    // enforces a ~500px minimum layout viewport while --screenshot clips to --window-size.
    let stage_style = if is_svg {
        format!(
            "position:fixed;top:0;left:0;width:{width}px;height:{height}px;padding:10px;display:grid;place-items:center;overflow:hidden;background:var(--bg-canvas);"
        )
    } else {
        format!(
            "position:fixed;top:0;left:0;width:{width}px;height:{height}px;padding:12px;overflow:hidden;background:var(--bg-canvas);"
        )
    };
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"/>{err_trap}<style>\
         :root{{--bg-canvas:{bg};--bg-card:{bg_card};--bg-surface:{bg_card};--ink:{ink};--ink-muted:{muted};--border:{border};--accent:{accent};--green:#3dd68c;--red:#f2747c;--blue:#3b82f6;--orange:#f0b44c;--purple:#a855f7;}}\
         *{{box-sizing:border-box;}}\
         html,body{{margin:0;padding:0;overflow:hidden;background:var(--bg-canvas);color:var(--ink);font-family:'Segoe UI',system-ui,sans-serif;}}\
         #__zeto_stage{{{stage_style}}}\
         svg{{display:block;max-width:100%;max-height:100%;width:auto;height:auto;}}\
         </style></head><body><div id=\"__zeto_stage\">{trimmed}</div></body></html>"
    )
}

/// Opt-in self-check renderer: renders an inline html/svg/widget snippet via headless Chromium
/// at chat width, capturing a PNG screenshot and any console/JS errors.
pub fn render_preview_snippet(
    artifacts_dir: &Path,
    code: &str,
    kind: &str,
    width: u32,
    height: u32,
    theme: &str,
) -> Value {
    let Some((_, exe)) = crate::browser::find_chromium_binary() else {
        return json!({
            "ok": false,
            "error": "No Chromium-based browser (Edge/Chrome/Brave) found for render_preview."
        });
    };
    let w = width.clamp(240, 1400);
    let h = height.clamp(100, 1600);
    let _ = fs::create_dir_all(artifacts_dir);
    let ts = Utc::now().timestamp_millis();
    let html_path = artifacts_dir.join(format!("preview-{ts}.html"));
    let png_path = artifacts_dir.join(format!("preview-{ts}.png"));
    let wrapped = build_render_preview_html(code, kind, theme, w, h);
    if let Err(e) = fs::write(&html_path, wrapped) {
        return json!({ "ok": false, "error": format!("Failed to write preview HTML: {e}") });
    }
    let file_url = format!(
        "file:///{}",
        html_path.to_string_lossy().replace('\\', "/").trim_start_matches('/')
    );
    let mut cmd = Command::new(&exe);
    cmd.args([
        "--headless=new",
        "--disable-gpu",
        "--no-sandbox",
        "--hide-scrollbars",
        "--force-device-scale-factor=1",
        "--enable-logging=stderr",
        "--v=0",
        &format!("--window-size={w},{h}"),
        "--virtual-time-budget=1200",
        &format!("--screenshot={}", png_path.to_string_lossy()),
        &file_url,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output();
    let _ = fs::remove_file(&html_path);
    match out {
        Ok(res) if res.status.success() && png_path.exists() => {
            let stderr_text = String::from_utf8_lossy(&res.stderr);
            let mut console_errors = Vec::new();
            let mut js_errors = Vec::new();
            for line in stderr_text.lines() {
                if let Some(pos) = line.find("ZETO_PREVIEW_JSERR:") {
                    js_errors.push(line[pos + 19..].trim().to_string());
                } else if line.contains("CONSOLE") && (line.contains("Uncaught") || line.contains("ERROR")) {
                    console_errors.push(line.trim().to_string());
                }
            }
            let byte_size = fs::metadata(&png_path).map(|m| m.len()).unwrap_or(0);
            prune_temp_screenshots();
            json!({
                "ok": true,
                "filePath": png_path.to_string_lossy().to_string(),
                "artifactUrl": format!("/api/docs/preview-{ts}.png"),
                "width": w,
                "height": h,
                "byteSize": byte_size,
                "consoleErrors": console_errors,
                "jsErrors": js_errors,
            })
        }
        Ok(res) => json!({
            "ok": false,
            "error": String::from_utf8_lossy(&res.stderr).trim().to_string(),
        }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

pub fn browser_open_url(url: &str) -> Value {
    let mut cmd = Command::new("cmd");
    cmd.args(["/C", "start", "", url]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.status() {
        Ok(st) if st.success() => json!({ "ok": true, "url": url }),
        Ok(st) => json!({ "ok": false, "url": url, "error": format!("exit {:?}", st.code()) }),
        Err(e) => json!({ "ok": false, "url": url, "error": e.to_string() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_json_control_characters_from_ui_automation() {
        let dirty = "{\"ok\":true,\"windowTitle\":\"Zeto\x01App\",\"elements\":[{\"name\":\"Line1\nLine2\t\\\"quoted\\\"\x1fEnd\",\"x\":10}]}";
        let clean = sanitize_json_control_chars(dirty);
        let parsed: Value = serde_json::from_str(&clean).expect("sanitized JSON should parse");
        assert_eq!(parsed["ok"], true);
        assert_eq!(parsed["windowTitle"], "Zeto App");
        assert_eq!(parsed["elements"][0]["name"], "Line1\nLine2\t\"quoted\" End");
        assert_eq!(parsed["elements"][0]["x"], 10);
    }
}
