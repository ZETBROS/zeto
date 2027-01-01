use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionLevel {
    Sandbox,
    Standard,
    Full,
}

impl PermissionLevel {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sandbox" => Self::Sandbox,
            "full" | "full_access" | "full-access" | "full access" => Self::Full,
            _ => Self::Standard,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sandbox => "sandbox",
            Self::Standard => "standard",
            Self::Full => "full",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sandbox => "Sandbox",
            Self::Standard => "Standard",
            Self::Full => "Full access",
        }
    }

    pub fn rank(self) -> u8 {
        match self {
            Self::Sandbox => 0,
            Self::Standard => 1,
            Self::Full => 2,
        }
    }

    pub fn clamp_to(self, ceiling: Self) -> Self {
        if self.rank() > ceiling.rank() { ceiling } else { self }
    }
}

fn strip_verbatim_prefix(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p.to_path_buf()
    }
}

pub fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                let can_pop = matches!(out.components().next_back(), Some(Component::Normal(_)));
                if can_pop {
                    out.pop();
                } else if !out.has_root() && out.as_os_str().is_empty() {
                    out.push("..");
                }
            }
            Component::Normal(n) => out.push(n),
        }
    }
    out
}

/// Canonicalizes the deepest existing ancestor so symlinks/junctions cannot escape
/// the workspace, then re-appends any non-existent trailing path components.
pub fn resolve_canonical_or_lexical(path: &Path) -> PathBuf {
    let lex = normalize_lexical(&strip_verbatim_prefix(path));
    if let Ok(c) = std::fs::canonicalize(&lex) {
        return strip_verbatim_prefix(&c);
    }
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = lex.as_path();
    while let Some(parent) = cur.parent() {
        if let Some(name) = cur.file_name() {
            tail.push(name.to_os_string());
        }
        if parent.as_os_str().is_empty() {
            break;
        }
        if let Ok(c) = std::fs::canonicalize(parent) {
            let mut base = strip_verbatim_prefix(&c);
            for part in tail.into_iter().rev() {
                base.push(part);
            }
            return normalize_lexical(&base);
        }
        cur = parent;
    }
    lex
}

fn path_key(p: &Path) -> String {
    #[cfg(windows)]
    {
        let mut s = p.to_string_lossy().replace('/', "\\");
        while s.len() > 3 && s.ends_with('\\') {
            s.pop();
        }
        if s.len() == 2 && s.as_bytes()[1] == b':' {
            s.push('\\');
        }
        s.to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        let mut s = p.to_string_lossy().replace('\\', "/");
        while s.len() > 1 && s.ends_with('/') {
            s.pop();
        }
        s
    }
}

pub fn is_within_workspace(target: &Path, workspace: &Path) -> bool {
    let tk = path_key(&resolve_canonical_or_lexical(target));
    let wk = path_key(&resolve_canonical_or_lexical(workspace));
    if wk.is_empty() {
        return false;
    }
    if tk == wk {
        return true;
    }
    #[cfg(windows)]
    let sep = '\\';
    #[cfg(not(windows))]
    let sep = '/';
    let prefix = if wk.ends_with(sep) {
        wk
    } else {
        format!("{wk}{sep}")
    };
    tk.starts_with(&prefix)
}

pub fn check_read_path(
    target: &Path,
    workspace: Option<&str>,
    level: PermissionLevel,
) -> Result<(), String> {
    if level == PermissionLevel::Full {
        return Ok(());
    }
    let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) else {
        return Err(format!(
            "Blocked in {} mode: no active workspace is set.",
            level.label()
        ));
    };
    if is_within_workspace(target, Path::new(ws)) {
        Ok(())
    } else {
        Err(format!(
            "Blocked in {} mode: cannot read \"{}\" because it is outside the active workspace \"{}\". Switch permission to Full access to read files outside the workspace.",
            level.label(),
            target.display(),
            ws
        ))
    }
}

pub fn check_write_path(
    target: &Path,
    workspace: Option<&str>,
    level: PermissionLevel,
) -> Result<(), String> {
    match level {
        PermissionLevel::Full => Ok(()),
        PermissionLevel::Sandbox => Err(
            "Blocked in Sandbox mode (read-only). Switch permission to Standard or Full access to create, edit, or delete files."
                .to_string(),
        ),
        PermissionLevel::Standard => {
            let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) else {
                return Err(
                    "Blocked in Standard mode: no active workspace is set.".to_string(),
                );
            };
            if is_within_workspace(target, Path::new(ws)) {
                Ok(())
            } else {
                Err(format!(
                    "Blocked in Standard mode: cannot modify \"{}\" because it is outside the active workspace \"{}\". Switch permission to Full access to edit files outside the workspace.",
                    target.display(),
                    ws
                ))
            }
        }
    }
}

pub fn check_tool(tool_name: &str, level: PermissionLevel) -> Result<(), String> {
    match level {
        PermissionLevel::Full => Ok(()),
        PermissionLevel::Sandbox => match tool_name {
            "write_file" | "edit_file" | "delete_file" | "apply_patch" => Err(
                "Blocked in Sandbox mode (read-only). Switch to Standard or Full access to edit files."
                    .to_string(),
            ),
            "git_checkpoint" | "git_rewind" => Err(
                "Blocked in Sandbox mode (read-only). Switch to Standard or Full access to create or rewind Git checkpoints."
                    .to_string(),
            ),
            "pty_start" | "pty_write" | "pty_close" => Err(
                "Blocked in Sandbox mode (read-only). Switch to Standard or Full access to run interactive PTY sessions."
                    .to_string(),
            ),
            "create_document" => Err(
                "Blocked in Sandbox mode (read-only). Switch to Standard or Full access to generate document files."
                    .to_string(),
            ),
            "browser_click" | "browser_type" | "browser_select" | "browser_drag" => Err(
                "Blocked in Sandbox mode: in-app browser is read-only (navigate, read, snapshot, network, wait, fetch, screenshot, close only). Switch to Standard or Full access to interact with the page."
                    .to_string(),
            ),
            "list_windows"
            | "read_screen_elements"
            | "capture_desktop_screenshot"
            | "computer_action" => Err(
                "Blocked in Sandbox mode: desktop Computer Use is disabled. Switch to Standard (read-only screen) or Full access (full control)."
                    .to_string(),
            ),
            "create_schedule"
            | "update_schedule"
            | "delete_schedule"
            | "create_workflow"
            | "update_workflow"
            | "delete_workflow"
            | "run_workflow" => Err(
                "Blocked in Sandbox mode: creating, editing, running, or deleting automations is disabled. Switch to Standard or Full access."
                    .to_string(),
            ),
            "create_skill_from_file"
            | "create_skill"
            | "delete_skill"
            | "create_mcp_server"
            | "delete_mcp_server" => Err(
                "Blocked in Sandbox mode: creating or deleting custom skills or MCP servers requires Standard or Full access."
                    .to_string(),
            ),
            _ => Ok(()),
        },
        PermissionLevel::Standard => match tool_name {
            "computer_action" => Err(
                "Blocked in Standard mode: desktop mouse/keyboard control (`computer_action`) can affect apps outside the workspace. Switch permission to Full access to use it."
                    .to_string(),
            ),
            _ => Ok(()),
        },
    }
}

fn split_shell_segments(cmd: &str) -> Vec<String> {
    let mut segs = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let chars: Vec<char> = cmd.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\'' && !in_double {
            in_single = !in_single;
            cur.push(ch);
        } else if ch == '"' && !in_single {
            in_double = !in_double;
            cur.push(ch);
        } else if !in_single && !in_double {
            if ch == ';' {
                let t = cur.trim().to_string();
                if !t.is_empty() {
                    segs.push(t);
                }
                cur.clear();
            } else if ch == '|' {
                if i + 1 < chars.len() && chars[i + 1] == '|' {
                    i += 1;
                }
                let t = cur.trim().to_string();
                if !t.is_empty() {
                    segs.push(t);
                }
                cur.clear();
            } else if ch == '&' && i + 1 < chars.len() && chars[i + 1] == '&' {
                i += 1;
                let t = cur.trim().to_string();
                if !t.is_empty() {
                    segs.push(t);
                }
                cur.clear();
            } else {
                cur.push(ch);
            }
        } else {
            cur.push(ch);
        }
        i += 1;
    }
    let t = cur.trim().to_string();
    if !t.is_empty() {
        segs.push(t);
    }
    segs
}

fn tokenize_shell(seg: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    for ch in seg.chars() {
        if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '"' && !in_single {
            in_double = !in_double;
        } else if ch.is_whitespace() && !in_single && !in_double {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn has_file_redirect(seg: &str) -> bool {
    let chars: Vec<char> = seg.chars().collect();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '"' && !in_single {
            in_double = !in_double;
        } else if ch == '>' && !in_single && !in_double {
            let mut j = i + 1;
            if j < chars.len() && chars[j] == '>' {
                return true;
            }
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let rest: String = chars[j..].iter().collect();
            let rest_lower = rest.to_ascii_lowercase();
            let benign = rest_lower.starts_with("&1")
                || rest_lower.starts_with("&2")
                || rest_lower.starts_with("$null")
                || rest_lower.starts_with("nul ")
                || rest_lower == "nul";
            if !benign {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn extract_redirect_targets(seg: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let chars: Vec<char> = seg.chars().collect();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '"' && !in_single {
            in_double = !in_double;
        } else if ch == '>' && !in_single && !in_double {
            let mut j = i + 1;
            if j < chars.len() && chars[j] == '>' {
                j += 1;
            }
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() {
                let mut tok = String::new();
                let mut q: Option<char> = None;
                if chars[j] == '"' || chars[j] == '\'' {
                    q = Some(chars[j]);
                    j += 1;
                }
                while j < chars.len() {
                    let c = chars[j];
                    if let Some(qc) = q {
                        if c == qc {
                            break;
                        }
                    } else if c.is_whitespace() {
                        break;
                    }
                    tok.push(c);
                    j += 1;
                }
                let tl = tok.to_ascii_lowercase();
                if !tok.is_empty() && !tl.starts_with('&') && tl != "$null" && tl != "nul" {
                    targets.push(tok);
                }
            }
        }
        i += 1;
    }
    targets
}

fn looks_like_windows_abs(tok: &str) -> bool {
    let b = tok.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
    {
        return true;
    }
    if tok.starts_with(r"\\") && tok.len() > 2 {
        return true;
    }
    false
}

fn looks_like_posix_abs(tok: &str) -> bool {
    tok.starts_with('/')
        && tok.len() > 1
        && tok != "/dev/null"
        && !tok.starts_with("//")
}

fn find_outside_paths_in_segment(seg: &str, cwd: &Path, ws: &Path) -> Option<String> {
    let mut candidates: Vec<String> = extract_redirect_targets(seg);
    for raw_tok in tokenize_shell(seg) {
        // Strip leading flag names like -Path=C:\... or --file=..\x
        let tok = if let Some(idx) = raw_tok.find('=') {
            &raw_tok[idx + 1..]
        } else {
            raw_tok.as_str()
        };
        let cleaned = tok.trim_matches(|c| matches!(c, '"' | '\'' | '(' | ')' | ',' | ';'));
        if cleaned.is_empty() {
            continue;
        }
        if cleaned.starts_with("http://") || cleaned.starts_with("https://") {
            continue;
        }
        let is_abs = looks_like_windows_abs(cleaned)
            || (!cfg!(windows) && looks_like_posix_abs(cleaned));
        if is_abs
            || cleaned.starts_with("~\\")
            || cleaned.starts_with("~/")
            || cleaned == "~"
            || cleaned.starts_with("..")
                && (cleaned == ".." || cleaned.starts_with("..\\") || cleaned.starts_with("../"))
            || cleaned.contains("\\..")
            || cleaned.contains("/..")
        {
            candidates.push(cleaned.to_string());
        }
    }

    for cand in candidates {
        let lower = cand.to_ascii_lowercase();
        let resolved = if lower == "~" || lower.starts_with("~\\") || lower.starts_with("~/") {
            #[cfg(windows)]
            let fallback_home = PathBuf::from(r"C:\");
            #[cfg(not(windows))]
            let fallback_home = PathBuf::from("/");
            let home = dirs::home_dir().unwrap_or(fallback_home);
            let rest = cand.trim_start_matches('~').trim_start_matches(['\\', '/']);
            if rest.is_empty() {
                home
            } else {
                home.join(rest)
            }
        } else if looks_like_windows_abs(&cand) || (!cfg!(windows) && looks_like_posix_abs(&cand)) {
            PathBuf::from(&cand)
        } else {
            cwd.join(&cand)
        };
        if !is_within_workspace(&resolved, ws) {
            return Some(cand);
        }
    }
    None
}

fn contains_word_phrase(haystack_lower: &str, phrase: &str) -> bool {
    let bytes = haystack_lower.as_bytes();
    let pb = phrase.as_bytes();
    if pb.is_empty() || pb.len() > bytes.len() {
        return false;
    }
    let mut start = 0;
    while let Some(rel) = haystack_lower[start..].find(phrase) {
        let idx = start + rel;
        let end = idx + pb.len();
        let left_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric() && bytes[idx - 1] != b'_' && bytes[idx - 1] != b'-';
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric() && bytes[end] != b'_' && bytes[end] != b'-';
        if left_ok && right_ok {
            return true;
        }
        start = idx + 1;
    }
    false
}

pub fn check_powershell(
    cmd: &str,
    cwd: &str,
    workspace: &str,
    level: PermissionLevel,
) -> Result<(), String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() || level == PermissionLevel::Full {
        return Ok(());
    }

    let ws_trimmed = workspace.trim();
    let cwd_path = Path::new(cwd);
    let ws_path = if ws_trimmed.is_empty() {
        cwd_path
    } else {
        Path::new(ws_trimmed)
    };

    if !ws_trimmed.is_empty() && !is_within_workspace(cwd_path, ws_path) {
        return Err(format!(
            "Blocked in {} mode: working directory \"{}\" is outside workspace \"{}\". Switch permission to Full access to run commands outside the workspace.",
            level.label(),
            cwd,
            ws_trimmed
        ));
    }

    let lower = trimmed.to_ascii_lowercase();
    let segments = split_shell_segments(trimmed);

    if level == PermissionLevel::Sandbox {
        for forbidden in [
            "$(", "`", "|&", "&{", "& {", "&\"", "& \"", "&'", "& '", "[io.", "[system.io.",
            "[file]", "::write", "::delete", "::move", "::copy", "::create", "::append",
            "invoke-expression", "invoke-command", "start-process", "stop-process",
            "invoke-webrequest", "invoke-restmethod", "start-bitstransfer",
            "new-object net.webclient", "set-content", "add-content", "clear-content",
            "out-file", "remove-item", "move-item", "copy-item", "new-item", "rename-item",
            "set-item", "set-itemproperty", "remove-itemproperty", "set-executionpolicy",
            "powershell", "pwsh", "cmd.exe", "wscript", "cscript", "mshta", "taskkill",
            "setx", "reg.exe", "sc.exe", "shutdown", "stop-computer", "restart-computer",
            "diskpart", "bcdedit", "icacls", "takeown",
        ] {
            if lower.contains(forbidden) {
                return Err(format!(
                    "Blocked in Sandbox mode (read-only): `{trimmed}` uses disallowed construct `{forbidden}`. Switch permission to Standard or Full access."
                ));
            }
        }
        if has_file_redirect(trimmed) {
            return Err(format!(
                "Blocked in Sandbox mode (read-only): file output redirection (`>` / `>>`) is disabled in `{trimmed}`."
            ));
        }
        if let Some(outside) = find_outside_paths_in_segment(trimmed, cwd_path, ws_path) {
            return Err(format!(
                "Blocked in Sandbox mode: path \"{outside}\" is outside the active workspace \"{}\".",
                ws_path.display()
            ));
        }

        const READ_ONLY_CMDS: &[&str] = &[
            "get-childitem", "gci", "dir", "ls", "get-content", "gc", "cat", "type",
            "get-location", "gl", "pwd", "get-item", "gi", "get-itemproperty", "gp",
            "select-string", "sls", "findstr", "where.exe", "get-command", "gcm",
            "test-path", "resolve-path", "rvpa", "measure-object", "measure",
            "select-object", "select", "sort-object", "sort", "group-object",
            "where-object", "where", "?", "format-table", "ft", "format-list", "fl",
            "out-string", "write-output", "echo", "head", "tail", "wc", "tree",
            "rg", "fd", "find", "diff", "fc", "get-filehash", "get-date",
            "whoami", "hostname", "get-process", "gps", "ps",
            "convertfrom-json", "convertto-json", "compare-object", "clear", "cls",
            "clear-host", "cd", "set-location", "sl",
        ];
        const VERSION_ONLY_BINS: &[&str] = &[
            "node", "npm", "npx", "cargo", "rustc", "rustup", "python", "python3", "py",
            "go", "dotnet", "java",
        ];
        const GIT_READ_SUBS: &[&str] = &[
            "status", "log", "diff", "show", "rev-parse", "describe", "ls-files",
            "ls-tree", "blame", "shortlog", "grep",
        ];

        for seg in &segments {
            let toks = tokenize_shell(seg);
            if toks.is_empty() {
                continue;
            }
            let head = toks[0].to_ascii_lowercase();
            let head_base = Path::new(&head)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&head)
                .trim_end_matches(".exe");
            if head.starts_with('.') && head != "." {
                return Err(format!(
                    "Blocked in Sandbox mode (read-only): running script/binary `{}` is not allowed.",
                    toks[0]
                ));
            }
            if READ_ONLY_CMDS.contains(&head.as_str()) || READ_ONLY_CMDS.contains(&head_base) {
                continue;
            }
            if head_base == "git" {
                let mut allowed_git = false;
                if let Some(sub) = toks.get(1).map(|s| s.to_ascii_lowercase()) {
                    let rest: Vec<String> = toks.iter().skip(2).map(|s| s.to_ascii_lowercase()).collect();
                    if GIT_READ_SUBS.contains(&sub.as_str()) {
                        allowed_git = true;
                    } else if sub == "branch" {
                        allowed_git = !rest.iter().any(|a| {
                            matches!(a.as_str(), "-d" | "-m" | "--delete" | "--move" | "-f" | "--force")
                        }) && !rest.iter().any(|a| !a.starts_with('-'));
                    } else if sub == "tag" {
                        allowed_git = !rest.iter().any(|a| {
                            matches!(a.as_str(), "-d" | "-a" | "-s" | "--delete")
                        }) && !rest.iter().any(|a| !a.starts_with('-'));
                    } else if sub == "remote" {
                        allowed_git = rest.is_empty() || rest == ["-v"] || rest == ["show"];
                    } else if sub == "config" {
                        allowed_git = rest.iter().any(|a| matches!(a.as_str(), "--get" | "--list" | "-l"));
                    }
                }
                if allowed_git {
                    continue;
                }
                return Err(format!(
                    "Blocked in Sandbox mode (read-only): `{seg}` is not a read-only git command. Switch permission to Standard or Full access."
                ));
            }
            if VERSION_ONLY_BINS.contains(&head_base) {
                let args: Vec<&str> = toks.iter().skip(1).map(|s| s.as_str()).collect();
                if args.len() == 1 && matches!(args[0], "--version" | "-v" | "-V") {
                    continue;
                }
            }
            return Err(format!(
                "Blocked in Sandbox mode (read-only): `{seg}` is not an allowed read-only command. Switch permission to Standard or Full access."
            ));
        }
        return Ok(());
    }

    // Standard mode: workspace-scoped, block destructive OS/system commands and external mutations
    for danger in [
        "shutdown", "stop-computer", "restart-computer", "diskpart", "bcdedit",
        "format-volume", "clear-disk", "initialize-disk", "vssadmin", "cipher /w",
        "set-executionpolicy", "reg add", "reg delete", "reg import", "reg load",
        "reg save", "net user", "net localgroup", "sc.exe delete", "sc delete",
        "takeown", "icacls", "schtasks /create", "schtasks /delete",
        "new-service", "remove-service", "stop-service", "hklm:",
    ] {
        if contains_word_phrase(&lower, danger) {
            return Err(format!(
                "Blocked in Standard mode: destructive/system command `{danger}` requires Full access."
            ));
        }
    }

    const MUTATING_FS_CMDS: &[&str] = &[
        "remove-item", "ri", "rm", "del", "erase", "rmdir", "rd",
        "set-content", "sc", "add-content", "ac", "clear-content", "clc", "out-file",
        "new-item", "ni", "mkdir", "md", "move-item", "mi", "mv", "move",
        "copy-item", "ci", "cp", "copy", "rename-item", "rni", "ren",
        "robocopy", "xcopy", "attrib", "mklink",
        "set-location", "sl", "cd", "push-location", "pushd",
    ];

    for seg in &segments {
        let toks = tokenize_shell(seg);
        if toks.is_empty() {
            continue;
        }
        let head = toks[0].to_ascii_lowercase();
        if head == "format" || head == "format.com" {
            return Err(
                "Blocked in Standard mode: `format` requires Full access.".to_string(),
            );
        }
        let is_mut = MUTATING_FS_CMDS.contains(&head.as_str()) || has_file_redirect(seg);
        if is_mut {
            if let Some(outside) = find_outside_paths_in_segment(seg, cwd_path, ws_path) {
                return Err(format!(
                    "Blocked in Standard mode: `{seg}` targets \"{outside}\", which is outside workspace \"{}\". Switch permission to Full access to modify paths outside the workspace.",
                    ws_path.display()
                ));
            }
        }
    }

    Ok(())
}

pub fn prompt_rules(level: PermissionLevel) -> &'static str {
    match level {
        PermissionLevel::Sandbox => "- Active Permission: **Sandbox (Read-Only)** — Read/list files & read-only PowerShell strictly inside workspace; no file writes/deletes, docs, git mutations, PTY writes, or desktop control. Browser read-only (no click/type/select/drag). Planning/work-items OK; no schedule/workflow/skill/MCP mutations.",
        PermissionLevel::Standard => "- Active Permission: **Standard (Workspace)** — Full file, shell, git, PTY, and document access inside workspace (paths outside workspace and destructive OS commands blocked). Full browser access; desktop read-only (no mouse/keyboard action). Full access to planning, schedules, workflows, skills, and MCP.",
        PermissionLevel::Full => "- Active Permission: **Full (Whole PC)** — Unrestricted file, shell, git, PTY, browser, desktop (`computer_action`), planning, schedules, workflows, skills, and MCP access.",
    }
}

pub fn mode_prompt_rules(mode: &str) -> &'static str {
    match mode.trim().to_ascii_lowercase().as_str() {
        "goal" => "- Active Mode: **Autonomous Goal Loop** — Work each message as a goal mission: reuse the active goal record, break work into tasks, verify with real checks, and mark it `completed` with proof (or `paused` / `ask_user` `final` if blocked). Zeto auto-continues while active.",
        "plan" => "- Active Mode: **Plan (Draft Only)** — Do NOT execute or deliver the final answer yet. Mutating tools, `web_search`, `browser_fetch`, sub-agents, workflows, schedules, MCP, and `set_chat_mode` are blocked until approved. Do minimal local reads if needed, save a numbered `draft` plan via `create_plan`, and reply in 1–2 sentences pointing to the plan card (do NOT call `ask_user`).",
        "compact" => "- Active Mode: **Compact** — Keep responses and context concise and tightly summarized.",
        _ => "- Active Mode: **Task** — For 2+ distinct items, create todos via `create_task` and finish/verify one at a time (`in_progress` → `done`). For single questions or quick edits, answer directly.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_containment_blocks_prefix_spoof_and_traversal() {
        #[cfg(windows)]
        {
            let ws = Path::new(r"D:\Workspace\Project");
            assert!(is_within_workspace(Path::new(r"D:\Workspace\Project"), ws));
            assert!(is_within_workspace(Path::new(r"D:\Workspace\Project\src\App.tsx"), ws));
            assert!(is_within_workspace(Path::new(r"d:/workspace/project/src/../README.md"), ws));
            assert!(!is_within_workspace(Path::new(r"D:\Workspace\Project2\file.txt"), ws));
            assert!(!is_within_workspace(Path::new(r"D:\OtherRepo\README.md"), ws));
            assert!(!is_within_workspace(Path::new(r"D:\Workspace\Project\..\secret.txt"), ws));
            assert!(!is_within_workspace(Path::new(r"C:\Windows\System32\cmd.exe"), ws));
        }
        #[cfg(not(windows))]
        {
            let ws = Path::new("/tmp/zeto-workspace");
            assert!(is_within_workspace(Path::new("/tmp/zeto-workspace"), ws));
            assert!(is_within_workspace(Path::new("/tmp/zeto-workspace/src/App.tsx"), ws));
            assert!(is_within_workspace(Path::new("/tmp/zeto-workspace/src/../README.md"), ws));
            assert!(!is_within_workspace(Path::new("/tmp/zeto-workspace2/file.txt"), ws));
            assert!(!is_within_workspace(Path::new("/tmp/zeto-workspace/../secret.txt"), ws));
            assert!(!is_within_workspace(Path::new("/etc/passwd"), ws));
        }
    }

    #[test]
    fn read_and_write_path_rules() {
        #[cfg(windows)]
        let (ws, inside, outside) = (
            Some(r"D:\Workspace\Project"),
            Path::new(r"D:\Workspace\Project\notes.txt"),
            Path::new(r"D:\OtherRepo\notes.txt"),
        );
        #[cfg(not(windows))]
        let (ws, inside, outside) = (
            Some("/tmp/zeto-workspace"),
            Path::new("/tmp/zeto-workspace/notes.txt"),
            Path::new("/tmp/other/notes.txt"),
        );

        assert!(check_read_path(inside, ws, PermissionLevel::Sandbox).is_ok());
        assert!(check_read_path(outside, ws, PermissionLevel::Sandbox).is_err());
        assert!(check_write_path(inside, ws, PermissionLevel::Sandbox).is_err());

        assert!(check_read_path(inside, ws, PermissionLevel::Standard).is_ok());
        assert!(check_read_path(outside, ws, PermissionLevel::Standard).is_err());
        assert!(check_write_path(inside, ws, PermissionLevel::Standard).is_ok());
        assert!(check_write_path(outside, ws, PermissionLevel::Standard).is_err());

        assert!(check_read_path(outside, ws, PermissionLevel::Full).is_ok());
        assert!(check_write_path(outside, ws, PermissionLevel::Full).is_ok());
    }

    #[test]
    fn tool_matrix_matches_policy() {
        assert!(check_tool("create_goal", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("create_plan", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("create_task", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("set_chat_mode", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("list_work_items", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("browser_read", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("browser_snapshot", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("browser_network", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("browser_wait", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("grep_search", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("edit_file", PermissionLevel::Sandbox).is_err());
        assert!(check_tool("delete_file", PermissionLevel::Sandbox).is_err());
        assert!(check_tool("browser_click", PermissionLevel::Sandbox).is_err());
        assert!(check_tool("browser_select", PermissionLevel::Sandbox).is_err());
        assert!(check_tool("browser_drag", PermissionLevel::Sandbox).is_err());
        assert!(check_tool("list_windows", PermissionLevel::Sandbox).is_err());
        assert!(check_tool("create_schedule", PermissionLevel::Sandbox).is_err());
        assert!(check_tool("list_workflows", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("get_workflow", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("web_search", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("list_skills", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("use_skill", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("list_mcp_servers", PermissionLevel::Sandbox).is_ok());
        assert!(check_tool("create_skill", PermissionLevel::Sandbox).is_err());
        assert!(check_tool("create_mcp_server", PermissionLevel::Sandbox).is_err());
        assert!(check_tool("create_skill", PermissionLevel::Standard).is_ok());
        assert!(check_tool("create_mcp_server", PermissionLevel::Standard).is_ok());
        assert!(check_tool("create_workflow", PermissionLevel::Sandbox).is_err());
        assert!(check_tool("update_workflow", PermissionLevel::Sandbox).is_err());
        assert!(check_tool("delete_workflow", PermissionLevel::Sandbox).is_err());
        assert!(check_tool("run_workflow", PermissionLevel::Sandbox).is_err());
        assert!(check_tool("create_document", PermissionLevel::Sandbox).is_err());

        assert!(check_tool("edit_file", PermissionLevel::Standard).is_ok());
        assert!(check_tool("delete_file", PermissionLevel::Standard).is_ok());
        assert!(check_tool("browser_click", PermissionLevel::Standard).is_ok());
        assert!(check_tool("browser_select", PermissionLevel::Standard).is_ok());
        assert!(check_tool("browser_drag", PermissionLevel::Standard).is_ok());
        assert!(check_tool("list_windows", PermissionLevel::Standard).is_ok());
        assert!(check_tool("create_schedule", PermissionLevel::Standard).is_ok());
        assert!(check_tool("create_workflow", PermissionLevel::Standard).is_ok());
        assert!(check_tool("update_workflow", PermissionLevel::Standard).is_ok());
        assert!(check_tool("delete_workflow", PermissionLevel::Standard).is_ok());
        assert!(check_tool("run_workflow", PermissionLevel::Standard).is_ok());
        assert!(check_tool("create_document", PermissionLevel::Standard).is_ok());
        assert!(check_tool("computer_action", PermissionLevel::Standard).is_err());

        assert!(check_tool("computer_action", PermissionLevel::Full).is_ok());
    }

    #[test]
    fn powershell_policy_enforced() {
        #[cfg(windows)]
        let (ws, outside_dir, outside_file) = (
            r"D:\Workspace\Project",
            r"C:\Windows",
            r"D:\outside.txt",
        );
        #[cfg(not(windows))]
        let (ws, outside_dir, outside_file) = (
            "/tmp/zeto-workspace",
            "/etc",
            "/tmp/outside.txt",
        );
        assert!(check_powershell("dir", ws, ws, PermissionLevel::Sandbox).is_ok());
        assert!(check_powershell("git status | Select-String modified", ws, ws, PermissionLevel::Sandbox).is_ok());
        assert!(check_powershell("git log -n 5", ws, ws, PermissionLevel::Sandbox).is_ok());
        assert!(check_powershell("echo hi > out.txt", ws, ws, PermissionLevel::Sandbox).is_err());
        assert!(check_powershell("Remove-Item foo.txt", ws, ws, PermissionLevel::Sandbox).is_err());
        assert!(check_powershell("git commit -m x", ws, ws, PermissionLevel::Sandbox).is_err());
        assert!(check_powershell(&format!("ls {outside_dir}"), ws, ws, PermissionLevel::Sandbox).is_err());
        assert!(check_powershell("npm run build", ws, ws, PermissionLevel::Sandbox).is_err());
        assert!(check_powershell("node --version", ws, ws, PermissionLevel::Sandbox).is_ok());
        assert!(check_powershell("node -e '1'", ws, ws, PermissionLevel::Sandbox).is_err());

        assert!(check_powershell("npm run build", ws, ws, PermissionLevel::Standard).is_ok());
        assert!(check_powershell("Remove-Item ./tmp.txt", ws, ws, PermissionLevel::Standard).is_ok());
        assert!(check_powershell(&format!("rm {outside_file}"), ws, ws, PermissionLevel::Standard).is_err());
        assert!(check_powershell(&format!("echo hi > {outside_file}"), ws, ws, PermissionLevel::Standard).is_err());
        assert!(check_powershell("shutdown /s /t 0", ws, ws, PermissionLevel::Standard).is_err());
        assert!(check_powershell("dir", outside_dir, ws, PermissionLevel::Standard).is_err());

        assert!(check_powershell("shutdown /s /t 0", outside_dir, ws, PermissionLevel::Full).is_ok());
    }
}
