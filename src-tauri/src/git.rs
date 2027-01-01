use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

fn run_git(cwd: &str, args: &[&str]) -> (bool, String, String) {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(cwd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(out) => (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        ),
        Err(e) => (false, String::new(), e.to_string()),
    }
}

fn parse_diff_lines(diff_out: &str) -> Vec<Value> {
    let mut lines = Vec::new();
    let mut old_num: i64 = 0;
    let mut new_num: i64 = 0;
    let mut in_hunk = false;
    for raw in diff_out.lines() {
        if lines.len() >= 200 {
            break;
        }
        if raw.starts_with("@@ ") {
            let mut old_start: i64 = 1;
            let mut new_start: i64 = 1;
            for tok in raw.split_whitespace() {
                if let Some(rest) = tok.strip_prefix('-') {
                    if let Some(n) = rest.split(',').next().and_then(|s| s.parse::<i64>().ok()) {
                        old_start = n;
                    }
                } else if let Some(rest) = tok.strip_prefix('+') {
                    if let Some(n) = rest.split(',').next().and_then(|s| s.parse::<i64>().ok()) {
                        new_start = n;
                    }
                }
            }
            old_num = old_start;
            new_num = new_start;
            in_hunk = true;
            continue;
        }
        if raw.starts_with("diff --git")
            || raw.starts_with("index ")
            || raw.starts_with("--- ")
            || raw.starts_with("+++ ")
        {
            in_hunk = false;
            continue;
        }
        if !in_hunk {
            continue;
        }
        if let Some(text) = raw.strip_prefix('+') {
            lines.push(json!({ "newNum": new_num, "kind": "add", "text": text }));
            new_num += 1;
        } else if let Some(text) = raw.strip_prefix('-') {
            lines.push(json!({ "oldNum": old_num, "kind": "del", "text": text }));
            old_num += 1;
        } else if let Some(text) = raw.strip_prefix(' ') {
            lines.push(json!({ "oldNum": old_num, "newNum": new_num, "kind": "ctx", "text": text }));
            old_num += 1;
            new_num += 1;
        }
    }
    lines
}

fn read_untracked_preview_lines(workspace_path: &str, file_path: &str) -> (i64, Vec<Value>) {
    let target = Path::new(workspace_path).join(file_path);
    if crate::permissions::check_read_path(
        &target,
        Some(workspace_path),
        crate::permissions::PermissionLevel::Standard,
    )
    .is_err()
    {
        return (0, Vec::new());
    }
    let meta = match std::fs::metadata(&target) {
        Ok(m) if m.is_file() && m.len() <= 64 * 1024 => m,
        _ => return (0, Vec::new()),
    };
    let _ = meta;
    let Ok(text) = std::fs::read_to_string(&target) else {
        return (0, Vec::new());
    };
    let mut lines = Vec::new();
    for (idx, line) in text.lines().take(200).enumerate() {
        lines.push(json!({
            "newNum": (idx as i64) + 1,
            "kind": "add",
            "text": line,
        }));
    }
    (lines.len() as i64, lines)
}

fn read_branches_vec(workspace_path: &str, fallback_branch: &str) -> Vec<String> {
    let (_, out, _) = run_git(workspace_path, &["branch", "--format=%(refname:short)"]);
    let mut branches: Vec<String> = out
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if branches.is_empty() {
        branches.push(fallback_branch.to_string());
    } else if !branches.iter().any(|b| b == fallback_branch) {
        branches.insert(0, fallback_branch.to_string());
    }
    branches
}

fn read_ahead_behind(workspace_path: &str) -> (i64, i64) {
    let (ok, out, _) = run_git(
        workspace_path,
        &["rev-list", "--left-right", "--count", "@{upstream}...HEAD"],
    );
    if !ok {
        return (0, 0);
    }
    let mut parts = out.split_whitespace();
    let behind = parts.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    let ahead = parts.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    (ahead, behind)
}

pub fn get_status_and_diff(workspace_path: &str) -> Value {
    if !Path::new(workspace_path).is_dir() {
        return json!({
            "ok": true,
            "isGitRepo": false,
            "workspacePath": workspace_path,
            "branch": "main",
            "branches": ["main"],
            "ahead": 0,
            "behind": 0,
            "changedFiles": [],
            "files": [],
            "totals": { "files": 0, "added": 0, "removed": 0 }
        });
    }
    let (ok_top, top_out, _) = run_git(workspace_path, &["rev-parse", "--show-toplevel"]);
    if !ok_top || top_out.trim().is_empty() {
        return json!({
            "ok": true,
            "isGitRepo": false,
            "workspacePath": workspace_path,
            "branch": "main",
            "branches": ["main"],
            "ahead": 0,
            "behind": 0,
            "changedFiles": [],
            "files": [],
            "totals": { "files": 0, "added": 0, "removed": 0 }
        });
    }

    let (_, branch_out, _) = run_git(workspace_path, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let branch = if branch_out.trim().is_empty() {
        "main".to_string()
    } else {
        branch_out.trim().to_string()
    };
    let branches = read_branches_vec(workspace_path, &branch);
    let (ahead, behind) = read_ahead_behind(workspace_path);

    let (_, status_out, _) = run_git(workspace_path, &["status", "--porcelain=v1"]);
    let mut files = Vec::new();
    let mut changed_files = Vec::new();
    let mut total_added: i64 = 0;
    let mut total_removed: i64 = 0;

    for (idx, line) in status_out.lines().enumerate() {
        if line.len() < 4 {
            continue;
        }
        let code = &line[0..2];
        let raw_path = line[3..].trim();
        let file_path = raw_path
            .rsplit_once(" -> ")
            .map(|(_, dst)| dst.trim())
            .unwrap_or(raw_path)
            .trim_matches('"')
            .to_string();
        let staged = !code.starts_with(' ') && !code.starts_with('?');
        let status = if code.contains('?') {
            "untracked"
        } else if code.contains('A') {
            "added"
        } else if code.contains('D') {
            "deleted"
        } else {
            "modified"
        };

        let (_, diff_out, _) = if staged {
            run_git(workspace_path, &["diff", "--cached", "--", &file_path])
        } else {
            run_git(workspace_path, &["diff", "--", &file_path])
        };

        let mut added: i64 = 0;
        let mut removed: i64 = 0;
        let mut hunks = Vec::new();
        for dline in diff_out.lines().take(200) {
            if dline.starts_with('+') && !dline.starts_with("+++") {
                added += 1;
            } else if dline.starts_with('-') && !dline.starts_with("---") {
                removed += 1;
            }
            hunks.push(dline.to_string());
        }
        let diff_lines = if status == "untracked" && hunks.is_empty() {
            let (u_added, u_lines) = read_untracked_preview_lines(workspace_path, &file_path);
            added = u_added;
            u_lines
        } else {
            parse_diff_lines(&diff_out)
        };
        total_added += added;
        total_removed += removed;

        changed_files.push(json!({
            "id": format!("diff-{idx}-{status}-{file_path}"),
            "path": file_path,
            "status": status,
            "staged": staged,
            "added": added,
            "removed": removed,
            "lines": diff_lines,
        }));
        files.push(json!({
            "path": file_path,
            "status": status,
            "staged": staged,
            "added": added,
            "removed": removed,
            "patch": hunks.join("\n")
        }));
    }

    json!({
        "ok": true,
        "isGitRepo": true,
        "workspacePath": workspace_path,
        "branch": branch,
        "branches": branches,
        "ahead": ahead,
        "behind": behind,
        "changedFiles": changed_files,
        "files": files,
        "totals": {
            "files": files.len(),
            "added": total_added,
            "removed": total_removed
        }
    })
}

pub fn list_branches(workspace_path: &str) -> Value {
    if !Path::new(workspace_path).is_dir() {
        return json!({
            "ok": true,
            "isGitRepo": false,
            "workspacePath": workspace_path,
            "current": "main",
            "currentBranch": "main",
            "branches": ["main"]
        });
    }
    let (ok_top, top_out, _) = run_git(workspace_path, &["rev-parse", "--show-toplevel"]);
    let is_repo = ok_top && !top_out.trim().is_empty();
    let (_, cur, _) = run_git(workspace_path, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let current = if cur.trim().is_empty() {
        "main".to_string()
    } else {
        cur.trim().to_string()
    };
    let branches = if is_repo {
        read_branches_vec(workspace_path, &current)
    } else {
        vec!["main".to_string()]
    };
    json!({
        "ok": true,
        "isGitRepo": is_repo,
        "workspacePath": workspace_path,
        "current": current,
        "currentBranch": current,
        "branches": branches
    })
}

pub fn stage_file(workspace_path: &str, file_path: &str, unstage: bool) -> Value {
    let args = if unstage {
        vec!["reset", "HEAD", "--", file_path]
    } else {
        vec!["add", "--", file_path]
    };
    let (ok, stdout, stderr) = run_git(workspace_path, &args);
    json!({ "ok": ok, "stdout": stdout, "stderr": stderr })
}

pub fn commit_changes(workspace_path: &str, message: &str, stage_all: bool) -> Value {
    if stage_all {
        let _ = run_git(workspace_path, &["add", "-A"]);
    }
    let (ok, stdout, stderr) = run_git(workspace_path, &["commit", "-m", message]);
    json!({ "ok": ok, "stdout": stdout, "stderr": stderr })
}

pub fn checkout_branch(workspace_path: &str, branch: &str, create: bool) -> Value {
    let br = branch.trim();
    if br.is_empty() || br.starts_with('-') {
        return json!({ "ok": false, "stdout": "", "stderr": "Invalid branch name.", "branch": branch });
    }
    let args = if create {
        vec!["checkout", "-b", br]
    } else {
        vec!["checkout", br]
    };
    let (ok, stdout, stderr) = run_git(workspace_path, &args);
    json!({ "ok": ok, "stdout": stdout, "stderr": stderr, "branch": br })
}

pub fn open_workspace_external(target_path: &str, target_app: &str) -> Value {
    if !Path::new(target_path).exists() {
        return json!({ "ok": false, "target": target_app, "error": "Target path does not exist." });
    }
    #[cfg(windows)]
    let res = match target_app {
        "vscode" | "code" => Command::new("code.cmd")
            .arg(target_path)
            .spawn()
            .or_else(|_| Command::new("code").arg(target_path).spawn()),
        "terminal" | "powershell" => Command::new("powershell.exe")
            .current_dir(target_path)
            .args(["-NoExit"])
            .spawn(),
        _ => Command::new("explorer.exe").arg(target_path).spawn(),
    };

    #[cfg(target_os = "macos")]
    let res = match target_app {
        "vscode" | "code" => Command::new("open")
            .args(["-a", "Visual Studio Code", target_path])
            .spawn()
            .or_else(|_| Command::new("code").arg(target_path).spawn()),
        "terminal" | "powershell" => Command::new("open")
            .args(["-a", "Terminal", target_path])
            .spawn(),
        _ => Command::new("open").arg(target_path).spawn(),
    };

    #[cfg(all(unix, not(target_os = "macos")))]
    let res = match target_app {
        "vscode" | "code" => Command::new("code").arg(target_path).spawn(),
        "terminal" | "powershell" => {
            let term = std::env::var("TERMINAL").unwrap_or_else(|_| "x-terminal-emulator".into());
            Command::new(&term)
                .current_dir(target_path)
                .spawn()
                .or_else(|_| Command::new("gnome-terminal").arg("--working-directory").arg(target_path).spawn())
                .or_else(|_| Command::new("konsole").arg("--workdir").arg(target_path).spawn())
        }
        _ => Command::new("xdg-open").arg(target_path).spawn(),
    };

    match res {
        Ok(_) => json!({ "ok": true, "opened": target_path, "target": target_app }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

// ── Non-destructive hidden-ref Git checkpoints & rewind ─────────────────────

const CHECKPOINT_REF_PREFIX: &str = "refs/zeto/checkpoints/";

fn run_git_env(cwd: &str, args: &[&str], envs: &[(&str, &str)]) -> (bool, String, String) {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(cwd);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(out) => (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        ),
        Err(e) => (false, String::new(), e.to_string()),
    }
}

fn ensure_git_repo(workspace_path: &str) -> Result<String, String> {
    if !Path::new(workspace_path).is_dir() {
        return Err(format!("Workspace directory not found: {workspace_path}"));
    }
    let (ok, out, _) = run_git(workspace_path, &["rev-parse", "--show-toplevel"]);
    if !ok || out.trim().is_empty() {
        return Err("Not a Git repository. Initialize Git first to use checkpoints.".to_string());
    }
    Ok(out.trim().to_string())
}

fn sanitize_ckpt_id(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
}

/// Captures the full working tree (tracked + non-ignored untracked files) into a hidden
/// ref under `refs/zeto/checkpoints/<id>` using a temporary index file. Never modifies
/// `HEAD`, the active branch, the user's staged index, or `git stash`.
pub fn create_checkpoint(workspace_path: &str, label: Option<&str>) -> Value {
    let top = match ensure_git_repo(workspace_path) {
        Ok(t) => t,
        Err(e) => return json!({ "ok": false, "error": e }),
    };

    let tmp_idx = std::env::temp_dir().join(format!("zeto-ckpt-idx-{}", uuid::Uuid::new_v4().simple()));
    let tmp_idx_str = tmp_idx.to_string_lossy().to_string();
    let env_idx = [("GIT_INDEX_FILE", tmp_idx_str.as_str())];

    let (_, head_out, _) = run_git(&top, &["rev-parse", "--verify", "HEAD"]);
    let head_sha = head_out.trim().to_string();
    let (_, branch_out, _) = run_git(&top, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let branch = branch_out.trim().to_string();

    if !head_sha.is_empty() {
        let _ = run_git_env(&top, &["read-tree", &head_sha], &env_idx);
    }
    let (ok_add, _, err_add) = run_git_env(&top, &["add", "-A"], &env_idx);
    if !ok_add {
        let _ = std::fs::remove_file(&tmp_idx);
        return json!({ "ok": false, "error": format!("Failed to snapshot files: {err_add}") });
    }
    let (ok_tree, tree_out, err_tree) = run_git_env(&top, &["write-tree"], &env_idx);
    let _ = std::fs::remove_file(&tmp_idx);
    if !ok_tree || tree_out.trim().is_empty() {
        return json!({ "ok": false, "error": format!("git write-tree failed: {err_tree}") });
    }
    let tree_sha = tree_out.trim().to_string();

    let clean_label = label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("manual checkpoint")
        .to_string();
    let msg = format!("zeto-checkpoint: {clean_label}");
    let mut commit_args = vec!["commit-tree", tree_sha.as_str()];
    if !head_sha.is_empty() {
        commit_args.push("-p");
        commit_args.push(head_sha.as_str());
    }
    commit_args.push("-m");
    commit_args.push(msg.as_str());
    let commit_env = [
        ("GIT_AUTHOR_NAME", "Zeto Checkpoint"),
        ("GIT_AUTHOR_EMAIL", "checkpoint@local"),
        ("GIT_COMMITTER_NAME", "Zeto Checkpoint"),
        ("GIT_COMMITTER_EMAIL", "checkpoint@local"),
    ];
    let (ok_commit, commit_out, err_commit) = run_git_env(&top, &commit_args, &commit_env);
    if !ok_commit || commit_out.trim().is_empty() {
        return json!({ "ok": false, "error": format!("git commit-tree failed: {err_commit}") });
    }
    let commit_sha = commit_out.trim().to_string();

    let ts = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let short = &commit_sha[..commit_sha.len().min(7)];
    let ckpt_id = format!("ckpt-{ts}-{short}");
    let ref_name = format!("{CHECKPOINT_REF_PREFIX}{ckpt_id}");
    let (ok_ref, _, err_ref) = run_git(&top, &["update-ref", &ref_name, &commit_sha]);
    if !ok_ref {
        return json!({ "ok": false, "error": format!("git update-ref failed: {err_ref}") });
    }

    let changed_files = if !head_sha.is_empty() {
        let (_, diff_names, _) = run_git(&top, &["diff", "--name-only", &head_sha, &tree_sha]);
        diff_names.lines().filter(|l| !l.trim().is_empty()).count()
    } else {
        let (_, ls_out, _) = run_git(&top, &["ls-tree", "-r", "--name-only", &tree_sha]);
        ls_out.lines().filter(|l| !l.trim().is_empty()).count()
    };

    json!({
        "ok": true,
        "id": ckpt_id,
        "commit": commit_sha,
        "tree": tree_sha,
        "label": clean_label,
        "branch": branch,
        "headSha": head_sha,
        "changedFiles": changed_files,
        "createdAt": chrono::Utc::now().to_rfc3339(),
    })
}

pub fn list_checkpoints(workspace_path: &str, limit: usize) -> Value {
    let top = match ensure_git_repo(workspace_path) {
        Ok(t) => t,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    let cap = limit.clamp(1, 50);
    let fmt = "%(refname:short)|%(objectname)|%(creatordate:iso-strict)|%(contents:subject)";
    let (ok, out, err) = run_git(
        &top,
        &[
            "for-each-ref",
            "--sort=-creatordate",
            &format!("--format={fmt}"),
            CHECKPOINT_REF_PREFIX,
        ],
    );
    if !ok {
        return json!({ "ok": false, "error": err });
    }
    let mut items = Vec::new();
    for line in out.lines().take(cap) {
        let parts: Vec<&str> = line.splitn(4, '|').collect();
        if parts.len() < 4 {
            continue;
        }
        let id = parts[0]
            .trim()
            .strip_prefix("zeto/checkpoints/")
            .unwrap_or(parts[0].trim())
            .to_string();
        let subj = parts[3]
            .trim()
            .strip_prefix("zeto-checkpoint:")
            .unwrap_or(parts[3].trim())
            .trim()
            .to_string();
        items.push(json!({
            "id": id,
            "commit": parts[1].trim(),
            "createdAt": parts[2].trim(),
            "label": subj,
        }));
    }
    json!({
        "ok": true,
        "count": items.len(),
        "checkpoints": items,
    })
}

/// Restores working-tree files from a hidden checkpoint ref without moving `HEAD` or
/// overwriting the user's real `.git/index`. Saves a safety checkpoint first unless `dry_run`.
pub fn rewind_checkpoint(
    workspace_path: &str,
    checkpoint_id: &str,
    mode: &str,
    dry_run: bool,
) -> Value {
    let top = match ensure_git_repo(workspace_path) {
        Ok(t) => t,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    let clean_id = sanitize_ckpt_id(checkpoint_id);
    if clean_id.is_empty() {
        return json!({ "ok": false, "error": "checkpoint_id is required." });
    }
    let ref_name = format!("{CHECKPOINT_REF_PREFIX}{clean_id}");
    let (ok_ref, commit_out, _) = run_git(&top, &["rev-parse", "--verify", &ref_name]);
    if !ok_ref || commit_out.trim().is_empty() {
        return json!({ "ok": false, "error": format!("Checkpoint '{clean_id}' not found.") });
    }
    let ckpt_commit = commit_out.trim().to_string();
    let norm_mode = if mode.trim().eq_ignore_ascii_case("tracked") || mode.trim().eq_ignore_ascii_case("code") {
        "tracked"
    } else {
        "both"
    };

    // Snapshot current working tree into a temp tree so we can diff & detect files added after checkpoint.
    let tmp_now = std::env::temp_dir().join(format!("zeto-rewind-now-{}", uuid::Uuid::new_v4().simple()));
    let tmp_now_str = tmp_now.to_string_lossy().to_string();
    let _ = run_git_env(&top, &["add", "-A"], &[("GIT_INDEX_FILE", &tmp_now_str)]);
    let (_, now_tree_out, _) = run_git_env(&top, &["write-tree"], &[("GIT_INDEX_FILE", &tmp_now_str)]);
    let _ = std::fs::remove_file(&tmp_now);
    let now_tree = now_tree_out.trim().to_string();

    let mut restored_files = Vec::new();
    let mut removed_files = Vec::new();
    if !now_tree.is_empty() {
        let (_, diff_ns, _) = run_git(&top, &["diff", "--name-status", &ckpt_commit, &now_tree]);
        for line in diff_ns.lines() {
            let mut it = line.splitn(2, '\t');
            let status = it.next().unwrap_or("").trim();
            let path = it.next().unwrap_or("").trim();
            if path.is_empty() {
                continue;
            }
            if status.starts_with('A') {
                // Present now, absent in checkpoint.
                if norm_mode == "both" {
                    removed_files.push(path.to_string());
                }
            } else {
                restored_files.push(path.to_string());
            }
        }
    }

    if dry_run {
        return json!({
            "ok": true,
            "dryRun": true,
            "checkpointId": clean_id,
            "mode": norm_mode,
            "willRestore": restored_files,
            "willRemove": removed_files,
        });
    }

    let safety = create_checkpoint(&top, Some(&format!("auto-before-rewind-{clean_id}")));
    let safety_id = safety.get("id").and_then(|v| v.as_str()).map(ToString::to_string);

    let tmp_idx = std::env::temp_dir().join(format!("zeto-rewind-idx-{}", uuid::Uuid::new_v4().simple()));
    let tmp_idx_str = tmp_idx.to_string_lossy().to_string();
    let env_idx = [("GIT_INDEX_FILE", tmp_idx_str.as_str())];
    let (ok_rt, _, err_rt) = run_git_env(&top, &["read-tree", &ckpt_commit], &env_idx);
    if !ok_rt {
        let _ = std::fs::remove_file(&tmp_idx);
        return json!({ "ok": false, "error": format!("git read-tree failed: {err_rt}") });
    }
    let (ok_co, _, err_co) = run_git_env(&top, &["checkout-index", "-a", "-f"], &env_idx);
    let _ = std::fs::remove_file(&tmp_idx);
    if !ok_co {
        return json!({ "ok": false, "error": format!("git checkout-index failed: {err_co}") });
    }

    let mut actually_removed = Vec::new();
    if norm_mode == "both" {
        for rel in &removed_files {
            let full = Path::new(&top).join(rel);
            if full.is_file() && std::fs::remove_file(&full).is_ok() {
                actually_removed.push(rel.clone());
            }
        }
    }

    json!({
        "ok": true,
        "dryRun": false,
        "checkpointId": clean_id,
        "mode": norm_mode,
        "safetyCheckpointId": safety_id,
        "restoredCount": restored_files.len(),
        "removedCount": actually_removed.len(),
        "restored": restored_files,
        "removed": actually_removed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkpoint_and_rewind_preserve_head_and_restore_files() {
        let ws = std::env::temp_dir().join(format!("zeto-git-ckpt-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ws).unwrap();
        let ws_s = ws.to_string_lossy().to_string();

        assert!(run_git(&ws_s, &["init"]).0);
        let _ = run_git(&ws_s, &["config", "user.email", "test@local"]);
        let _ = run_git(&ws_s, &["config", "user.name", "Test"]);
        let _ = run_git(&ws_s, &["config", "core.autocrlf", "false"]);
        std::fs::write(ws.join("base.txt"), "v1\n").unwrap();
        assert!(run_git(&ws_s, &["add", "."]).0);
        assert!(run_git(&ws_s, &["commit", "-m", "initial"]).0);
        let (_, head_before, _) = run_git(&ws_s, &["rev-parse", "HEAD"]);

        // Make dirty modification + untracked file, then checkpoint
        std::fs::write(ws.join("base.txt"), "v2_dirty\n").unwrap();
        std::fs::write(ws.join("note.txt"), "keep me\n").unwrap();
        let ck = create_checkpoint(&ws_s, Some("before risky refactor"));
        assert_eq!(ck["ok"], json!(true));
        let ck_id = ck["id"].as_str().unwrap().to_string();

        // HEAD did not move!
        let (_, head_after, _) = run_git(&ws_s, &["rev-parse", "HEAD"]);
        assert_eq!(head_before.trim(), head_after.trim());

        // Overwrite + add extra file
        std::fs::write(ws.join("base.txt"), "v3_broken\n").unwrap();
        std::fs::write(ws.join("extra.txt"), "delete on rewind\n").unwrap();

        let listed = list_checkpoints(&ws_s, 10);
        assert_eq!(listed["count"], json!(1));

        // Dry run touches nothing
        let dry = rewind_checkpoint(&ws_s, &ck_id, "both", true);
        assert_eq!(dry["dryRun"], json!(true));
        assert_eq!(std::fs::read_to_string(ws.join("base.txt")).unwrap(), "v3_broken\n");

        // Rewind tracked-only keeps extra.txt
        let rw_tracked = rewind_checkpoint(&ws_s, &ck_id, "tracked", false);
        assert_eq!(rw_tracked["ok"], json!(true));
        assert_eq!(std::fs::read_to_string(ws.join("base.txt")).unwrap(), "v2_dirty\n");
        assert!(ws.join("extra.txt").exists());
        assert!(rw_tracked["safetyCheckpointId"].is_string());

        // Full rewind ("both") removes extra.txt
        let rw_both = rewind_checkpoint(&ws_s, &ck_id, "both", false);
        assert_eq!(rw_both["ok"], json!(true));
        assert!(!ws.join("extra.txt").exists());
        assert_eq!(std::fs::read_to_string(ws.join("note.txt")).unwrap(), "keep me\n");

        let _ = std::fs::remove_dir_all(ws);
    }

    #[test]
    fn status_and_branches_match_ui_contract() {
        let ws = std::env::temp_dir().join(format!("zeto-git-ui-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ws).unwrap();
        let ws_s = ws.to_string_lossy().to_string();

        assert!(run_git(&ws_s, &["init", "-b", "main"]).0);
        let _ = run_git(&ws_s, &["config", "user.email", "test@local"]);
        let _ = run_git(&ws_s, &["config", "user.name", "Test"]);
        let _ = run_git(&ws_s, &["config", "core.autocrlf", "false"]);
        std::fs::write(ws.join("hello.txt"), "one\ntwo\n").unwrap();
        assert!(run_git(&ws_s, &["add", "."]).0);
        assert!(run_git(&ws_s, &["commit", "-m", "init"]).0);

        // Modify tracked file + add untracked file
        std::fs::write(ws.join("hello.txt"), "one\ntwo updated\nthree\n").unwrap();
        std::fs::write(ws.join("new.txt"), "fresh line\n").unwrap();

        let status = get_status_and_diff(&ws_s);
        assert_eq!(status["ok"], json!(true));
        assert_eq!(status["isGitRepo"], json!(true));
        assert_eq!(status["workspacePath"], json!(ws_s));
        assert!(status["branches"].as_array().is_some_and(|a| a.iter().any(|b| b == "main")));
        assert_eq!(status["ahead"], json!(0));
        assert_eq!(status["behind"], json!(0));
        let cf = status["changedFiles"].as_array().expect("changedFiles array");
        assert_eq!(cf.len(), 2);
        let hello = cf.iter().find(|f| f["path"] == "hello.txt").expect("hello.txt entry");
        assert!(hello["id"].as_str().is_some_and(|s| !s.is_empty()));
        let hello_lines = hello["lines"].as_array().expect("lines array");
        assert!(hello_lines.iter().any(|l| l["kind"] == "add" && l["text"] == "two updated"));
        assert!(hello_lines.iter().any(|l| l["kind"] == "del" && l["text"] == "two"));

        let new_f = cf.iter().find(|f| f["path"] == "new.txt").expect("new.txt entry");
        let new_lines = new_f["lines"].as_array().expect("untracked lines array");
        assert_eq!(new_lines.len(), 1);
        assert_eq!(new_lines[0]["kind"], json!("add"));
        assert_eq!(new_lines[0]["text"], json!("fresh line"));

        let br = list_branches(&ws_s);
        assert_eq!(br["isGitRepo"], json!(true));
        assert_eq!(br["currentBranch"], json!("main"));
        assert!(br["branches"].as_array().is_some_and(|a| a.iter().any(|b| b == "main")));

        let _ = std::fs::remove_dir_all(ws);
    }
}
