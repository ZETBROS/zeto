use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_SESSIONS: usize = 8;
const MAX_BUFFER_BYTES: usize = 128 * 1024;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

struct PtySession {
    id: String,
    name: String,
    shell: String,
    cwd: String,
    pid: Option<u32>,
    backend: &'static str,
    started_at: Instant,
    buffer: Arc<Mutex<Vec<u8>>>,
    exited: Arc<Mutex<Option<Option<i32>>>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    closer: Box<dyn FnOnce() + Send>,
}

#[derive(Clone, Default)]
pub struct PtyManager {
    sessions: Arc<Mutex<HashMap<String, PtySession>>>,
}

pub fn strip_ansi(input: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut cur_line = String::new();
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == 0x1b && i + 1 < bytes.len() {
            match bytes[i + 1] {
                b'[' => {
                    let start = i + 2;
                    i = start;
                    while i < bytes.len() && !(0x40..=0x7e).contains(&bytes[i]) {
                        i += 1;
                    }
                    if i < bytes.len() {
                        let cmd = bytes[i];
                        let params = &input[start..i];
                        // Collapse PSReadLine/TUI full-line clear & column-1 redraws cleanly.
                        if (cmd == b'K' && params == "2")
                            || (cmd == b'G' && (params.is_empty() || params == "1"))
                        {
                            cur_line.clear();
                        }
                        i += 1;
                    }
                    continue;
                }
                b']' => {
                    i += 2;
                    while i < bytes.len() {
                        if bytes[i] == 0x07 {
                            i += 1;
                            break;
                        }
                        if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                    continue;
                }
                _ => {
                    i += 2;
                    continue;
                }
            }
        }
        if bytes[i] == b'\r' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                lines.push(std::mem::take(&mut cur_line));
                i += 2;
            } else {
                // Standalone carriage return overwrites the current line (collapses
                // progressive ConPTY PSReadLine echo fragments like `$e\r$env:ZET\r...`).
                cur_line.clear();
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'\n' {
            lines.push(std::mem::take(&mut cur_line));
            i += 1;
            continue;
        }
        if let Some(ch) = input[i..].chars().next() {
            cur_line.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    if !cur_line.is_empty() || input.ends_with('\n') {
        if !cur_line.is_empty() {
            lines.push(cur_line);
        }
        if input.ends_with('\n') {
            return format!("{}\n", lines.join("\n"));
        }
    }
    lines.join("\n")
}

fn append_ring(buf: &Arc<Mutex<Vec<u8>>>, chunk: &[u8]) {
    if chunk.is_empty() {
        return;
    }
    let mut b = buf.lock().unwrap_or_else(|e| e.into_inner());
    b.extend_from_slice(chunk);
    if b.len() > MAX_BUFFER_BYTES {
        let mut drop_n = b.len() - MAX_BUFFER_BYTES;
        // Advance past UTF-8 continuation bytes (0b10xx_xxxx) to preserve char boundaries.
        while drop_n < b.len() && (b[drop_n] & 0xC0) == 0x80 {
            drop_n += 1;
        }
        b.drain(0..drop_n);
    }
}

fn drain_buffer(buf: &Arc<Mutex<Vec<u8>>>, raw: bool) -> String {
    let data = {
        let mut b = buf.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *b)
    };
    let s = String::from_utf8_lossy(&data).to_string();
    if raw {
        s
    } else {
        strip_ansi(&s)
    }
}

fn default_shell() -> String {
    #[cfg(windows)]
    {
        "powershell.exe".to_string()
    }
    #[cfg(not(windows))]
    {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string())
    }
}

#[cfg(windows)]
mod win_conpty {
    use super::*;
    use std::ffi::c_void;
    use std::fs::File;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;

    type HANDLE = *mut c_void;
    type HPCON = *mut c_void;
    type BOOL = i32;
    type DWORD = u32;
    type HRESULT = i32;

    const HANDLE_FLAG_INHERIT: DWORD = 0x00000001;
    const EXTENDED_STARTUPINFO_PRESENT: DWORD = 0x00080000;
    const PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE: usize = 0x00020016;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct COORD {
        x: i16,
        y: i16,
    }

    #[repr(C)]
    struct STARTUPINFOW {
        cb: DWORD,
        lp_reserved: *mut u16,
        lp_desktop: *mut u16,
        lp_title: *mut u16,
        dw_x: DWORD,
        dw_y: DWORD,
        dw_x_size: DWORD,
        dw_y_size: DWORD,
        dw_x_count_chars: DWORD,
        dw_y_count_chars: DWORD,
        dw_fill_attribute: DWORD,
        dw_flags: DWORD,
        w_show_window: u16,
        cb_reserved2: u16,
        lp_reserved2: *mut u8,
        h_std_input: HANDLE,
        h_std_output: HANDLE,
        h_std_error: HANDLE,
    }

    #[repr(C)]
    struct STARTUPINFOEXW {
        startup_info: STARTUPINFOW,
        lp_attribute_list: *mut c_void,
    }

    #[repr(C)]
    struct PROCESS_INFORMATION {
        h_process: HANDLE,
        h_thread: HANDLE,
        dw_process_id: DWORD,
        dw_thread_id: DWORD,
    }

    extern "system" {
        fn CreatePipe(
            h_read_pipe: *mut HANDLE,
            h_write_pipe: *mut HANDLE,
            lp_pipe_attributes: *mut c_void,
            n_size: DWORD,
        ) -> BOOL;
        fn SetHandleInformation(h_object: HANDLE, dw_mask: DWORD, dw_flags: DWORD) -> BOOL;
        fn CreatePseudoConsole(
            size: COORD,
            h_input: HANDLE,
            h_output: HANDLE,
            dw_flags: DWORD,
            ph_pc: *mut HPCON,
        ) -> HRESULT;
        fn ClosePseudoConsole(h_pc: HPCON);
        fn InitializeProcThreadAttributeList(
            lp_attribute_list: *mut c_void,
            dw_attribute_count: DWORD,
            dw_flags: DWORD,
            lp_size: *mut usize,
        ) -> BOOL;
        fn UpdateProcThreadAttribute(
            lp_attribute_list: *mut c_void,
            dw_flags: DWORD,
            attribute: usize,
            lp_value: *mut c_void,
            cb_size: usize,
            lp_previous_value: *mut c_void,
            lp_return_size: *mut usize,
        ) -> BOOL;
        fn DeleteProcThreadAttributeList(lp_attribute_list: *mut c_void);
        fn CreateProcessW(
            lp_application_name: *const u16,
            lp_command_line: *mut u16,
            lp_process_attributes: *mut c_void,
            lp_thread_attributes: *mut c_void,
            b_inherit_handles: BOOL,
            dw_creation_flags: DWORD,
            lp_environment: *mut c_void,
            lp_current_directory: *const u16,
            lp_startup_info: *mut STARTUPINFOW,
            lp_process_information: *mut PROCESS_INFORMATION,
        ) -> BOOL;
        fn CloseHandle(h_object: HANDLE) -> BOOL;
        fn TerminateProcess(h_process: HANDLE, u_exit_code: u32) -> BOOL;
        fn GetExitCodeProcess(h_process: HANDLE, lp_exit_code: *mut DWORD) -> BOOL;
        fn WaitForSingleObject(h_handle: HANDLE, dw_milliseconds: DWORD) -> DWORD;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    pub fn spawn_conpty(
        shell: &str,
        cwd: &str,
        cols: i16,
        rows: i16,
        buffer: Arc<Mutex<Vec<u8>>>,
        exited: Arc<Mutex<Option<Option<i32>>>>,
    ) -> Result<(Option<u32>, Box<dyn Write + Send>, Box<dyn FnOnce() + Send>), String> {
        unsafe {
            let mut in_read: HANDLE = std::ptr::null_mut();
            let mut in_write: HANDLE = std::ptr::null_mut();
            let mut out_read: HANDLE = std::ptr::null_mut();
            let mut out_write: HANDLE = std::ptr::null_mut();

            if CreatePipe(&mut in_read, &mut in_write, std::ptr::null_mut(), 0) == 0 {
                return Err("CreatePipe(in) failed".to_string());
            }
            if CreatePipe(&mut out_read, &mut out_write, std::ptr::null_mut(), 0) == 0 {
                CloseHandle(in_read);
                CloseHandle(in_write);
                return Err("CreatePipe(out) failed".to_string());
            }
            SetHandleInformation(in_write, HANDLE_FLAG_INHERIT, 0);
            SetHandleInformation(out_read, HANDLE_FLAG_INHERIT, 0);

            let mut hpcon: HPCON = std::ptr::null_mut();
            let hr = CreatePseudoConsole(COORD { x: cols, y: rows }, in_read, out_write, 0, &mut hpcon);
            CloseHandle(in_read);
            CloseHandle(out_write);
            if hr < 0 || hpcon.is_null() {
                CloseHandle(in_write);
                CloseHandle(out_read);
                return Err(format!("CreatePseudoConsole failed (HRESULT 0x{hr:08x})"));
            }

            let mut attr_size: usize = 0;
            InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut attr_size);
            let mut attr_buf = vec![0u8; attr_size.max(64)];
            let attr_ptr = attr_buf.as_mut_ptr() as *mut c_void;
            if InitializeProcThreadAttributeList(attr_ptr, 1, 0, &mut attr_size) == 0 {
                ClosePseudoConsole(hpcon);
                CloseHandle(in_write);
                CloseHandle(out_read);
                return Err("InitializeProcThreadAttributeList failed".to_string());
            }
            if UpdateProcThreadAttribute(
                attr_ptr,
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
                hpcon,
                std::mem::size_of::<HPCON>(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ) == 0
            {
                DeleteProcThreadAttributeList(attr_ptr);
                ClosePseudoConsole(hpcon);
                CloseHandle(in_write);
                CloseHandle(out_read);
                return Err("UpdateProcThreadAttribute failed".to_string());
            }

            let mut si: STARTUPINFOEXW = std::mem::zeroed();
            si.startup_info.cb = std::mem::size_of::<STARTUPINFOEXW>() as DWORD;
            // Per Win32 ConPTY spec, leave dw_flags = 0 when attaching PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE
            // with null std handles so the child inherits the pseudoconsole cleanly instead of broken pipes.
            si.startup_info.dw_flags = 0;
            si.lp_attribute_list = attr_ptr;
            let mut pi: PROCESS_INFORMATION = std::mem::zeroed();

            let mut cmd_w = to_wide(shell);
            let cwd_w = to_wide(cwd);
            let ok = CreateProcessW(
                std::ptr::null(),
                cmd_w.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                EXTENDED_STARTUPINFO_PRESENT,
                std::ptr::null_mut(),
                cwd_w.as_ptr(),
                &mut si.startup_info,
                &mut pi,
            );
            DeleteProcThreadAttributeList(attr_ptr);
            if ok == 0 {
                ClosePseudoConsole(hpcon);
                CloseHandle(in_write);
                CloseHandle(out_read);
                return Err("CreateProcessW for ConPTY failed".to_string());
            }
            CloseHandle(pi.h_thread);

            let pid = pi.dw_process_id;
            let writer_file = File::from_raw_handle(in_write);
            let mut reader_file = File::from_raw_handle(out_read);

            std::thread::spawn(move || {
                let mut tmp = [0u8; 4096];
                while let Ok(n) = reader_file.read(&mut tmp) {
                    if n == 0 {
                        break;
                    }
                    append_ring(&buffer, &tmp[..n]);
                }
            });

            let h_proc_wait = pi.h_process as usize;
            let exited_bg = exited.clone();
            std::thread::spawn(move || {
                WaitForSingleObject(h_proc_wait as HANDLE, u32::MAX);
                let mut code: DWORD = 0;
                let ok_code = GetExitCodeProcess(h_proc_wait as HANDLE, &mut code) != 0;
                let mut ex = exited_bg.lock().unwrap_or_else(|e| e.into_inner());
                *ex = Some(if ok_code { Some(code as i32) } else { None });
                CloseHandle(h_proc_wait as HANDLE);
            });

            let hpcon_addr = hpcon as usize;
            let closer = Box::new(move || {
                if let Ok(mut ex) = exited.lock() {
                    if ex.is_none() {
                        TerminateProcess(h_proc_wait as HANDLE, 1);
                        *ex = Some(Some(1));
                    }
                }
                ClosePseudoConsole(hpcon_addr as HPCON);
            });

            Ok((Some(pid), Box::new(writer_file), closer))
        }
    }
}

fn spawn_piped(
    shell: &str,
    cwd: &str,
    buffer: Arc<Mutex<Vec<u8>>>,
    exited: Arc<Mutex<Option<Option<i32>>>>,
) -> Result<(Option<u32>, Box<dyn Write + Send>, Box<dyn FnOnce() + Send>), String> {
    let mut cmd = Command::new(shell);
    #[cfg(windows)]
    {
        if shell.to_ascii_lowercase().contains("powershell") {
            cmd.args(["-NoLogo", "-NoProfile", "-Command", "-"]);
        }
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        cmd.arg("-i");
    }
    let mut child: Child = cmd
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn shell '{shell}': {e}"))?;

    let pid = Some(child.id());
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "Failed to open shell stdin.".to_string())?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    if let Some(mut out) = stdout {
        let b = buffer.clone();
        std::thread::spawn(move || {
            let mut tmp = [0u8; 4096];
            while let Ok(n) = out.read(&mut tmp) {
                if n == 0 {
                    break;
                }
                append_ring(&b, &tmp[..n]);
            }
        });
    }
    if let Some(mut err) = stderr {
        let b = buffer;
        std::thread::spawn(move || {
            let mut tmp = [0u8; 4096];
            while let Ok(n) = err.read(&mut tmp) {
                if n == 0 {
                    break;
                }
                append_ring(&b, &tmp[..n]);
            }
        });
    }

    let child_arc = Arc::new(Mutex::new(Some(child)));
    let child_wait = child_arc.clone();
    let exited_wait = exited.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(80));
            let mut guard = child_wait.lock().unwrap_or_else(|e| e.into_inner());
            let Some(ref mut ch) = *guard else {
                break;
            };
            if let Ok(Some(st)) = ch.try_wait() {
                *exited_wait.lock().unwrap_or_else(|e| e.into_inner()) = Some(st.code());
                *guard = None;
                break;
            }
        }
    });

    let closer = Box::new(move || {
        if let Ok(mut guard) = child_arc.lock() {
            if let Some(mut ch) = guard.take() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
        }
        if let Ok(mut ex) = exited.lock() {
            if ex.is_none() {
                *ex = Some(None);
            }
        }
    });

    Ok((pid, Box::new(stdin), closer))
}

impl PtyManager {
    pub fn start(
        &self,
        shell: Option<&str>,
        cwd: &str,
        cols: u16,
        rows: u16,
        name: Option<&str>,
        prefer_conpty: bool,
    ) -> Result<Value, String> {
        {
            let mut map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            // Auto-prune exited sessions so MAX_SESSIONS is only consumed by live shells.
            map.retain(|_, s| s.exited.lock().map(|g| g.is_none()).unwrap_or(false));
            if map.len() >= MAX_SESSIONS {
                return Err(format!("Maximum {MAX_SESSIONS} concurrent PTY sessions reached. Close one with pty_close."));
            }
        }
        let sh = shell
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(default_shell);
        let id = format!("pty-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let display_name = name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| id.clone());
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let exited = Arc::new(Mutex::new(None));

        let (backend, pid, writer, closer) = {
            #[cfg(windows)]
            {
                if prefer_conpty {
                    let sh_cmd = if sh.eq_ignore_ascii_case("powershell")
                        || sh.eq_ignore_ascii_case("powershell.exe")
                    {
                        "powershell.exe -NoLogo -NoProfile".to_string()
                    } else {
                        sh.clone()
                    };
                    match win_conpty::spawn_conpty(
                        &sh_cmd,
                        cwd,
                        cols.clamp(40, 240) as i16,
                        rows.clamp(10, 100) as i16,
                        buffer.clone(),
                        exited.clone(),
                    ) {
                        Ok((p, w, c)) => ("conpty", p, w, c),
                        Err(_) => {
                            let (p, w, c) = spawn_piped(&sh, cwd, buffer.clone(), exited.clone())?;
                            ("pipe", p, w, c)
                        }
                    }
                } else {
                    let (p, w, c) = spawn_piped(&sh, cwd, buffer.clone(), exited.clone())?;
                    ("pipe", p, w, c)
                }
            }
            #[cfg(not(windows))]
            {
                let _ = (cols, rows, prefer_conpty);
                let (p, w, c) = spawn_piped(&sh, cwd, buffer.clone(), exited.clone())?;
                ("pipe", p, w, c)
            }
        };

        let session = PtySession {
            id: id.clone(),
            name: display_name.clone(),
            shell: sh.clone(),
            cwd: cwd.to_string(),
            pid,
            backend,
            started_at: Instant::now(),
            buffer,
            exited,
            writer: Arc::new(Mutex::new(writer)),
            closer,
        };
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone(), session);
        Ok(json!({
            "ok": true,
            "sessionId": id,
            "name": display_name,
            "shell": sh,
            "cwd": cwd,
            "pid": pid,
            "backend": backend,
        }))
    }

    pub fn write(
        &self,
        session_id: &str,
        input: Option<&str>,
        press_enter: bool,
        interrupt: bool,
        wait_ms: u64,
        raw: bool,
    ) -> Result<Value, String> {
        let (writer, buffer, exited, backend_is_conpty) = {
            let map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            let s = map
                .get(session_id.trim())
                .ok_or_else(|| format!("PTY session '{session_id}' not found."))?;
            (s.writer.clone(), s.buffer.clone(), s.exited.clone(), s.backend == "conpty")
        };
        {
            let mut w = writer.lock().unwrap_or_else(|e| e.into_inner());
            if interrupt {
                let _ = w.write_all(&[0x03]);
                let _ = w.flush();
            }
            if let Some(txt) = input {
                w.write_all(txt.as_bytes())
                    .map_err(|e| format!("PTY write failed: {e}"))?;
                if press_enter {
                    let nl: &[u8] = if backend_is_conpty { b"\r" } else { b"\n" };
                    w.write_all(nl)
                        .map_err(|e| format!("PTY newline write failed: {e}"))?;
                }
                w.flush().map_err(|e| format!("PTY flush failed: {e}"))?;
            } else if press_enter {
                let nl: &[u8] = if backend_is_conpty { b"\r" } else { b"\n" };
                w.write_all(nl)
                    .map_err(|e| format!("PTY newline write failed: {e}"))?;
                w.flush().map_err(|e| format!("PTY flush failed: {e}"))?;
            }
        }
        let output = wait_and_drain(&buffer, wait_ms.clamp(0, 15_000), raw);
        let ex_opt = *exited.lock().unwrap_or_else(|e| e.into_inner());
        Ok(json!({
            "ok": true,
            "sessionId": session_id.trim(),
            "output": output,
            "exited": ex_opt.is_some(),
            "exitCode": ex_opt.flatten(),
        }))
    }

    pub fn read(&self, session_id: &str, wait_ms: u64, raw: bool) -> Result<Value, String> {
        let (buffer, exited) = {
            let map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            let s = map
                .get(session_id.trim())
                .ok_or_else(|| format!("PTY session '{session_id}' not found."))?;
            (s.buffer.clone(), s.exited.clone())
        };
        let output = wait_and_drain(&buffer, wait_ms.clamp(0, 15_000), raw);
        let ex_opt = *exited.lock().unwrap_or_else(|e| e.into_inner());
        Ok(json!({
            "ok": true,
            "sessionId": session_id.trim(),
            "output": output,
            "exited": ex_opt.is_some(),
            "exitCode": ex_opt.flatten(),
        }))
    }

    pub fn list(&self) -> Value {
        let map = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let items: Vec<Value> = map
            .values()
            .map(|s| {
                let ex_opt = *s.exited.lock().unwrap_or_else(|e| e.into_inner());
                let buffered = s.buffer.lock().unwrap_or_else(|e| e.into_inner()).len();
                json!({
                    "sessionId": s.id,
                    "name": s.name,
                    "shell": s.shell,
                    "cwd": s.cwd,
                    "pid": s.pid,
                    "backend": s.backend,
                    "uptimeSecs": s.started_at.elapsed().as_secs(),
                    "bufferedBytes": buffered,
                    "exited": ex_opt.is_some(),
                    "exitCode": ex_opt.flatten(),
                })
            })
            .collect();
        json!({ "ok": true, "count": items.len(), "sessions": items })
    }

    pub fn close(&self, session_id: &str) -> Result<Value, String> {
        let session = self
            .sessions
            .lock()
            .unwrap()
            .remove(session_id.trim())
            .ok_or_else(|| format!("PTY session '{session_id}' not found."))?;
        (session.closer)();
        Ok(json!({
            "ok": true,
            "closed": session.id,
        }))
    }
}

fn wait_and_drain(buffer: &Arc<Mutex<Vec<u8>>>, wait_ms: u64, raw: bool) -> String {
    if wait_ms == 0 {
        return drain_buffer(buffer, raw);
    }
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    let mut last_len = buffer.lock().unwrap_or_else(|e| e.into_inner()).len();
    let mut idle_since: Option<Instant> = None;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(40));
        let cur_len = buffer.lock().unwrap_or_else(|e| e.into_inner()).len();
        if cur_len > last_len {
            last_len = cur_len;
            idle_since = Some(Instant::now());
        } else if cur_len > 0 {
            if let Some(t) = idle_since {
                if t.elapsed() >= Duration::from_millis(160) {
                    break;
                }
            } else {
                idle_since = Some(Instant::now());
            }
        }
    }
    drain_buffer(buffer, raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_ansi_escape_sequences_cleanly() {
        let raw = "\x1b[32mhello\x1b[0m \x1b]0;Window Title\x07world\r\n";
        assert_eq!(strip_ansi(raw), "hello world\n");
        let redraw = "$e\r$env:ZET\r$env:ZETO_SMOKE\r\nOK\n";
        assert_eq!(strip_ansi(redraw), "$env:ZETO_SMOKE\nOK\n");
    }

    #[test]
    fn persistent_piped_pty_preserves_state_across_writes() {
        let mgr = PtyManager::default();
        let cwd = std::env::temp_dir().to_string_lossy().to_string();
        let started = mgr.start(None, &cwd, 100, 30, Some("test"), false).unwrap();
        let sid = started["sessionId"].as_str().unwrap().to_string();
        assert_eq!(started["backend"], json!("pipe"));

        #[cfg(windows)]
        let set_cmd = "$env:ZETO_PTY_TEST='persisted_42'";
        #[cfg(not(windows))]
        let set_cmd = "ZETO_PTY_TEST=persisted_42";
        let _ = mgr.write(&sid, Some(set_cmd), true, false, 1500, false).unwrap();

        #[cfg(windows)]
        let echo_cmd = "Write-Output $env:ZETO_PTY_TEST";
        #[cfg(not(windows))]
        let echo_cmd = "echo $ZETO_PTY_TEST";
        let out = mgr.write(&sid, Some(echo_cmd), true, false, 5000, false).unwrap();
        assert!(
            out["output"].as_str().unwrap_or("").contains("persisted_42"),
            "expected persisted env var, got: {}",
            out["output"]
        );

        let list = mgr.list();
        assert_eq!(list["count"], json!(1));
        let closed = mgr.close(&sid).unwrap();
        assert_eq!(closed["ok"], json!(true));
        assert_eq!(mgr.list()["count"], json!(0));
    }
}
