use super::{err_json, ok_json, AppState};
use crate::db::ZetoDb;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};

pub(crate) fn sanitize_folder_segment(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        let valid = ch.is_ascii_alphanumeric() || ch == '_' || ch == '-';
        if valid {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() && (ch.is_whitespace() || ch == '.') {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches(|c| c == '-' || c == '.');
    let clipped: String = trimmed.chars().take(64).collect();
    if clipped.is_empty() {
        "item".to_string()
    } else {
        clipped
    }
}

pub(crate) fn resolve_org_workspace_root(db: &ZetoDb) -> Option<PathBuf> {
    let cfg = super::org_settings::load_org_settings(db);
    let base = cfg.default_workspace_path.trim();
    if base.is_empty() {
        return None;
    }
    let base_path = PathBuf::from(base);
    let ws_name = cfg.default_workspace_name.trim();
    if ws_name.is_empty() {
        Some(base_path)
    } else {
        Some(base_path.join(sanitize_folder_segment(ws_name)))
    }
}

pub(crate) fn employee_folder_path(root: &Path, node_id: &str) -> PathBuf {
    root.join("employees").join(sanitize_folder_segment(node_id))
}

pub(crate) fn rulebook_path(root: &Path) -> PathBuf {
    root.join("RULEBOOK.md")
}

pub(crate) fn build_default_rulebook_markdown(workspace_name: &str, nodes: &[Value]) -> String {
    let title = if workspace_name.trim().is_empty() {
        "My Org"
    } else {
        workspace_name.trim()
    };
    let mut roster_lines = Vec::new();
    for n in nodes {
        let id = n.get("id").and_then(|v| v.as_str()).unwrap_or("role");
        let ntitle = n.get("title").and_then(|v| v.as_str()).unwrap_or(id);
        let emp = n.get("employeeName").and_then(|v| v.as_str()).unwrap_or("").trim();
        let tier = n.get("tier").and_then(|v| v.as_str()).unwrap_or("worker");
        let perm = super::org_settings::clamp_org_permission(
            n.get("permissionLevel").and_then(|v| v.as_str()).unwrap_or("standard"),
        );
        let folder = sanitize_folder_segment(id);
        let emp_tag = if emp.is_empty() { String::new() } else { format!(" ({emp})") };
        roster_lines.push(format!(
            "- **{ntitle}{emp_tag}** [{tier}, {perm}] → `employees/{folder}/RECORDS.md`"
        ));
    }
    let roster_block = if roster_lines.is_empty() {
        "- (No employees saved yet)".to_string()
    } else {
        roster_lines.join("\n")
    };

    format!(
        "# {title} — Rule Book\n\n\
## 1. Record-Keeping Mandate\n\
- Every employee maintains its own log in `employees/<role>/RECORDS.md`.\n\
- Record every decision, action, research source, outcome, cost note, and approval request with date and summary.\n\n\
## 2. Folder Visibility & Hierarchy\n\
- **CEO:** Can read all folders across the workspace (`RULEBOOK.md` and every `employees/*/` folder) and write only to its own folder (`RULEBOOK.md` is auto-generated from Settings and read-only for everyone).\n\
- **Managers:** Can read `RULEBOOK.md`, their own folder, and all direct/indirect reports beneath them. Cannot access sibling, parent, or other departments' folders.\n\
- **Workers / Specialists / Reviewers:** Can read `RULEBOOK.md` and read/write only their own `employees/<role>/` folder. Cannot inspect any other employee's records.\n\n\
## 3. Permissions & Governance\n\
- Allowed permissions inside My Org: **Sandbox** and **Standard** only.\n\
- Six CEO oversight pillars: Law/Legal, Competitors, Marketing, Progress, Revenue, and Profit.\n\
- Finance ledger updates belong strictly to the Finance / Accountant role.\n\
- Operator approval is required before recruiting, firing, swapping employees, payments, rules changes, promos, or marketing actions (unless auto-approve is enabled in Settings).\n\n\
## 4. Employee Record Folders\n\
{roster_block}\n"
    )
}

fn load_org_nodes(db: &ZetoDb) -> Vec<Value> {
    db.get_kv(super::org::ORG_KV_KEY)
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

pub(crate) fn load_rulebook_text(db: &ZetoDb) -> String {
    let cfg = super::org_settings::load_org_settings(db);
    build_default_rulebook_markdown(&cfg.default_workspace_name, &load_org_nodes(db))
}

pub(crate) fn sync_org_workspace_layout(db: &ZetoDb) -> Result<Option<PathBuf>, String> {
    let Some(root) = resolve_org_workspace_root(db) else {
        return Ok(None);
    };
    let emp_root = root.join("employees");
    std::fs::create_dir_all(&emp_root)
        .map_err(|e| format!("Failed to create org workspace folder '{}': {e}", emp_root.display()))?;

    let nodes = load_org_nodes(db);
    let rb = rulebook_path(&root);
    let text = load_rulebook_text(db);
    let needs_write = std::fs::read_to_string(&rb)
        .map(|existing| existing != text)
        .unwrap_or(true);
    if needs_write {
        std::fs::write(&rb, &text)
            .map_err(|e| format!("Failed to write RULEBOOK.md: {e}"))?;
    }

    for n in &nodes {
        let Some(id) = n.get("id").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) else {
            continue;
        };
        let title = n.get("title").and_then(|v| v.as_str()).unwrap_or(id);
        let emp = n.get("employeeName").and_then(|v| v.as_str()).unwrap_or("").trim();
        let dir = employee_folder_path(&root, id);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed to create employee folder '{}': {e}", dir.display()))?;
        let rec = dir.join("RECORDS.md");
        if !rec.exists() {
            let label = if emp.is_empty() {
                title.to_string()
            } else {
                format!("{title} ({emp})")
            };
            let seed = format!(
                "# Records — {label}\n\nKeep a timestamped record of all tasks, decisions, sources, deliverables, and escalations.\n\n"
            );
            std::fs::write(&rec, seed)
                .map_err(|e| format!("Failed to write RECORDS.md for '{id}': {e}"))?;
        }
    }

    Ok(Some(root))
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                let _ = out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn resolve_canonical_like(path: &Path) -> PathBuf {
    if let Ok(canon) = std::fs::canonicalize(path) {
        return canon;
    }
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = path;
    while !cur.exists() {
        let Some(name) = cur.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        let Some(parent) = cur.parent() else {
            break;
        };
        cur = parent;
    }
    let mut base = std::fs::canonicalize(cur).unwrap_or_else(|_| normalize_lexical(cur));
    for seg in tail.into_iter().rev() {
        base.push(seg);
    }
    normalize_lexical(&base)
}

#[cfg(windows)]
fn path_starts_with_ci(candidate: &Path, allowed_root: &Path) -> bool {
    let c_parts: Vec<String> = candidate
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    let r_parts: Vec<String> = allowed_root
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    c_parts.len() >= r_parts.len() && c_parts[..r_parts.len()] == r_parts[..]
}

#[cfg(not(windows))]
fn path_starts_with_ci(candidate: &Path, allowed_root: &Path) -> bool {
    candidate.starts_with(allowed_root)
}

pub(crate) struct OrgFsScope {
    pub read_roots: Vec<PathBuf>,
    pub write_roots: Vec<PathBuf>,
    pub own_folder: PathBuf,
    pub rulebook: PathBuf,
}

fn collect_descendants(nodes: &[Value], root_id: &str) -> Vec<String> {
    let mut by_parent: HashMap<String, Vec<String>> = HashMap::new();
    for n in nodes {
        if let (Some(id), Some(pid)) = (
            n.get("id").and_then(|v| v.as_str()),
            n.get("parentId").and_then(|v| v.as_str()),
        ) {
            by_parent.entry(pid.to_string()).or_default().push(id.to_string());
        }
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut q = VecDeque::new();
    q.push_back(root_id.to_string());
    seen.insert(root_id.to_string());
    while let Some(cur) = q.pop_front() {
        if let Some(kids) = by_parent.get(&cur) {
            for k in kids {
                if seen.insert(k.clone()) {
                    out.push(k.clone());
                    q.push_back(k.clone());
                }
            }
        }
    }
    out
}

pub(crate) fn compute_org_fs_scope(db: &ZetoDb, chat_id: &str) -> Option<OrgFsScope> {
    let chat = db.get_chat(chat_id).ok().flatten()?;
    if !super::org_governance::is_org_chat_record(&chat) {
        return None;
    }
    let root = resolve_org_workspace_root(db)?;
    let _ = sync_org_workspace_layout(db);
    let nodes = load_org_nodes(db);
    let raw_node_id = chat
        .get("orgNodeId")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("ceo");
    let matched = nodes
        .iter()
        .find(|n| n.get("id").and_then(|v| v.as_str()) == Some(raw_node_id));
    let is_ceo = matched
        .map(|n| n.get("parentId").map(|v| v.is_null()).unwrap_or(true))
        .unwrap_or_else(|| {
            chat.get("orgRole")
                .and_then(|v| v.as_str())
                .map(|r| r.is_empty() || r.eq_ignore_ascii_case("ceo"))
                .unwrap_or(false)
        });

    let own = employee_folder_path(&root, raw_node_id);
    let rb = rulebook_path(&root);
    if is_ceo {
        return Some(OrgFsScope {
            read_roots: vec![root],
            write_roots: vec![own.clone()],
            own_folder: own,
            rulebook: rb,
        });
    }

    let mut read_roots = vec![rb.clone(), own.clone()];
    for desc_id in collect_descendants(&nodes, raw_node_id) {
        read_roots.push(employee_folder_path(&root, &desc_id));
    }
    Some(OrgFsScope {
        read_roots,
        write_roots: vec![own.clone()],
        own_folder: own,
        rulebook: rb,
    })
}

pub(crate) fn check_org_fs_access(
    db: &ZetoDb,
    chat_id: &str,
    target_path: &Path,
    is_write: bool,
) -> Result<(), String> {
    let chat = match db.get_chat(chat_id).ok().flatten() {
        Some(c) if super::org_governance::is_org_chat_record(&c) => c,
        _ => return Ok(()),
    };
    let _ = chat;
    let Some(scope) = compute_org_fs_scope(db, chat_id) else {
        return Err("My Org Default Folder is not set. Configure Workspace name and Default folder in My Org → Settings first.".to_string());
    };
    let norm_target = resolve_canonical_like(target_path);
    let allowed = if is_write {
        &scope.write_roots
    } else {
        &scope.read_roots
    };
    if allowed
        .iter()
        .any(|r| path_starts_with_ci(&norm_target, &resolve_canonical_like(r)))
    {
        return Ok(());
    }
    if is_write {
        Err(format!(
            "Access denied: inside My Org you may only write to your own record folder ({}).",
            scope.own_folder.display()
        ))
    } else {
        Err(format!(
            "Access denied: hierarchy isolation blocks reading '{}'. You may only access RULEBOOK.md, your own folder ({}), and workers beneath you.",
            target_path.display(),
            scope.own_folder.display()
        ))
    }
}

pub(super) async fn get_org_rulebook_api(State(st): State<AppState>) -> Response {
    let cfg = super::org_settings::load_org_settings(&st.db);
    let root_opt = sync_org_workspace_layout(&st.db).ok().flatten();
    let content = load_rulebook_text(&st.db);
    let nodes = load_org_nodes(&st.db);
    let folders: Vec<Value> = nodes
        .iter()
        .filter_map(|n| {
            let id = n.get("id").and_then(|v| v.as_str())?;
            let seg = sanitize_folder_segment(id);
            Some(json!({
                "nodeId": id,
                "title": n.get("title").and_then(|v| v.as_str()).unwrap_or(id),
                "employeeName": n.get("employeeName").and_then(|v| v.as_str()).unwrap_or(""),
                "tier": n.get("tier").and_then(|v| v.as_str()).unwrap_or("worker"),
                "relativePath": format!("employees/{seg}/"),
                "fullPath": root_opt.as_ref().map(|r| employee_folder_path(r, id).to_string_lossy().to_string()).unwrap_or_default(),
            }))
        })
        .collect();
    ok_json(json!({
        "ok": true,
        "configured": root_opt.is_some(),
        "workspaceName": cfg.default_workspace_name,
        "workspacePath": cfg.default_workspace_path,
        "rootPath": root_opt.as_ref().map(|r| r.to_string_lossy().to_string()).unwrap_or_default(),
        "rulebookPath": root_opt.as_ref().map(|r| rulebook_path(r).to_string_lossy().to_string()).unwrap_or_default(),
        "content": content,
        "folders": folders,
    }))
}

pub(super) async fn put_org_rulebook_api(
    State(_st): State<AppState>,
    Json(_body): Json<Value>,
) -> Response {
    err_json(
        StatusCode::FORBIDDEN,
        "RULEBOOK_READ_ONLY",
        "The Rule Book is auto-generated from My Org Settings and is read-only for everyone. Update Settings or the org chart instead.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_hierarchical_folder_isolation_and_prevents_traversal_and_prefix_leaks() {
        let dir = std::env::temp_dir().join(format!("zeto-org-ws-{}", uuid::Uuid::new_v4().simple()));
        let _ = std::fs::create_dir_all(&dir);
        let db = ZetoDb::open(Some(dir.clone())).expect("db");
        let base_ws = dir.join("work_root");
        std::fs::create_dir_all(&base_ws).unwrap();

        db.set_kv(
            super::super::org_settings::ORG_SETTINGS_KV_KEY,
            &json!({
                "defaultWorkspaceName": "Acme Ops",
                "defaultWorkspacePath": base_ws.to_string_lossy()
            }),
        )
        .unwrap();
        db.set_kv(
            super::super::org::ORG_KV_KEY,
            &json!([
                { "id": "ceo", "parentId": null, "title": "CEO", "tier": "executive", "permissionLevel": "standard" },
                { "id": "mgr", "parentId": "ceo", "title": "Manager", "tier": "manager", "permissionLevel": "standard" },
                { "id": "legal", "parentId": "ceo", "title": "Legal", "tier": "specialist", "permissionLevel": "sandbox" },
                { "id": "wrk-1", "parentId": "mgr", "title": "Worker 1", "tier": "worker", "permissionLevel": "standard" },
                { "id": "wrk-10", "parentId": "mgr", "title": "Worker 10", "tier": "worker", "permissionLevel": "standard" }
            ]),
        )
        .unwrap();

        let root = sync_org_workspace_layout(&db).unwrap().expect("root created");
        assert!(rulebook_path(&root).exists());
        assert!(employee_folder_path(&root, "wrk-1").join("RECORDS.md").exists());
        assert!(employee_folder_path(&root, "wrk-10").join("RECORDS.md").exists());

        for (cid, nid) in [("c-ceo", "ceo"), ("c-mgr", "mgr"), ("c-w1", "wrk-1"), ("c-w10", "wrk-10")] {
            db.upsert_chat(&json!({ "id": cid, "isOrgChat": true, "orgNodeId": nid, "messages": [] })).unwrap();
        }

        // CEO reads everything, writes own folder only (RULEBOOK.md is read-only for everyone)
        assert!(check_org_fs_access(&db, "c-ceo", &employee_folder_path(&root, "wrk-1").join("RECORDS.md"), false).is_ok());
        assert!(check_org_fs_access(&db, "c-ceo", &employee_folder_path(&root, "legal").join("RECORDS.md"), false).is_ok());
        assert!(check_org_fs_access(&db, "c-ceo", &rulebook_path(&root), false).is_ok());
        assert!(check_org_fs_access(&db, "c-ceo", &rulebook_path(&root), true).is_err());

        // Manager reads self, its workers, and RULEBOOK.md — NOT legal or ceo
        assert!(check_org_fs_access(&db, "c-mgr", &rulebook_path(&root), false).is_ok());
        assert!(check_org_fs_access(&db, "c-mgr", &employee_folder_path(&root, "wrk-1").join("RECORDS.md"), false).is_ok());
        assert!(check_org_fs_access(&db, "c-mgr", &employee_folder_path(&root, "legal").join("RECORDS.md"), false).is_err());
        assert!(check_org_fs_access(&db, "c-mgr", &employee_folder_path(&root, "ceo").join("RECORDS.md"), false).is_err());
        assert!(check_org_fs_access(&db, "c-mgr", &employee_folder_path(&root, "wrk-1").join("RECORDS.md"), true).is_err());

        // Worker 1 reads/writes own folder & reads RULEBOOK.md; CANNOT read wrk-10 (prefix test), traversal, mgr, ceo, legal
        assert!(check_org_fs_access(&db, "c-w1", &rulebook_path(&root), false).is_ok());
        assert!(check_org_fs_access(&db, "c-w1", &employee_folder_path(&root, "wrk-1").join("RECORDS.md"), true).is_ok());
        assert!(check_org_fs_access(&db, "c-w1", &employee_folder_path(&root, "wrk-10").join("RECORDS.md"), false).is_err());
        assert!(check_org_fs_access(&db, "c-w1", &employee_folder_path(&root, "wrk-1").join("..").join("wrk-10").join("RECORDS.md"), false).is_err());
        assert!(check_org_fs_access(&db, "c-w1", &employee_folder_path(&root, "mgr").join("RECORDS.md"), false).is_err());
        assert!(check_org_fs_access(&db, "c-w1", &rulebook_path(&root), true).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
