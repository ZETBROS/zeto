use crate::db::{default_home_dir, ZetoDb};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

const CWD_SENTINEL: &str = "__ZETO_PS_CWD__:";

#[derive(Clone)]
pub struct ShellInfo {
    pub exe: String,
    pub version: String,
}

pub fn detect_shell() -> &'static ShellInfo {
    static INFO: OnceLock<ShellInfo> = OnceLock::new();
    INFO.get_or_init(|| {
        #[cfg(windows)]
        {
            for cand in ["pwsh.exe", "powershell.exe"] {
                let mut cmd = std::process::Command::new(cand);
                cmd.args(["-NoLogo", "-NoProfile", "-Command", "$PSVersionTable.PSVersion.ToString()"]);
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(CREATE_NO_WINDOW);
                }
                if let Ok(out) = cmd.output() {
                    if out.status.success() {
                        let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
                        return ShellInfo {
                            exe: cand.to_string(),
                            version: if ver.is_empty() { "5.1".to_string() } else { ver },
                        };
                    }
                }
            }
            ShellInfo {
                exe: "powershell.exe".to_string(),
                version: "Windows PowerShell".to_string(),
            }
        }
        #[cfg(not(windows))]
        {
            let mut candidates: Vec<String> = Vec::new();
            if let Ok(env_sh) = std::env::var("SHELL") {
                let trimmed = env_sh.trim().to_string();
                if !trimmed.is_empty() && Path::new(&trimmed).exists() {
                    candidates.push(trimmed);
                }
            }
            for fallback in ["/bin/zsh", "/bin/bash", "/bin/sh"] {
                if Path::new(fallback).exists() && !candidates.iter().any(|c| c == fallback) {
                    candidates.push(fallback.to_string());
                }
            }
            for cand in candidates {
                if let Ok(out) = std::process::Command::new(&cand).arg("--version").output() {
                    let ver_line = String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    return ShellInfo {
                        exe: cand,
                        version: if ver_line.is_empty() { "POSIX shell".to_string() } else { ver_line },
                    };
                }
            }
            ShellInfo {
                exe: "/bin/sh".to_string(),
                version: "POSIX sh".to_string(),
            }
        }
    })
}

struct PersistentSession {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl PersistentSession {
    async fn spawn(cwd: &str) -> Result<Self, String> {
        let shell = detect_shell();
        let mut cmd = Command::new(&shell.exe);
        #[cfg(windows)]
        {
            cmd.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-NoExit", "-Command", "-"])
                .current_dir(cwd)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null());
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        #[cfg(not(windows))]
        {
            cmd.current_dir(cwd)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null());
        }
        let mut child = cmd.spawn().map_err(|e| format!("Failed to start shell ({}): {e}", shell.exe))?;
        let stdin = child.stdin.take().ok_or("Missing stdin")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("Missing stdout")?);
        let mut sess = Self { child, stdin, stdout };

        // Configure UTF-8 + silent progress once on startup
        let init_marker = format!("__ZETO_INIT_{}__", uuid::Uuid::new_v4().simple());
        #[cfg(windows)]
        let init_cmd = format!(
            "$ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Write-Output '{init_marker}'\r\n"
        );
        #[cfg(not(windows))]
        let init_cmd = format!("export LC_ALL=C.UTF-8 2>/dev/null || true; printf '{init_marker}\\n'\n");
        sess.stdin.write_all(init_cmd.as_bytes()).await.map_err(|e| e.to_string())?;
        sess.stdin.flush().await.map_err(|e| e.to_string())?;
        let mut line = String::new();
        let deadline = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                line.clear();
                let n = sess.stdout.read_line(&mut line).await.map_err(|e| e.to_string())?;
                if n == 0 || line.contains(&init_marker) {
                    break;
                }
            }
            Ok::<(), String>(())
        })
        .await;
        if deadline.is_err() {
            let _ = sess.child.kill().await;
            return Err("Shell session initialization timed out.".into());
        }
        Ok(sess)
    }

    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    async fn exec(&mut self, command: &str, timeout: Duration) -> Result<(Vec<String>, Vec<String>, String, i32), String> {
        let end_marker = format!("__ZETO_END_{}__", uuid::Uuid::new_v4().simple());
        let err_prefix = "__ZETO_ERR__:";
        // Execute command via UTF-8 Base64 ScriptBlock on Windows so multi-line scripts, trailing
        // `#` comments, quotes, or unbalanced braces never hang `-Command -` waiting for stdin.
        #[cfg(windows)]
        let wrapped = {
            use base64::Engine;
            let b64 = base64::engine::general_purpose::STANDARD.encode(command.as_bytes());
            format!(
                "$global:LASTEXITCODE=0; $__zeto_had_err=0; try {{ $__zeto_cmd = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String('{b64}')); & ([scriptblock]::Create($__zeto_cmd)) 2>&1 | ForEach-Object {{ if ($_ -is [System.Management.Automation.ErrorRecord]) {{ $__zeto_had_err=1; Write-Output ('{err_prefix}' + $_.ToString()) }} else {{ Write-Output ($_.ToString()) }} }} }} catch {{ $__zeto_had_err=1; Write-Output ('{err_prefix}' + $_.Exception.Message); if (-not $global:LASTEXITCODE) {{ $global:LASTEXITCODE=1 }} }}; $__zeto_ec = [int]$global:LASTEXITCODE; if ($__zeto_ec -eq 0 -and $__zeto_had_err -eq 1) {{ $__zeto_ec = 1 }}; Write-Output ('{CWD_SENTINEL}' + (Get-Location).Path); Write-Output ('{end_marker}:' + $__zeto_ec)\r\n"
            )
        };
        #[cfg(not(windows))]
        let (wrapped, temp_script_path) = {
            let script_path = std::env::temp_dir().join(format!("zeto-sh-{}.sh", uuid::Uuid::new_v4().simple()));
            std::fs::write(&script_path, command.as_bytes())
                .map_err(|e| format!("Failed to write temporary shell script: {e}"))?;
            let path_s = script_path.to_string_lossy().replace('\'', "'\\''");
            let shell_exe = detect_shell().exe.replace('\'', "'\\''");
            // Pre-check syntax with `<shell> -n` so malformed commands fail immediately without
            // terminating the persistent shell, then dot-source `.` so `cd` persists in-session.
            let cmd_str = format!(
                "__zeto_tmp='{path_s}'; __zeto_sh='{shell_exe}'; if \"$__zeto_sh\" -n \"$__zeto_tmp\" 2>&1; then . \"$__zeto_tmp\" 2>&1; __zeto_ec=$?; else __zeto_ec=$?; fi; rm -f \"$__zeto_tmp\"; printf '\\n{CWD_SENTINEL}%s\\n' \"$(pwd)\"; printf '{end_marker}:%s\\n' \"$__zeto_ec\"\n"
            );
            (cmd_str, Some(script_path))
        };
        #[cfg(windows)]
        let temp_script_path: Option<PathBuf> = None;

        let write_res = async {
            self.stdin.write_all(wrapped.as_bytes()).await.map_err(|e| e.to_string())?;
            self.stdin.flush().await.map_err(|e| e.to_string())
        }
        .await;
        if let Err(e) = write_res {
            if let Some(p) = temp_script_path {
                let _ = std::fs::remove_file(p);
            }
            return Err(e);
        }

        let mut out_lines = Vec::new();
        let mut err_lines = Vec::new();
        let mut next_cwd = String::new();
        let mut exit_code: i32 = 0;

        let read_fut = async {
            let mut buf = String::new();
            loop {
                buf.clear();
                let n = self.stdout.read_line(&mut buf).await.map_err(|e| e.to_string())?;
                if n == 0 {
                    return Err("PowerShell process exited.".to_string());
                }
                let clean = strip_ansi(buf.trim_end_matches(&['\r', '\n'][..]));
                if let Some(code_str) = clean.strip_prefix(&format!("{end_marker}:")) {
                    exit_code = code_str.trim().parse().unwrap_or(0);
                    break;
                } else if let Some(cwd_str) = clean.strip_prefix(CWD_SENTINEL) {
                    next_cwd = cwd_str.trim().to_string();
                } else if let Some(err_str) = clean.strip_prefix(err_prefix) {
                    if !err_str.trim().is_empty() {
                        err_lines.push(err_str.to_string());
                    }
                } else {
                    out_lines.push(clean);
                }
            }
            Ok::<(), String>(())
        };

        match tokio::time::timeout(timeout, read_fut).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if let Some(p) = temp_script_path {
                    let _ = std::fs::remove_file(p);
                }
                return Err(e);
            }
            Err(_) => {
                if let Some(pid) = self.child.id() {
                    kill_process_tree(pid);
                }
                let _ = self.child.kill().await;
                if let Some(p) = temp_script_path {
                    let _ = std::fs::remove_file(p);
                }
                return Err("Command timed out.".into());
            }
        }
        if let Some(p) = temp_script_path {
            let _ = std::fs::remove_file(p);
        }

        while out_lines.last().map(|s| s.is_empty()).unwrap_or(false) {
            out_lines.pop();
        }
        Ok((out_lines, err_lines, next_cwd, exit_code))
    }
}

fn sessions_pool() -> &'static Mutex<HashMap<String, std::sync::Arc<Mutex<PersistentSession>>>> {
    static POOL: OnceLock<Mutex<HashMap<String, std::sync::Arc<Mutex<PersistentSession>>>>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(HashMap::new()))
}

fn strip_ansi(s: &str) -> String {
    static ANSI_RE: OnceLock<Regex> = OnceLock::new();
    let re = ANSI_RE.get_or_init(|| Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]").unwrap());
    re.replace_all(s, "").to_string()
}

pub fn resolve_valid_cwd(requested: Option<&str>, fallback: Option<&str>) -> String {
    let home = default_home_dir();
    for cand in [requested, fallback, Some(home.as_str())] {
        if let Some(p) = cand {
            let trimmed = p.trim();
            if !trimmed.is_empty() && Path::new(trimmed).is_dir() {
                return PathBuf::from(trimmed)
                    .canonicalize()
                    .map(|c| {
                        let s = c.to_string_lossy().to_string();
                        s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
                    })
                    .unwrap_or_else(|_| trimmed.to_string());
            }
        }
    }
    home
}

pub fn check_permission(cmd: &str, level: &str, cwd: &str, workspace: &str) -> Result<(), String> {
    let parsed = crate::permissions::PermissionLevel::parse(level);
    crate::permissions::check_powershell(cmd, cwd, workspace, parsed)
}

pub fn runs_dir(db: &ZetoDb) -> PathBuf {
    let base = db
        .artifacts_dir()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| db.artifacts_dir().to_path_buf());
    let dir = base.join("runs");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn kill_process_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("pkill")
            .args(["-TERM", "-P", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

pub fn list_tabs(db: &ZetoDb) -> Result<Vec<Value>, String> {
    let mut tabs = db.list_ps_tabs()?;
    if tabs.is_empty() {
        let home = default_home_dir();
        let initial = db.upsert_ps_tab(&json!({
            "id": "ps-1",
            "title": "PS 1: terminal",
            "cwd": home,
            "lines": [],
            "sortOrder": 0
        }))?;
        tabs.push(initial);
    }
    Ok(tabs)
}

pub fn create_tab(db: &ZetoDb, title: Option<&str>, cwd: Option<&str>) -> Result<Value, String> {
    let existing = list_tabs(db)?;
    let next_num = existing.len() + 1;
    let valid_cwd = resolve_valid_cwd(cwd, None);
    let id = format!("ps-{}", uuid::Uuid::new_v4().simple());
    let tab_title = title
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .unwrap_or_else(|| format!("PS {next_num}: shell"));
    db.upsert_ps_tab(&json!({
        "id": id,
        "title": tab_title,
        "cwd": valid_cwd,
        "lines": [],
        "sortOrder": next_num as i64
    }))
}

pub fn clear_tab(db: &ZetoDb, tab_id: &str) -> Result<Option<Value>, String> {
    let Some(mut tab) = db.get_ps_tab(tab_id)? else {
        return Ok(None);
    };
    if let Some(m) = tab.as_object_mut() {
        m.insert("lines".into(), json!([]));
    }
    Ok(Some(db.upsert_ps_tab(&tab)?))
}

pub async fn run_command(
    db: &ZetoDb,
    tab_id: Option<&str>,
    raw_cmd: &str,
    cwd: Option<&str>,
    permission_level: &str,
    workspace_path: Option<&str>,
    timeout_ms: u64,
) -> Result<Value, String> {
    let cmd_str = raw_cmd.trim();
    let tabs = list_tabs(db)?;
    let mut tab = match match tab_id {
        Some(id) => db.get_ps_tab(id)?.or_else(|| tabs.first().cloned()),
        None => tabs.first().cloned(),
    } {
        Some(t) => t,
        None => create_tab(db, None, cwd)?,
    };

    let resolved_tab_id = tab
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("ps-1")
        .to_string();
    let tab_cwd = tab.get("cwd").and_then(|v| v.as_str()).map(|s| s.to_string());
    let effective_cwd = resolve_valid_cwd(cwd.or(tab_cwd.as_deref()), workspace_path);
    let id_base = format!("ps-{}", uuid::Uuid::new_v4().simple());

    if cmd_str.is_empty() {
        return Ok(json!({
            "ok": true,
            "blocked": false,
            "exitCode": 0,
            "cwd": effective_cwd,
            "durationMs": 0,
            "lines": [],
            "tab": tab
        }));
    }

    if matches!(cmd_str.to_lowercase().as_str(), "clear" | "cls" | "clear-host") {
        if let Some(m) = tab.as_object_mut() {
            m.insert("cwd".into(), json!(effective_cwd));
            m.insert("lines".into(), json!([]));
        }
        let saved = db.upsert_ps_tab(&tab)?;
        return Ok(json!({
            "ok": true,
            "blocked": false,
            "exitCode": 0,
            "cwd": effective_cwd,
            "durationMs": 0,
            "lines": [],
            "tab": saved
        }));
    }

    let cmd_line = json!({
        "id": format!("{id_base}-cmd"),
        "kind": "cmd",
        "text": format!("PS {effective_cwd}> {cmd_str}")
    });

    if let Err(reason) = check_permission(
        cmd_str,
        permission_level,
        &effective_cwd,
        workspace_path.unwrap_or(&effective_cwd),
    ) {
        let blk_line = json!({
            "id": format!("{id_base}-blk"),
            "kind": "warn",
            "text": format!("⛔ {reason}")
        });
        let mut lines = tab
            .get("lines")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        lines.push(cmd_line.clone());
        lines.push(blk_line.clone());
        if let Some(m) = tab.as_object_mut() {
            m.insert("cwd".into(), json!(effective_cwd));
            m.insert("lines".into(), json!(lines));
        }
        let saved = db.upsert_ps_tab(&tab)?;
        return Ok(json!({
            "ok": true,
            "blocked": true,
            "reason": reason,
            "exitCode": 126,
            "cwd": effective_cwd,
            "durationMs": 0,
            "lines": [cmd_line, blk_line],
            "stdout": "",
            "stderr": reason,
            "tab": saved
        }));
    }

    let started = Instant::now();
    let timeout = Duration::from_millis(timeout_ms.clamp(1_000, 120_000));

    let (clean_out, clean_err, reported_cwd, exit_code) = {
        let sess_arc = {
            let mut pool = sessions_pool().lock().await;
            let need_spawn = match pool.get(&resolved_tab_id) {
                Some(arc) => {
                    if let Ok(mut s) = arc.try_lock() {
                        !s.is_alive()
                    } else {
                        false
                    }
                }
                None => true,
            };
            if need_spawn {
                let fresh = PersistentSession::spawn(&effective_cwd).await?;
                let arc = std::sync::Arc::new(Mutex::new(fresh));
                pool.insert(resolved_tab_id.clone(), arc.clone());
                arc
            } else {
                pool.get(&resolved_tab_id).cloned().unwrap()
            }
        };
        let mut sess = sess_arc.lock().await;
        let first_attempt = sess.exec(cmd_str, timeout).await;
        match first_attempt {
            Ok(res) => res,
            Err(err_msg) => {
                drop(sess);
                {
                    let mut pool = sessions_pool().lock().await;
                    if let Some(cur) = pool.get(&resolved_tab_id) {
                        if std::sync::Arc::ptr_eq(cur, &sess_arc) {
                            pool.remove(&resolved_tab_id);
                        }
                    }
                }
                let low = err_msg.to_ascii_lowercase();
                let is_pipe_err = low.contains("os error 232")
                    || low.contains("being closed")
                    || low.contains("broken pipe")
                    || low.contains("process exited");
                if is_pipe_err {
                    match PersistentSession::spawn(&effective_cwd).await {
                        Ok(mut fresh) => {
                            let retry_res = fresh.exec(cmd_str, timeout).await;
                            match retry_res {
                                Ok(res) => {
                                    let mut pool = sessions_pool().lock().await;
                                    pool.insert(resolved_tab_id.clone(), std::sync::Arc::new(Mutex::new(fresh)));
                                    res
                                }
                                Err(e2) => (Vec::new(), vec![e2], effective_cwd.clone(), 1),
                            }
                        }
                        Err(e2) => (Vec::new(), vec![e2], effective_cwd.clone(), 1),
                    }
                } else {
                    (Vec::new(), vec![err_msg], effective_cwd.clone(), 1)
                }
            }
        }
    };

    let duration_ms = started.elapsed().as_millis() as u64;
    let next_cwd = if !reported_cwd.is_empty() && Path::new(&reported_cwd).is_dir() {
        reported_cwd
    } else {
        effective_cwd
    };

    let mut new_lines = vec![cmd_line];
    for (i, text) in clean_out.iter().take(120).enumerate() {
        new_lines.push(json!({
            "id": format!("{id_base}-o-{i}"),
            "kind": "info",
            "text": text
        }));
    }
    for (i, text) in clean_err.iter().take(60).enumerate() {
        new_lines.push(json!({
            "id": format!("{id_base}-e-{i}"),
            "kind": "err",
            "text": text
        }));
    }

    // Re-read tab after acquiring exec output so concurrent parallel calls merge lines instead of clobbering.
    if let Ok(Some(latest)) = db.get_ps_tab(&resolved_tab_id) {
        tab = latest;
    }
    let mut all_lines = tab
        .get("lines")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    all_lines.extend(new_lines.clone());
    if all_lines.len() > 200 {
        all_lines = all_lines.split_off(all_lines.len() - 200);
    }

    if let Some(m) = tab.as_object_mut() {
        m.insert("cwd".into(), json!(next_cwd));
        m.insert("lines".into(), json!(all_lines));
    }
    let saved = db.upsert_ps_tab(&tab)?;

    Ok(json!({
        "ok": true,
        "blocked": false,
        "exitCode": exit_code,
        "cwd": next_cwd,
        "durationMs": duration_ms,
        "stdout": clean_out.join("\n"),
        "stderr": clean_err.join("\n"),
        "lines": new_lines,
        "tab": saved
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[tokio::test]
    async fn persistent_session_handles_multiline_comments_and_errors_fast() {
        let cwd = default_home_dir();
        let mut sess = PersistentSession::spawn(&cwd).await.expect("spawn session");
        let (out1, err1, _, ec1) = sess
            .exec("Write-Output 'ok-line-1' # trailing comment", Duration::from_secs(6))
            .await
            .expect("commented command should not hang");
        assert_eq!(ec1, 0);
        assert!(err1.is_empty());
        assert!(out1.iter().any(|l| l.contains("ok-line-1")));

        let (out2, _, _, ec2) = sess
            .exec("Write-Output 'a'\nWrite-Output 'b' # end comment", Duration::from_secs(6))
            .await
            .expect("multiline command should not hang");
        assert_eq!(ec2, 0);
        assert!(out2.iter().any(|l| l.contains('a')) && out2.iter().any(|l| l.contains('b')));

        let (_, err3, _, ec3) = sess
            .exec("if ($true { 'unclosed'", Duration::from_secs(6))
            .await
            .expect("syntax error should return immediately");
        assert_ne!(ec3, 0);
        assert!(!err3.is_empty());

        let _ = sess.child.kill().await;
    }

    #[cfg(not(windows))]
    #[tokio::test]
    async fn persistent_session_handles_multiline_comments_and_errors_fast() {
        let cwd = default_home_dir();
        let mut sess = PersistentSession::spawn(&cwd).await.expect("spawn unix session");

        // No trailing newline + trailing comment must not hang or swallow wrapper delimiters.
        let (out1, _, _, ec1) = sess
            .exec("printf 'ok-line-1' # trailing comment", Duration::from_secs(6))
            .await
            .expect("commented command without newline should not hang");
        assert_eq!(ec1, 0);
        assert!(out1.iter().any(|l| l.contains("ok-line-1")));

        // Multiline command with trailing comment.
        let (out2, _, _, ec2) = sess
            .exec("printf 'a\\n'\nprintf 'b\\n' # end comment", Duration::from_secs(6))
            .await
            .expect("multiline command should not hang");
        assert_eq!(ec2, 0);
        assert!(out2.iter().any(|l| l == "a") && out2.iter().any(|l| l == "b"));

        // Directory changes must persist across calls (not run in a subshell).
        let (_, _, next_cwd, ec_cd) = sess
            .exec("cd /", Duration::from_secs(6))
            .await
            .expect("cd command should succeed");
        assert_eq!(ec_cd, 0);
        assert_eq!(next_cwd, "/");

        // Syntax error must return non-zero immediately without killing the session.
        let (out3, _, _, ec3) = sess
            .exec("if true; then echo 'unclosed", Duration::from_secs(6))
            .await
            .expect("syntax error should return immediately");
        assert_ne!(ec3, 0);
        assert!(!out3.is_empty());

        // Subsequent command must still run cleanly in the same persistent session.
        let (out4, _, cwd4, ec4) = sess
            .exec("printf 'recovered'", Duration::from_secs(6))
            .await
            .expect("session should remain usable after syntax error");
        assert_eq!(ec4, 0);
        assert_eq!(cwd4, "/");
        assert!(out4.iter().any(|l| l.contains("recovered")));

        let _ = sess.child.kill().await;
    }
}
