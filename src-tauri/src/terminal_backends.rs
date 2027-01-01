use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum TerminalBackendKind {
    #[default]
    Local,
    Docker,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum DockerNetworkMode {
    None,
    Allowlist {
        #[serde(default = "default_allowlist_network")]
        network_name: String,
        #[serde(default)]
        allowed_hosts: Vec<String>,
    },
}

impl Default for DockerNetworkMode {
    fn default() -> Self {
        Self::None
    }
}

fn default_allowlist_network() -> String {
    "zeto-egress-allowlist".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DockerMount {
    pub host_path: PathBuf,
    pub container_path: String,
    #[serde(default = "default_true")]
    pub read_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DockerSandboxConfig {
    pub image: String,
    #[serde(default = "default_workdir")]
    pub workdir: String,
    #[serde(default = "default_true")]
    pub read_only_root: bool,
    #[serde(default)]
    pub network: DockerNetworkMode,
    #[serde(default = "default_non_root_user")]
    pub user: String,
    #[serde(default = "default_memory_mb")]
    pub memory_mb: u64,
    #[serde(default = "default_cpus")]
    pub cpus: String,
    #[serde(default = "default_pids_limit")]
    pub pids_limit: u32,
    #[serde(default)]
    pub mounts: Vec<DockerMount>,
    #[serde(default)]
    pub env: Vec<(String, String)>,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
}

fn default_true() -> bool {
    true
}

fn default_workdir() -> String {
    "/workspace".to_string()
}

fn default_non_root_user() -> String {
    "65532:65532".to_string()
}

fn default_memory_mb() -> u64 {
    512
}

fn default_cpus() -> String {
    "1.0".to_string()
}

fn default_pids_limit() -> u32 {
    256
}

fn default_timeout_secs() -> u64 {
    120
}

const SENSITIVE_COMPONENTS: [&str; 19] = [
    ".ssh",
    ".gnupg",
    ".aws",
    ".kube",
    ".docker",
    ".npmrc",
    ".netrc",
    ".pypirc",
    ".env",
    "credentials",
    "credentials.json",
    "secrets",
    "vault",
    "zeto.redb",
    "zeto.redb-wal",
    "zeto.redb-shm",
    "docker.sock",
    "id_rsa",
    "id_ed25519",
];

const BLOCKED_CONTAINER_ROOTS: [&str; 11] = [
    "/", "/etc", "/proc", "/sys", "/dev", "/var/run", "/root", "/usr", "/bin", "/sbin", "/lib",
];

const BLOCKED_ENV_NAMES: [&str; 6] = [
    "LD_PRELOAD",
    "LD_LIBRARY_PATH",
    "DYLD_INSERT_LIBRARIES",
    "DOCKER_HOST",
    "DOCKER_TLS_VERIFY",
    "DOCKER_CERT_PATH",
];

const BLOCKED_HOST_UNIX_PREFIXES: [&str; 7] = [
    "/etc", "/proc", "/sys", "/dev", "/var/run", "/root", "/boot",
];

fn has_control_chars(s: &str) -> bool {
    s.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
}

fn normalize_win_component(seg: &str, case_insensitive: bool) -> String {
    // Strip NTFS alternate data stream suffixes (e.g. `.env::$DATA` -> `.env`).
    let without_ads = seg.split(':').next().unwrap_or(seg);
    // Preserve parent-directory traversal segments before trimming trailing dots.
    if without_ads.trim_end_matches(' ') == ".." {
        return "..".to_string();
    }
    // Strip Windows trailing dots and spaces (e.g. `.ssh.` / `data ` -> `.ssh` / `data`).
    let trimmed = without_ads.trim_end_matches(['.', ' ']);
    if case_insensitive {
        trimmed.to_ascii_lowercase()
    } else {
        trimmed.to_string()
    }
}

/// Normalize path separators, strip Windows verbatim/device prefixes, and normalize components.
fn normalized_segments(path: &Path) -> (Option<String>, Vec<String>, bool) {
    let raw = path.to_string_lossy().replace('\\', "/");
    let stripped = if let Some(unc) = raw
        .strip_prefix("//?/UNC/")
        .or_else(|| raw.strip_prefix("//?/unc/"))
        .or_else(|| raw.strip_prefix("//./UNC/"))
        .or_else(|| raw.strip_prefix("//./unc/"))
    {
        format!("//{unc}")
    } else if let Some(rest) = raw
        .strip_prefix("//?/")
        .or_else(|| raw.strip_prefix("//./"))
    {
        rest.to_string()
    } else {
        raw
    };
    let mut drive: Option<String> = None;
    let rest = if stripped.len() >= 2
        && stripped.as_bytes()[0].is_ascii_alphabetic()
        && stripped.as_bytes()[1] == b':'
    {
        drive = Some(stripped[..2].to_ascii_lowercase());
        &stripped[2..]
    } else {
        stripped.as_str()
    };
    let has_root = rest.starts_with('/');
    let case_insensitive = cfg!(windows) || drive.is_some();
    let segs: Vec<String> = rest
        .split('/')
        .filter(|s| !s.is_empty() && *s != ".")
        .map(|s| normalize_win_component(s, case_insensitive))
        .filter(|s| !s.is_empty())
        .collect();
    (drive, segs, has_root)
}

fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    let replaced = raw.replace('\\', "/");
    if let Some(unc) = replaced
        .strip_prefix("//?/UNC/")
        .or_else(|| replaced.strip_prefix("//?/unc/"))
        .or_else(|| replaced.strip_prefix("//./UNC/"))
        .or_else(|| replaced.strip_prefix("//./unc/"))
    {
        return PathBuf::from(format!("\\\\{}", unc.replace('/', "\\")));
    }
    if let Some(rest) = replaced
        .strip_prefix("//?/")
        .or_else(|| replaced.strip_prefix("//./"))
    {
        if rest.len() >= 2 && rest.as_bytes()[0].is_ascii_alphabetic() && rest.as_bytes()[1] == b':'
        {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

/// Canonicalize the deepest existing ancestor of `path` and re-append any non-existent leaf segments.
/// Defeats symlinked parent directory escapes even when the target leaf does not exist yet.
fn canonicalize_best_effort(path: &Path) -> PathBuf {
    let mut tail = Vec::new();
    let mut cur = path.to_path_buf();
    loop {
        if let Ok(canon) = std::fs::canonicalize(&cur) {
            let mut out = canon;
            for seg in tail.into_iter().rev() {
                out.push(seg);
            }
            return out;
        }
        match cur.file_name() {
            Some(name) => {
                tail.push(name.to_os_string());
                if !cur.pop() {
                    break;
                }
            }
            None => break,
        }
    }
    path.to_path_buf()
}

fn path_is_equal_or_parent_of(candidate: &Path, target: &Path) -> bool {
    let (cd, cs, cr) = normalized_segments(candidate);
    let (td, ts, tr) = normalized_segments(target);
    if cd != td || cr != tr {
        return false;
    }
    cs.len() <= ts.len() && ts[..cs.len()] == cs[..]
}

fn check_host_path_sensitive(path: &Path, data_dir: Option<&Path>) -> Result<(), String> {
    let raw = path.to_string_lossy();
    if raw.trim().is_empty() {
        return Err("Docker mount host path is required.".to_string());
    }
    if has_control_chars(&raw) || raw.contains([',', '"', '=']) {
        return Err("Docker mount host path contains disallowed characters.".to_string());
    }
    let (drive, segs, is_abs) = normalized_segments(path);
    if !is_abs {
        return Err("Docker mount host path must be absolute.".to_string());
    }
    if segs.iter().any(|s| s == "..") {
        return Err("Docker mount host path must not contain parent '..' traversal.".to_string());
    }
    if segs.is_empty() {
        return Err("Refusing to mount filesystem root into Docker sandbox.".to_string());
    }

    // Block sensitive Unix system directories.
    if drive.is_none() && is_abs {
        let joined = format!("/{}", segs.join("/"));
        for prefix in BLOCKED_HOST_UNIX_PREFIXES {
            if joined == prefix || joined.starts_with(&format!("{prefix}/")) {
                return Err(format!(
                    "Refusing to mount sensitive host directory '{prefix}'."
                ));
            }
        }
    }

    // Block sensitive Windows system roots.
    if drive.is_some() && is_abs {
        let first = segs[0].as_str();
        if matches!(first, "windows" | "programdata") {
            return Err(format!(
                "Refusing to mount sensitive Windows directory '{first}'."
            ));
        }
    }

    for seg in &segs {
        let lower = seg.to_ascii_lowercase();
        if SENSITIVE_COMPONENTS.contains(&lower.as_str()) || lower.starts_with(".env.") {
            return Err(format!(
                "Refusing to mount sensitive path component '{seg}'."
            ));
        }
    }

    if let Some(dd) = data_dir {
        if path_is_equal_or_parent_of(path, dd) {
            return Err(
                "Refusing to mount Zeto data directory or any parent of it into Docker sandbox."
                    .to_string(),
            );
        }
        if path_is_equal_or_parent_of(dd, path) {
            return Err(
                "Refusing to mount any path inside Zeto data directory into Docker sandbox."
                    .to_string(),
            );
        }
    }
    Ok(())
}

fn resolve_and_validate_docker_mount(
    host_path: &Path,
    container_path: &str,
    data_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    let abs_data_dir = data_dir.map(|dd| {
        if dd.is_relative() {
            std::env::current_dir()
                .map(|cwd| cwd.join(dd))
                .unwrap_or_else(|_| dd.to_path_buf())
        } else {
            dd.to_path_buf()
        }
    });
    let canon_data_dir = abs_data_dir.as_deref().map(canonicalize_best_effort);

    check_host_path_sensitive(host_path, abs_data_dir.as_deref())?;
    if let Some(cd) = canon_data_dir.as_deref() {
        check_host_path_sensitive(host_path, Some(cd))?;
    }

    // Re-check canonicalized deepest existing ancestor to defeat symlinked parent escapes.
    let resolved_host = canonicalize_best_effort(host_path);
    check_host_path_sensitive(&resolved_host, abs_data_dir.as_deref())?;
    if let Some(cd) = canon_data_dir.as_deref() {
        check_host_path_sensitive(&resolved_host, Some(cd))?;
    }

    if has_control_chars(container_path) || container_path.contains([',', '"', '=']) {
        return Err("Docker container mount path contains disallowed characters.".to_string());
    }
    let ct = container_path.trim();
    if !ct.starts_with('/') {
        return Err("Docker container mount path must be absolute (start with '/').".to_string());
    }
    let ct_segs: Vec<&str> = ct.split('/').filter(|s| !s.is_empty() && *s != ".").collect();
    if ct_segs.iter().any(|s| *s == "..") {
        return Err("Docker container mount path must not contain '..'.".to_string());
    }
    let ct_norm = if ct_segs.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", ct_segs.join("/"))
    };
    for blocked in BLOCKED_CONTAINER_ROOTS {
        if ct_norm == blocked || (blocked != "/" && ct_norm.starts_with(&format!("{blocked}/"))) {
            return Err(format!(
                "Refusing to mount into sensitive container path '{blocked}'."
            ));
        }
    }
    Ok(strip_verbatim_prefix(&resolved_host))
}

/// Validate a Docker bind mount against root, parent traversal, `data_dir`, and sensitive files.
pub fn validate_docker_mount(
    host_path: &Path,
    container_path: &str,
    data_dir: Option<&Path>,
) -> Result<(), String> {
    resolve_and_validate_docker_mount(host_path, container_path, data_dir).map(|_| ())
}

fn validate_id_part(label: &str, raw: &str) -> Result<(), String> {
    if raw.is_empty() {
        return Err(format!("Docker sandbox {label} must not be empty."));
    }
    if raw.eq_ignore_ascii_case("root") {
        return Err(format!("Docker sandbox must not run with {label} 'root'."));
    }
    if raw.bytes().all(|b| b.is_ascii_digit()) {
        let parsed: u32 = raw
            .parse()
            .map_err(|_| format!("Docker sandbox numeric {label} '{raw}' is invalid."))?;
        if parsed == 0 {
            return Err(format!("Docker sandbox must not run with {label} 0 (root)."));
        }
        return Ok(());
    }
    if !raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(format!("Docker sandbox {label} contains invalid characters."));
    }
    Ok(())
}

fn validate_non_root_user(user: &str) -> Result<String, String> {
    let clean = user.trim();
    if clean.is_empty() || has_control_chars(clean) || clean.chars().any(char::is_whitespace) {
        return Err("Docker sandbox requires an explicit non-root user.".to_string());
    }
    let mut parts = clean.split(':');
    let uid_part = parts.next().unwrap_or("");
    validate_id_part("uid/user", uid_part)?;
    if let Some(gid_part) = parts.next() {
        validate_id_part("gid/group", gid_part)?;
    }
    if parts.next().is_some() {
        return Err("Docker sandbox user must be in 'user' or 'uid:gid' format.".to_string());
    }
    Ok(clean.to_string())
}

fn validate_network_name(name: &str) -> Result<String, String> {
    let clean = name.trim();
    if clean.is_empty() || has_control_chars(clean) {
        return Err("Docker allowlist network name is required.".to_string());
    }
    let lower = clean.to_ascii_lowercase();
    if lower == "host"
        || lower == "bridge"
        || lower == "default"
        || lower.starts_with("container:")
    {
        return Err(format!(
            "Docker allowlist network '{clean}' is not permitted; use a dedicated restricted network."
        ));
    }
    if !clean
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err("Docker allowlist network name contains invalid characters.".to_string());
    }
    Ok(clean.to_string())
}

/// Build hardened `docker run` CLI arguments for executing a command inside a sandbox container.
pub fn build_docker_exec_args(
    cfg: &DockerSandboxConfig,
    command: &[String],
    data_dir: Option<&Path>,
) -> Result<Vec<String>, String> {
    let image = cfg.image.trim();
    if image.is_empty()
        || image.starts_with('-')
        || has_control_chars(image)
        || image.chars().any(char::is_whitespace)
    {
        return Err("Docker image name is invalid.".to_string());
    }
    let workdir = cfg.workdir.trim();
    if !workdir.starts_with('/') || workdir.contains("..") || has_control_chars(workdir) {
        return Err("Docker workdir must be an absolute path without '..'.".to_string());
    }
    let user = validate_non_root_user(&cfg.user)?;
    if !(64..=65536).contains(&cfg.memory_mb) {
        return Err("Docker memory limit must be between 64 MB and 65536 MB.".to_string());
    }
    let cpus_val: f64 = cfg
        .cpus
        .trim()
        .parse()
        .map_err(|_| "Docker CPU limit must be a positive number.".to_string())?;
    if !cpus_val.is_finite() || cpus_val <= 0.0 || cpus_val > 64.0 {
        return Err("Docker CPU limit must be > 0 and <= 64.".to_string());
    }
    if !(16..=4096).contains(&cfg.pids_limit) {
        return Err("Docker PIDs limit must be between 16 and 4096.".to_string());
    }
    if command.is_empty() {
        return Err("Docker command must not be empty.".to_string());
    }

    let mut args = vec![
        "run".to_string(),
        "--rm".to_string(),
        "--init".to_string(),
        "--cap-drop".to_string(),
        "ALL".to_string(),
        "--security-opt".to_string(),
        "no-new-privileges".to_string(),
    ];

    if cfg.read_only_root {
        args.push("--read-only".to_string());
        args.push("--tmpfs".to_string());
        args.push("/tmp:rw,noexec,nosuid,size=64m".to_string());
    }

    match &cfg.network {
        DockerNetworkMode::None => {
            args.push("--network".to_string());
            args.push("none".to_string());
        }
        DockerNetworkMode::Allowlist {
            network_name,
            allowed_hosts,
        } => {
            let net = validate_network_name(network_name)?;
            for host in allowed_hosts {
                let h = host.trim();
                if h.is_empty() || has_control_chars(h) || h.chars().any(char::is_whitespace) {
                    return Err("Docker network allowlist host contains invalid characters.".to_string());
                }
            }
            if !allowed_hosts.is_empty() {
                return Err(
                    "Host-level Docker allowed_hosts enforcement requires an egress proxy sidecar and is not yet configured; use an isolated pre-filtered Docker network with an empty allowed_hosts list or DockerNetworkMode::None.".to_string(),
                );
            }
            args.push("--network".to_string());
            args.push(net);
        }
    }

    args.push("--user".to_string());
    args.push(user);
    args.push("--memory".to_string());
    args.push(format!("{}m", cfg.memory_mb));
    args.push("--cpus".to_string());
    args.push(cfg.cpus.trim().to_string());
    args.push("--pids-limit".to_string());
    args.push(cfg.pids_limit.to_string());
    args.push("--workdir".to_string());
    args.push(workdir.to_string());

    for mount in &cfg.mounts {
        let resolved_src =
            resolve_and_validate_docker_mount(&mount.host_path, &mount.container_path, data_dir)?;
        let src = resolved_src.to_string_lossy();
        let dst = mount.container_path.trim();
        let mut spec = format!("type=bind,source={src},target={dst}");
        if mount.read_only {
            spec.push_str(",readonly");
        }
        args.push("--mount".to_string());
        args.push(spec);
    }

    for (key, value) in &cfg.env {
        let k = key.trim();
        if k.is_empty()
            || has_control_chars(k)
            || has_control_chars(value)
            || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(format!("Invalid Docker environment variable name '{k}'."));
        }
        if BLOCKED_ENV_NAMES.iter().any(|b| b.eq_ignore_ascii_case(k)) {
            return Err(format!("Blocked Docker environment variable '{k}'."));
        }
        args.push("--env".to_string());
        args.push(format!("{k}={value}"));
    }

    args.push(image.to_string());
    args.extend(command.iter().cloned());
    Ok(args)
}

/// Probe whether the Docker daemon is installed and reachable.
pub async fn probe_docker_available() -> Result<String, String> {
    let mut cmd = Command::new("docker");
    cmd.args(["version", "--format", "{{.Server.Version}}"])
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    let output = tokio::time::timeout(Duration::from_secs(5), cmd.output())
        .await
        .map_err(|_| "Timed out probing Docker daemon.".to_string())?
        .map_err(|e| format!("Docker CLI unavailable: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "Docker daemon unreachable: {}",
            stderr.trim().chars().take(180).collect::<String>()
        ));
    }
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if version.is_empty() {
        return Err("Docker CLI responded without a server version.".to_string());
    }
    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_cfg() -> DockerSandboxConfig {
        DockerSandboxConfig {
            image: "alpine:3.20".into(),
            workdir: "/workspace".into(),
            read_only_root: true,
            network: DockerNetworkMode::None,
            user: "65532:65532".into(),
            memory_mb: 512,
            cpus: "1.0".into(),
            pids_limit: 128,
            mounts: vec![DockerMount {
                host_path: PathBuf::from("/tmp/project-sandbox"),
                container_path: "/workspace".into(),
                read_only: false,
            }],
            env: vec![("CI".into(), "true".into())],
            timeout_secs: 60,
        }
    }

    #[test]
    fn validate_mount_blocks_sensitive_and_data_dir_paths() {
        let data_dir = Path::new("/srv/app/zeto-data");
        assert!(validate_docker_mount(Path::new("/"), "/workspace", Some(data_dir)).is_err());
        assert!(validate_docker_mount(Path::new("C:\\"), "/workspace", None).is_err());
        assert!(validate_docker_mount(Path::new("/srv/app"), "/workspace", Some(data_dir)).is_err());
        assert!(validate_docker_mount(data_dir, "/workspace", Some(data_dir)).is_err());
        assert!(validate_docker_mount(
            Path::new("/srv/app/zeto-data/sub"),
            "/workspace",
            Some(data_dir)
        )
        .is_err());
        assert!(validate_docker_mount(Path::new("/home/u/.ssh"), "/workspace", None).is_err());
        assert!(validate_docker_mount(Path::new("/work/app/.env"), "/workspace", None).is_err());
        assert!(
            validate_docker_mount(Path::new("/work/app/.env.local"), "/workspace", None).is_err()
        );
        assert!(
            validate_docker_mount(Path::new("/work/../secret"), "/workspace", None).is_err()
        );
        assert!(
            validate_docker_mount(Path::new("/var/run/docker.sock"), "/workspace", None).is_err()
        );
        assert!(
            validate_docker_mount(Path::new("/work/project"), "/etc/passwd", None).is_err()
        );
        assert!(validate_docker_mount(Path::new("relative/dir"), "/workspace", None).is_err());
        assert!(validate_docker_mount(Path::new("C:relative"), "/workspace", None).is_err());
        assert!(
            validate_docker_mount(Path::new("\\\\.\\C:\\work\\.ssh"), "/workspace", None).is_err()
        );
        assert!(validate_docker_mount(Path::new("C:\\work\\.ssh."), "/workspace", None).is_err());
        assert!(
            validate_docker_mount(Path::new("C:\\work\\.env::$DATA"), "/workspace", None).is_err()
        );
        assert!(validate_docker_mount(Path::new("/work/project"), "/workspace", None).is_ok());
    }

    #[test]
    fn build_args_enforces_hardening_flags() {
        let args = build_docker_exec_args(
            &sample_cfg(),
            &["sh".into(), "-c".into(), "echo ok".into()],
            Some(Path::new("/srv/app/zeto-data")),
        )
        .unwrap();
        assert!(args.contains(&"--rm".to_string()));
        assert!(args.contains(&"--read-only".to_string()));
        assert!(args.contains(&"--cap-drop".to_string()));
        assert!(args.contains(&"ALL".to_string()));
        assert!(args.contains(&"no-new-privileges".to_string()));
        assert!(args.contains(&"--network".to_string()));
        assert!(args.contains(&"none".to_string()));
        assert!(args.contains(&"--user".to_string()));
        assert!(args.contains(&"65532:65532".to_string()));
        assert!(args.contains(&"512m".to_string()));
        assert!(args.contains(&"1.0".to_string()));
        assert!(args.contains(&"128".to_string()));
        assert_eq!(args.last().map(String::as_str), Some("echo ok"));
    }

    #[test]
    fn build_args_rejects_root_host_net_and_dangerous_env() {
        let mut root = sample_cfg();
        root.user = "0:0".into();
        assert!(build_docker_exec_args(&root, &["ls".into()], None).is_err());

        for bad_user in ["00:65532", "000", "65532:0", "65532:00", "65532:root", "root:65532", "1:2:3"]
        {
            let mut u = sample_cfg();
            u.user = bad_user.into();
            assert!(
                build_docker_exec_args(&u, &["ls".into()], None).is_err(),
                "expected rejection for user '{bad_user}'"
            );
        }

        let mut host_net = sample_cfg();
        host_net.network = DockerNetworkMode::Allowlist {
            network_name: "host".into(),
            allowed_hosts: vec![],
        };
        assert!(build_docker_exec_args(&host_net, &["ls".into()], None).is_err());

        let mut bad_env = sample_cfg();
        bad_env.env = vec![("LD_PRELOAD".into(), "/evil.so".into())];
        assert!(build_docker_exec_args(&bad_env, &["ls".into()], None).is_err());

        let mut unproxied_allow = sample_cfg();
        unproxied_allow.network = DockerNetworkMode::Allowlist {
            network_name: "zeto-egress".into(),
            allowed_hosts: vec!["api.example.org".into()],
        };
        assert!(build_docker_exec_args(&unproxied_allow, &["ls".into()], None).is_err());

        let mut ok_allow = sample_cfg();
        ok_allow.network = DockerNetworkMode::Allowlist {
            network_name: "zeto-egress".into(),
            allowed_hosts: vec![],
        };
        let args = build_docker_exec_args(&ok_allow, &["ls".into()], None).unwrap();
        assert!(args.contains(&"zeto-egress".to_string()));
    }
}
