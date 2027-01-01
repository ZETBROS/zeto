use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const REPO: &str = "ZETBROS/zeto";
const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");

const ORBIT_GLYPHS: &[&str] = &["◜", "◠", "◝", "◞", "◡", "◟"];

const BANNER_BG: &str = "\x1b[48;2;8;20;38m";
const BANNER_WHITE: &str = "\x1b[38;2;240;246;252m";
const BANNER_O_PULSE: &[&str] = &[
    "\x1b[38;2;0;174;207m",   // #00aecf (ZetBros cyan-teal)
    "\x1b[38;2;34;211;238m",  // #22d3ee
    "\x1b[38;2;56;189;248m",  // #38bdf8
    "\x1b[38;2;0;174;207m",   // #00aecf
];

fn banner_glyph(ch: char) -> &'static [&'static str; 6] {
    match ch {
        'Z' => &["███████╗", "╚══███╔╝", "  ███╔╝ ", " ███╔╝  ", "███████╗", "╚══════╝"],
        'E' => &["███████╗", "██╔════╝", "█████╗  ", "██╔══╝  ", "███████╗", "╚══════╝"],
        'T' => &["████████╗", "╚══██╔══╝", "   ██║   ", "   ██║   ", "   ██║   ", "   ╚═╝   "],
        'O' => &[" ██████╗ ", "██╔═══██╗", "██║   ██║", "██║   ██║", "╚██████╔╝", " ╚═════╝ "],
        'B' => &["██████╗ ", "██╔══██╗", "██████╔╝", "██╔══██╗", "██████╔╝", "╚═════╝ "],
        'Y' => &["██╗   ██╗", "╚██╗ ██╔╝", " ╚████╔╝ ", "  ╚██╔╝  ", "   ██║   ", "   ╚═╝   "],
        'R' => &["██████╗ ", "██╔══██╗", "██████╔╝", "██╔══██╗", "██║  ██║", "╚═╝  ╚═╝"],
        'S' => &["███████╗", "██╔════╝", "███████╗", "╚════██║", "███████║", "╚══════╝"],
        _ => &["        "; 6],
    }
}

fn enable_windows_vt() {
    #[cfg(windows)]
    unsafe {
        const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
        const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
        extern "system" {
            fn SetConsoleOutputCP(w_code_page_id: u32) -> i32;
            fn GetStdHandle(n_std_handle: u32) -> isize;
            fn GetConsoleMode(h_console_handle: isize, lp_mode: *mut u32) -> i32;
            fn SetConsoleMode(h_console_handle: isize, dw_mode: u32) -> i32;
        }
        let _ = SetConsoleOutputCP(65001);
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        if handle != 0 && handle != -1 {
            let mut mode = 0u32;
            if GetConsoleMode(handle, &mut mode) != 0 {
                let _ = SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
            }
        }
    }
}

fn use_color() -> bool {
    std::env::var_os("NO_COLOR").is_none() && io::stdout().is_terminal()
}

fn render_zeto_banner(out: &mut impl Write, o_color: Option<&str>) {
    let words = ["ZETO", "BY", "ZETBROS"];
    let width_of = |w: &str| -> usize {
        w.chars().map(|c| banner_glyph(c)[0].chars().count()).sum()
    };
    let width = words.iter().map(|w| width_of(w)).max().unwrap_or(0) + 8;
    let reset = "\x1b[0m";

    let write_blank = |out: &mut dyn Write| {
        if o_color.is_some() {
            let _ = writeln!(out, "{BANNER_BG}{}{reset}", " ".repeat(width));
        } else {
            let _ = writeln!(out);
        }
    };

    write_blank(out);
    for w in words {
        let wlen = width_of(w);
        let left = (width.saturating_sub(wlen)) / 2;
        let right = width.saturating_sub(left + wlen);
        for row in 0..6 {
            if let Some(oc) = o_color {
                let _ = write!(out, "{BANNER_BG}{}", " ".repeat(left));
                for ch in w.chars() {
                    let fg = if ch == 'O' { oc } else { BANNER_WHITE };
                    let _ = write!(out, "{fg}{}", banner_glyph(ch)[row]);
                }
                let _ = writeln!(out, "{}{reset}", " ".repeat(right));
            } else {
                let _ = write!(out, "{}", " ".repeat(left));
                for ch in w.chars() {
                    let _ = write!(out, "{}", banner_glyph(ch)[row]);
                }
                let _ = writeln!(out);
            }
        }
        write_blank(out);
    }
}

fn play_o_banner(cycles: usize) {
    let color = use_color();
    let mut out = io::stdout();

    if !color {
        render_zeto_banner(&mut out, None);
        let _ = writeln!(out, "Zeto CLI v{CLI_VERSION} — by ZetBros\n");
        let _ = out.flush();
        return;
    }

    let total_rows = 22; // 4 blank rows + 3 * 6 glyph rows
    let steps = BANNER_O_PULSE.len() * cycles.max(1);
    let _ = write!(out, "\x1b[?25l");
    for step in 0..steps {
        if step > 0 {
            let _ = write!(out, "\x1b[{total_rows}A");
        }
        let oc = BANNER_O_PULSE[step % BANNER_O_PULSE.len()];
        render_zeto_banner(&mut out, Some(oc));
        let _ = out.flush();
        if step + 1 < steps {
            thread::sleep(Duration::from_millis(120));
        }
    }
    let _ = write!(out, "\x1b[?25h\n");
    let _ = out.flush();
}

struct Spinner {
    done: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Spinner {
    fn start(label: &str) -> Self {
        let done = Arc::new(AtomicBool::new(false));
        let flag = done.clone();
        let msg = label.to_string();
        let color = use_color();
        let handle = if color {
            Some(thread::spawn(move || {
                let mut i = 0usize;
                let mut out = io::stdout();
                while !flag.load(Ordering::Relaxed) {
                    let g = ORBIT_GLYPHS[i % ORBIT_GLYPHS.len()];
                    let c = BANNER_O_PULSE[(i / 2) % BANNER_O_PULSE.len()];
                    let _ = write!(out, "\r  \x1b[38;2;59;130;246mZet{c}{g}\x1b[0m  {msg}");
                    let _ = out.flush();
                    thread::sleep(Duration::from_millis(75));
                    i += 1;
                }
            }))
        } else {
            println!("  ZetO  {msg}");
            None
        };
        Self { done, handle }
    }

    fn finish(mut self, final_msg: &str, ok: bool) {
        self.done.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
            let sym = if ok {
                "\x1b[38;2;52;211;153mO\x1b[0m"
            } else {
                "\x1b[38;2;248;113;113m!\x1b[0m"
            };
            println!("\r  \x1b[38;2;59;130;246mZet{sym}  {final_msg}          ");
        } else {
            println!("  ZetO  {final_msg}");
        }
    }
}

impl Drop for Spinner {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("Zeto").join("data");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Zeto")
                .join("data");
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join("Zeto").join("data");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".local/share/Zeto/data");
        }
    }
    PathBuf::from("data")
}

fn installed_binary() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let mut cands = Vec::new();
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            cands.push(PathBuf::from(local).join("Zeto").join("zeto.exe"));
        }
        cands.push(PathBuf::from(r"C:\Program Files\Zeto\zeto.exe"));
        return cands.into_iter().find(|p| p.is_file());
    }
    #[cfg(target_os = "macos")]
    {
        let mut cands = vec![PathBuf::from("/Applications/Zeto.app")];
        if let Some(home) = std::env::var_os("HOME") {
            cands.push(PathBuf::from(home).join("Applications/Zeto.app"));
        }
        return cands.into_iter().find(|p| p.exists());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut cands = vec![PathBuf::from("/usr/bin/zeto"), PathBuf::from("/usr/local/bin/zeto")];
        if let Some(home) = std::env::var_os("HOME") {
            cands.push(PathBuf::from(home).join(".local/bin/zeto"));
        }
        return cands.into_iter().find(|p| p.is_file());
    }
}

fn extract_json_str(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let colon = rest.find(':')?;
    let val = rest[colon + 1..].trim_start();
    let inner = val.strip_prefix('"')?;
    let end = inner.find('"')?;
    Some(inner[..end].to_string())
}

fn fetch_latest_version() -> Option<String> {
    let url = format!("https://github.com/{REPO}/releases/latest/download/latest.json");
    let out = Command::new("curl")
        .args(["-fsSL", "--max-time", "12", &url])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let body = String::from_utf8_lossy(&out.stdout);
    extract_json_str(&body, "version")
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches('v');
    let mut parts = clean.split('.').map(|p| {
        p.split(['-', '+']).next().unwrap_or(p).parse::<u64>().ok()
    });
    Some((parts.next()??, parts.next()??, parts.next()??))
}

fn run_wrapper(dry_run: bool, version_arg: Option<&str>) -> i32 {
    let sp = Spinner::start(if dry_run {
        "Preparing dry-run installer check..."
    } else {
        "Downloading and launching Zeto installer..."
    });

    #[cfg(windows)]
    let status = {
        let mut ps_cmd = format!(
            "$s = (Invoke-WebRequest -Uri 'https://raw.githubusercontent.com/{REPO}/main/install.ps1' -UseBasicParsing).Content; $f = Join-Path $env:TEMP 'zeto-install-cli.ps1'; Set-Content -Path $f -Value $s; & $f"
        );
        if let Some(v) = version_arg {
            ps_cmd.push_str(&format!(" -Version '{v}'"));
        }
        if dry_run {
            ps_cmd.push_str(" -DryRun");
        }
        Command::new("powershell.exe")
            .args(["-NoLogo", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_cmd])
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status()
    };

    #[cfg(not(windows))]
    let status = {
        let mut args = Vec::new();
        if let Some(v) = version_arg {
            args.push("--version");
            args.push(v);
        }
        if dry_run {
            args.push("--dry-run");
        }
        let sh_cmd = format!(
            "curl -fsSL https://raw.githubusercontent.com/{REPO}/main/install.sh | sh -s -- {}",
            args.join(" ")
        );
        Command::new("sh")
            .args(["-c", &sh_cmd])
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status()
    };

    match status {
        Ok(s) if s.success() => {
            sp.finish("Installer wrapper completed.", true);
            0
        }
        Ok(s) => {
            sp.finish(&format!("Installer exited with code {:?}.", s.code()), false);
            s.code().unwrap_or(1)
        }
        Err(e) => {
            sp.finish(&format!("Could not run installer: {e}"), false);
            1
        }
    }
}

fn cmd_doctor() {
    let sp = Spinner::start("Checking local Zeto installation & latest release...");
    let bin = installed_binary();
    let ddir = data_dir();
    let db_exists = ddir.join("zeto.redb").is_file();
    let bugs_dir = ddir.join("bug-reports");
    let bugs_count = std::fs::read_dir(&bugs_dir)
        .ok()
        .map(|it| it.flatten().filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json")).count())
        .unwrap_or(0);
    let latest = fetch_latest_version();
    sp.finish("Diagnostics complete.", true);

    println!();
    println!("  CLI version      : v{CLI_VERSION}");
    println!(
        "  Desktop binary   : {}",
        bin.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "Not installed".into())
    );
    println!("  Local database   : {}", if db_exists { "Ready" } else { "Not initialized yet" });
    println!(
        "  Bug reports dir  : {} ({bugs_count} report(s))",
        if bugs_dir.is_dir() { "Ready" } else { "Missing" }
    );
    println!(
        "  Latest release   : {}",
        latest.map(|v| format!("v{v}")).unwrap_or_else(|| "Unreachable".into())
    );
}

fn cmd_open() -> i32 {
    let Some(bin) = installed_binary() else {
        eprintln!("Zeto desktop app is not installed yet. Run: zeto install");
        return 1;
    };
    let sp = Spinner::start(&format!("Launching {}...", bin.display()));
    #[cfg(target_os = "macos")]
    let res = Command::new("open").arg(&bin).spawn();
    #[cfg(not(target_os = "macos"))]
    let res = Command::new(&bin).spawn();
    match res {
        Ok(_) => {
            sp.finish("Zeto launched!", true);
            0
        }
        Err(e) => {
            sp.finish(&format!("Failed to launch Zeto: {e}"), false);
            1
        }
    }
}

fn print_help() {
    println!("Usage: zeto <command> [options]\n");
    println!("Commands:");
    println!("  banner             Show the ZETO BY ZETBROS banner");
    println!("  install [--dry-run] [--version <tag>]   Install Zeto for this OS/arch");
    println!("  update  [--dry-run]                     Check and install the latest release");
    println!("  doctor | status    Inspect installation, database, bug reports & latest version");
    println!("  open               Launch the installed Zeto desktop app");
    println!("  version            Print Zeto CLI version");
    let _ = Path::new("");
}

fn main() {
    enable_windows_vt();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("banner");
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let version_arg = args
        .iter()
        .position(|a| a == "--version")
        .and_then(|i| args.get(i + 1).map(|s| s.as_str()));

    let code = match cmd {
        "banner" => {
            play_o_banner(2);
            print_help();
            0
        }
        "version" | "-v" | "--version" => {
            println!("zeto-cli v{CLI_VERSION}");
            0
        }
        "help" | "-h" | "--help" => {
            print_help();
            0
        }
        "doctor" | "status" => {
            play_o_banner(1);
            cmd_doctor();
            0
        }
        "install" => {
            play_o_banner(1);
            run_wrapper(dry_run, version_arg)
        }
        "update" => {
            play_o_banner(1);
            let sp = Spinner::start("Checking ZETBROS/zeto for updates...");
            let latest = fetch_latest_version();
            match latest {
                Some(ref lv) => {
                    let is_newer = match (parse_semver(lv), parse_semver(CLI_VERSION)) {
                        (Some(a), Some(b)) => a > b,
                        _ => lv != CLI_VERSION,
                    };
                    if is_newer || dry_run {
                        sp.finish(&format!("Latest release: v{lv} (current CLI: v{CLI_VERSION})"), true);
                        run_wrapper(dry_run, Some(lv))
                    } else {
                        sp.finish(&format!("Already up to date (v{lv})."), true);
                        0
                    }
                }
                None => {
                    sp.finish("Could not check latest release right now.", false);
                    1
                }
            }
        }
        "open" => cmd_open(),
        other => {
            eprintln!("Unknown command: {other}\n");
            print_help();
            2
        }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_latest_json_version_and_semver() {
        let sample = r#"{ "version": "0.1.2", "pub_date": "2026-12-30T00:00:00Z" }"#;
        assert_eq!(extract_json_str(sample, "version").as_deref(), Some("0.1.2"));
        assert_eq!(parse_semver("v0.1.2"), Some((0, 1, 2)));
        assert!(parse_semver("0.1.2").unwrap() > parse_semver("0.1.1").unwrap());
        assert_eq!(parse_semver("bad"), None);
    }
}
