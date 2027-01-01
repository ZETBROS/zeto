use crate::db::ZetoDb;
use serde_json::{json, Value};
use std::path::Path;
pub fn is_mcp_server(p: &Value) -> bool {
    p.get("kind")
        .and_then(|v| v.as_str())
        .map(|k| k.eq_ignore_ascii_case("mcp"))
        .unwrap_or(false)
}

pub fn is_native_skill_plugin(p: &Value) -> bool {
    if p.get("builtIn").and_then(|v| v.as_bool()).unwrap_or(false) {
        return true;
    }
    let kind = p.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    if kind == "Built-in Core" || kind == "Local Tool" {
        return true;
    }
    let id = p.get("id").and_then(|v| v.as_str()).unwrap_or("");
    matches!(id, "plg-ps" | "plg-browser" | "plg-fs" | "plg-desktop")
}

pub fn list_plugins_and_mcp(db: &ZetoDb) -> Value {
    let raw = db.list_plugins().unwrap_or_default();
    let mcp_servers: Vec<Value> = raw
        .iter()
        .filter(|p| is_mcp_server(p))
        .map(|s| {
            let mut m = s.clone();
            if let Some(obj) = m.as_object_mut() {
                if !obj.get("tools").map(|v| v.is_array()).unwrap_or(false) {
                    obj.insert("tools".into(), json!([]));
                }
                if !obj.get("args").map(|v| v.is_array()).unwrap_or(false) {
                    obj.insert("args".into(), json!([]));
                }
                obj.entry("status").or_insert_with(|| json!("disconnected"));
                obj.entry("enabled").or_insert_with(|| json!(true));
                if obj.get("enabled").and_then(|v| v.as_bool()) == Some(false) {
                    obj.insert("status".into(), json!("disconnected"));
                }
            }
            m
        })
        .collect();
    let plugins: Vec<Value> = raw
        .into_iter()
        .filter(|p| !is_native_skill_plugin(p) && !is_mcp_server(p))
        .map(|mut p| {
            if let Some(obj) = p.as_object_mut() {
                if !obj.get("capabilities").map(|v| v.is_array()).unwrap_or(false) {
                    obj.insert("capabilities".into(), json!([]));
                }
                if !obj.get("tools").map(|v| v.is_array()).unwrap_or(false) {
                    obj.insert("tools".into(), json!([]));
                }
            }
            p
        })
        .collect();
    json!({
        "ok": true,
        "plugins": plugins,
        "mcpServers": mcp_servers,
        "servers": mcp_servers,
    })
}

// ── Custom Skills Library (Attach file -> Save -> Use on demand) ─────────────

const CUSTOM_SKILLS_KV: &str = "custom_skills";

fn slugify(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let s = out.trim_matches('-').to_string();
    if s.is_empty() {
        "custom-skill".to_string()
    } else {
        s.chars().take(48).collect()
    }
}

/// Parse optional YAML frontmatter (`--- ... ---`) from a SKILL.md / Markdown / text file.
/// Supports single-line scalars as well as YAML folded/literal block scalars (`>`, `>-`, `|`, `|-`).
pub fn parse_skill_file(raw: &str, fallback_name: &str) -> (String, String, String) {
    let normalized = raw.replace("\r\n", "\n");
    let mut name = fallback_name.trim().to_string();
    let mut desc = String::new();
    let mut body = normalized.trim().to_string();

    if let Some(after_open) = normalized.strip_prefix("---\n") {
        if let Some(end_idx) = after_open.find("\n---") {
            let fm = &after_open[..end_idx];
            let rest = &after_open[end_idx + 4..];
            let lines: Vec<&str> = fm.lines().collect();
            let mut i = 0usize;
            while i < lines.len() {
                let line = lines[i];
                if line.starts_with(' ') || line.starts_with('\t') || line.trim().is_empty() {
                    i += 1;
                    continue;
                }
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_ascii_lowercase();
                    let raw_val = v.trim();
                    let is_block = matches!(raw_val, ">" | ">-" | ">+" | "|" | "|-" | "|+");
                    let val = if is_block {
                        let preserve_newlines = raw_val.starts_with('|');
                        let mut parts: Vec<&str> = Vec::new();
                        let mut j = i + 1;
                        while j < lines.len() {
                            let next = lines[j];
                            if next.starts_with(' ') || next.starts_with('\t') {
                                parts.push(next.trim());
                                j += 1;
                            } else if next.trim().is_empty() {
                                parts.push("");
                                j += 1;
                            } else {
                                break;
                            }
                        }
                        i = j.saturating_sub(1);
                        let joined = if preserve_newlines {
                            parts.join("\n")
                        } else {
                            parts
                                .into_iter()
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                                .join(" ")
                        };
                        joined.trim().to_string()
                    } else {
                        raw_val.trim_matches('"').trim_matches('\'').to_string()
                    };
                    if key == "name" && !val.is_empty() {
                        name = val;
                    } else if key == "description" && !val.is_empty() {
                        desc = val;
                    }
                }
                i += 1;
            }
            body = rest.trim().to_string();
        }
    } else if let Ok(v) = serde_json::from_str::<Value>(&normalized) {
        if let Some(obj) = v.as_object() {
            if let Some(n) = obj.get("name").and_then(|x| x.as_str()).filter(|s| !s.trim().is_empty()) {
                name = n.trim().to_string();
            }
            if let Some(d) = obj.get("description").and_then(|x| x.as_str()) {
                desc = d.trim().to_string();
            }
            if let Some(c) = obj
                .get("content")
                .or_else(|| obj.get("instructions"))
                .and_then(|x| x.as_str())
            {
                body = c.trim().to_string();
            }
        }
    }

    if desc.is_empty() {
        desc = body
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with('#'))
            .unwrap_or("")
            .chars()
            .take(200)
            .collect();
    }
    if name.is_empty() {
        name = "Untitled Skill".to_string();
    }
    (name, desc, body)
}

fn skill_slug_seg(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = false;
    for ch in raw.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_sep = false;
        } else if !prev_sep && !out.is_empty() {
            out.push('_');
            prev_sep = true;
        }
    }
    let clean = out.trim_matches('_').to_string();
    if clean.is_empty() {
        fallback.to_string()
    } else {
        clean.chars().take(48).collect()
    }
}

fn parse_skill_frontmatter_full(raw: &str, fallback_name: &str) -> (String, String, Option<String>, Option<String>, String) {
    let (name, desc, body) = parse_skill_file(raw, fallback_name);
    let mut source_path: Option<String> = None;
    let mut updated_at: Option<String> = None;
    let trimmed = raw.trim_start();
    if let Some(after) = trimmed.strip_prefix("---") {
        if let Some(end_idx) = after.find("\n---") {
            for line in after[..end_idx].lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
                    if val.is_empty() || val.eq_ignore_ascii_case("null") {
                        continue;
                    }
                    if key == "sourcepath" || key == "source_path" {
                        source_path = Some(val);
                    } else if key == "updatedat" || key == "updated_at" {
                        updated_at = Some(val);
                    }
                }
            }
        }
    }
    (name, desc, source_path, updated_at, body)
}

fn parse_source_skill_coords(source_path: Option<&str>) -> Option<(String, String)> {
    let sp = source_path?.trim().replace('\\', "/");
    let rest = sp
        .strip_prefix("memory/skills/")
        .or_else(|| sp.strip_prefix("skills/"))?;
    let parts: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() >= 2 {
        Some((
            skill_slug_seg(parts[0], "custom"),
            skill_slug_seg(parts[1], "skill"),
        ))
    } else {
        None
    }
}

/// One-time migration moving any legacy `custom_skills` KV entries into the single unified
/// `memory/skills/<category>/<specific_skill>/SKILL.md` hierarchy.
fn migrate_legacy_custom_skills(db: &ZetoDb) {
    let legacy = db
        .get_kv(CUSTOM_SKILLS_KV)
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    if legacy.is_empty() {
        return;
    }
    for s in &legacy {
        let name = s.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
        let content = s.get("content").and_then(|v| v.as_str()).unwrap_or("").trim();
        if name.is_empty() || content.is_empty() {
            continue;
        }
        let desc = s.get("description").and_then(|v| v.as_str()).unwrap_or("");
        let src = s.get("sourcePath").and_then(|v| v.as_str());
        let (cat, slug) = parse_source_skill_coords(src)
            .unwrap_or_else(|| ("custom".to_string(), skill_slug_seg(name, "skill")));
        let _ = write_hierarchical_skill_file(db, &cat, &slug, name, desc, content, src);
    }
    let _ = db.set_kv(CUSTOM_SKILLS_KV, &json!([]));
}

fn write_hierarchical_skill_file(
    db: &ZetoDb,
    category: &str,
    skill_slug: &str,
    name: &str,
    description: &str,
    content: &str,
    source_path: Option<&str>,
) -> Result<Value, String> {
    let clean_name = crate::skill_memory::redact_secrets(name.trim());
    if clean_name.is_empty() {
        return Err("Skill name is required.".to_string());
    }
    let clean_body = crate::skill_memory::redact_secrets(content.trim());
    if clean_body.is_empty() {
        return Err("Skill content/instructions cannot be empty.".to_string());
    }
    let clean_desc = crate::skill_memory::redact_secrets(description.trim());
    let cat = skill_slug_seg(category, "custom");
    let leaf = skill_slug_seg(skill_slug, &skill_slug_seg(&clean_name, "skill"));
    let folder_rel = format!("skills/{cat}/{leaf}");
    let file_rel = format!("{folder_rel}/SKILL.md");

    let root = crate::skill_memory::ensure_layout(&db.data_dir)?;
    let skill_dir = root.join("skills").join(&cat).join(&leaf);
    let saved_file = skill_dir.join("SKILL.md");
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let clean_name_safe = clean_name.replace(['\r', '\n'], " ");
    let clean_desc_safe = clean_desc.replace(['\r', '\n'], " ");
    let guard = crate::skill_guard::scan_skill(&clean_name_safe, &clean_body);
    if guard.get("safe").and_then(|v| v.as_bool()) == Some(false) {
        let issues: Vec<String> = guard
            .get("findings")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|f| f.get("message").and_then(|v| v.as_str()).map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default();
        return Err(format!("Skill blocked by security guard: {}", issues.join("; ")));
    }
    std::fs::create_dir_all(&skill_dir)
        .map_err(|e| format!("Failed to create {folder_rel}: {e}"))?;
    let src_line = source_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("sourcePath: {}\n", s.replace(['\r', '\n'], " ")))
        .unwrap_or_default();
    let file_text = format!(
        "---\nname: {clean_name_safe}\ndescription: {clean_desc_safe}\ncategory: {cat}\nskill: {leaf}\n{src_line}updatedAt: {now}\n---\n\n{clean_body}\n",
    );
    std::fs::write(&saved_file, file_text.as_bytes())
        .map_err(|e| format!("Failed to write {file_rel}: {e}"))?;

    let mut kws: Vec<String> = vec![cat.clone(), leaf.clone()];
    for tok in clean_name.to_ascii_lowercase().split(|c: char| !c.is_ascii_alphanumeric()) {
        if tok.len() >= 3 && !kws.contains(&tok.to_string()) {
            kws.push(tok.to_string());
        }
    }
    kws.truncate(6);
    let summary = if clean_desc.is_empty() {
        clean_name.clone()
    } else {
        clean_desc.clone()
    };
    let _ = crate::skill_memory::upsert_index_entry(&root, &folder_rel, &kws, &summary);

    Ok(json!({
        "id": folder_rel,
        "name": clean_name,
        "description": clean_desc,
        "category": cat,
        "skill": leaf,
        "path": file_rel,
        "content": clean_body,
        "enabled": true,
        "sourcePath": source_path.map(|s| json!(s)).unwrap_or(Value::Null),
        "savedPath": saved_file.to_string_lossy().to_string(),
        "updatedAt": now,
    }))
}

/// Unified skill listing reading directly from `memory/skills/<category>/<specific_skill>/SKILL.md`.
pub fn list_custom_skills(db: &ZetoDb) -> Vec<Value> {
    migrate_legacy_custom_skills(db);
    let Ok(root) = crate::skill_memory::ensure_layout(&db.data_dir) else {
        return Vec::new();
    };
    let skills_root = root.join("skills");
    let Ok(cats) = std::fs::read_dir(&skills_root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for cat_entry in cats.flatten() {
        let cat_path = cat_entry.path();
        if !cat_path.is_dir() {
            continue;
        }
        let cat_name = cat_entry.file_name().to_string_lossy().to_string();
        let Ok(leaves) = std::fs::read_dir(&cat_path) else {
            continue;
        };
        for leaf_entry in leaves.flatten() {
            let leaf_path = leaf_entry.path();
            if !leaf_path.is_dir() {
                continue;
            }
            let leaf_name = leaf_entry.file_name().to_string_lossy().to_string();
            let skill_md = leaf_path.join("SKILL.md");
            if !skill_md.is_file() {
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(&skill_md) else {
                continue;
            };
            let (name, desc, source_path, updated_at, body) =
                parse_skill_frontmatter_full(&raw, &leaf_name.replace('_', " "));
            let folder_rel = format!("skills/{cat_name}/{leaf_name}");
            out.push(json!({
                "id": folder_rel,
                "name": name,
                "description": desc,
                "category": cat_name,
                "skill": leaf_name,
                "path": format!("{folder_rel}/SKILL.md"),
                "content": body,
                "enabled": true,
                "sourcePath": source_path.map(|s| json!(s)).unwrap_or(Value::Null),
                "savedPath": skill_md.to_string_lossy().to_string(),
                "updatedAt": updated_at.map(|s| json!(s)).unwrap_or(Value::Null),
            }));
        }
    }
    out.sort_by(|a, b| {
        let ta = a.get("updatedAt").and_then(|v| v.as_str()).unwrap_or("");
        let tb = b.get("updatedAt").and_then(|v| v.as_str()).unwrap_or("");
        tb.cmp(ta).then_with(|| {
            let na = a.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let nb = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
            na.cmp(nb)
        })
    });
    out
}

pub fn list_custom_skills_summary(db: &ZetoDb) -> Vec<Value> {
    list_custom_skills(db)
        .into_iter()
        .map(|s| {
            json!({
                "id": s.get("id").cloned().unwrap_or(Value::Null),
                "name": s.get("name").cloned().unwrap_or(Value::Null),
                "category": s.get("category").cloned().unwrap_or(Value::Null),
                "path": s.get("path").cloned().unwrap_or(Value::Null),
                "description": s.get("description").cloned().unwrap_or_else(|| json!("")),
                "enabled": s.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                "sourcePath": s.get("sourcePath").cloned().unwrap_or(Value::Null),
                "savedPath": s.get("savedPath").cloned().unwrap_or(Value::Null),
                "updatedAt": s.get("updatedAt").cloned().unwrap_or(Value::Null),
            })
        })
        .collect()
}

pub fn get_custom_skill(db: &ZetoDb, id_or_name: &str) -> Option<Value> {
    let needle = id_or_name.trim().replace('\\', "/").to_ascii_lowercase();
    let needle_norm = needle
        .strip_prefix("memory/")
        .unwrap_or(&needle)
        .trim_end_matches("/skill.md")
        .trim_matches('/');
    if needle_norm.is_empty() {
        return None;
    }
    list_custom_skills(db).into_iter().find(|s| {
        let id = s.get("id").and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
        let name = s.get("name").and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
        let leaf = s.get("skill").and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
        let legacy_id = format!("skill-{}", slugify(&name));
        id == needle_norm
            || name == needle_norm
            || leaf == needle_norm
            || legacy_id == needle_norm
            || leaf == slugify(needle_norm).replace('-', "_")
    })
}

pub fn save_hierarchical_skill(
    db: &ZetoDb,
    category: &str,
    skill_slug: &str,
    name: &str,
    description: &str,
    content: &str,
    source_path: Option<&str>,
) -> Result<Value, String> {
    migrate_legacy_custom_skills(db);
    write_hierarchical_skill_file(db, category, skill_slug, name, description, content, source_path)
}

pub fn save_custom_skill(
    db: &ZetoDb,
    name: &str,
    description: &str,
    content: &str,
    source_path: Option<&str>,
) -> Result<Value, String> {
    let (cat, leaf) = parse_source_skill_coords(source_path)
        .unwrap_or_else(|| ("custom".to_string(), skill_slug_seg(name, "skill")));
    save_hierarchical_skill(db, &cat, &leaf, name, description, content, source_path)
}

pub fn save_skill_from_file(
    db: &ZetoDb,
    file_path: &str,
    name_override: Option<&str>,
    desc_override: Option<&str>,
    category_override: Option<&str>,
) -> Result<Value, String> {
    let trimmed = file_path.trim();
    if trimmed.is_empty() {
        return Err("Skill file path is required.".to_string());
    }
    let p = Path::new(trimmed);
    let raw = std::fs::read_to_string(p)
        .map_err(|e| format!("Could not read skill file '{trimmed}': {e}"))?;
    let fallback = p
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.eq_ignore_ascii_case("SKILL"))
        .or_else(|| {
            p.parent()
                .and_then(|par| par.file_name())
                .and_then(|s| s.to_str())
        })
        .unwrap_or("custom-skill");
    let (parsed_name, parsed_desc, body) = parse_skill_file(&raw, fallback);
    let final_name = name_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&parsed_name);
    let final_desc = desc_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&parsed_desc);
    let cat = category_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("custom");
    let leaf = skill_slug_seg(final_name, "skill");
    let saved = save_hierarchical_skill(db, cat, &leaf, final_name, final_desc, &body, Some(trimmed))?;
    if let Some(sp) = saved.get("savedPath").and_then(|v| v.as_str()) {
        super::builtin_core::copy_sibling_references(p, Path::new(sp));
    }
    Ok(saved)
}

pub fn delete_custom_skill(db: &ZetoDb, id_or_name: &str) -> Result<bool, String> {
    let needle = id_or_name.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return Ok(false);
    }
    let all = list_custom_skills(db);
    let exact_id: Vec<Value> = all
        .iter()
        .filter(|s| {
            s.get("id")
                .and_then(|v| v.as_str())
                .map(|id| id.eq_ignore_ascii_case(&needle))
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    let target = if exact_id.len() == 1 {
        exact_id[0].clone()
    } else if exact_id.len() > 1 {
        return Err(format!("Ambiguous skill id '{id_or_name}'."));
    } else {
        let name_matches: Vec<Value> = all
            .iter()
            .filter(|s| {
                s.get("name")
                    .and_then(|v| v.as_str())
                    .map(|n| n.trim().eq_ignore_ascii_case(&needle))
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if name_matches.len() > 1 {
            return Err(format!(
                "Multiple skills named '{id_or_name}'; pass the exact skill id to delete."
            ));
        }
        let Some(one) = name_matches.into_iter().next() else {
            return Ok(false);
        };
        one
    };
    let folder_rel = target.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let saved_path = target.get("savedPath").and_then(|v| v.as_str()).unwrap_or("");
    if !saved_path.is_empty() {
        let md_path = Path::new(saved_path);
        let _ = std::fs::remove_file(md_path);
        if let Some(dir) = md_path.parent() {
            // Remove empty leaf folder if no lessons.md/episodic.md remain
            let is_empty = std::fs::read_dir(dir)
                .map(|mut rd| rd.next().is_none())
                .unwrap_or(false);
            if is_empty {
                let _ = std::fs::remove_dir(dir);
            }
        }
    }
    if !folder_rel.is_empty() {
        if let Ok(root) = crate::skill_memory::ensure_layout(&db.data_dir) {
            let _ = crate::skill_memory::remove_index_entry(&root, folder_rel);
        }
    }
    Ok(true)
}

pub fn is_ref_in_list(list: &[String], target: &Value, id_or_name: &str) -> bool {
    let t_id = target.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let t_name = target.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let q = id_or_name.trim();
    list.iter().any(|entry| {
        let e = entry.trim();
        !e.is_empty()
            && (e.eq_ignore_ascii_case(q)
                || (!t_id.is_empty() && e.eq_ignore_ascii_case(t_id))
                || (!t_name.is_empty() && e.eq_ignore_ascii_case(t_name)))
    })
}

// ── MCP Server Creation & Lookup Helpers ─────────────────────────────────────

pub fn list_mcp_servers_summary(db: &ZetoDb) -> Vec<Value> {
    db.list_plugins()
        .unwrap_or_default()
        .into_iter()
        .filter(is_mcp_server)
        .map(|s| {
            let enabled = s.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            let raw_status = s
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("disconnected");
            let status = if !enabled { "disabled" } else { raw_status };
            let tool_count = s
                .get("tools")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            json!({
                "id": s.get("id").cloned().unwrap_or(Value::Null),
                "name": s.get("name").cloned().unwrap_or(Value::Null),
                "transport": s.get("transport").cloned().unwrap_or_else(|| json!("stdio")),
                "url": s.get("url").or_else(|| s.get("endpoint")).cloned().unwrap_or(Value::Null),
                "command": s.get("command").cloned().unwrap_or(Value::Null),
                "description": s.get("description").cloned().unwrap_or_else(|| json!("")),
                "enabled": enabled,
                "status": status,
                "lastError": s.get("lastError").cloned().unwrap_or(Value::Null),
                "toolCount": tool_count,
            })
        })
        .collect()
}

/// Enrich MCP server summary records with live pooled session connectivity.
pub fn enrich_mcp_servers_with_pool(
    mut servers: Vec<Value>,
    active_keys: &std::collections::BTreeSet<String>,
) -> Vec<Value> {
    for s in &mut servers {
        let Some(obj) = s.as_object_mut() else {
            continue;
        };
        let enabled = obj.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
        let id_low = obj
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let name_low = obj
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let is_live = (!id_low.is_empty() && active_keys.contains(&id_low))
            || (!name_low.is_empty() && active_keys.contains(&name_low));
        let stored_status = obj
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("disconnected")
            .to_string();
        let connected = enabled && (is_live || stored_status.eq_ignore_ascii_case("connected"));
        let status = if !enabled {
            "disabled".to_string()
        } else if connected {
            "connected".to_string()
        } else if stored_status.eq_ignore_ascii_case("error") {
            "error".to_string()
        } else {
            "disconnected".to_string()
        };
        obj.insert("connected".into(), json!(connected));
        obj.insert("status".into(), json!(status));
    }
    servers
}

/// Compact volatile-tail prompt block informing the model about enabled MCP servers that are
/// currently disconnected/errored (so it never assumes an enabled server is ready when it isn't).
pub fn format_mcp_status_block(
    db: &ZetoDb,
    active_keys: &std::collections::BTreeSet<String>,
) -> Option<String> {
    let enriched = enrich_mcp_servers_with_pool(list_mcp_servers_summary(db), active_keys);
    let mut lines: Vec<String> = Vec::new();
    for s in enriched {
        let enabled = s.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
        if !enabled {
            continue;
        }
        let connected = s.get("connected").and_then(|v| v.as_bool()).unwrap_or(false);
        let id = s.get("id").and_then(|v| v.as_str()).unwrap_or("unknown");
        let name = s.get("name").and_then(|v| v.as_str()).unwrap_or(id);
        let transport = s.get("transport").and_then(|v| v.as_str()).unwrap_or("stdio");
        if connected {
            lines.push(format!("- {name} (`{id}`, {transport}): enabled & connected"));
        } else {
            let status = s.get("status").and_then(|v| v.as_str()).unwrap_or("disconnected");
            let err_note = s
                .get("lastError")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|e| !e.is_empty())
                .map(|e| format!(" (last error: {e})"))
                .unwrap_or_default();
            lines.push(format!(
                "- {name} (`{id}`, {transport}): ENABLED but {} — not connected yet; inform the user or check its setup before relying on its tools.{err_note}",
                status.to_ascii_uppercase()
            ));
        }
    }
    if lines.is_empty() {
        None
    } else {
        Some(format!("[MCP Server Status]\n{}", lines.join("\n")))
    }
}

pub fn resolve_mcp_server(db: &ZetoDb, id_or_name: &str) -> Option<Value> {
    let needle = id_or_name.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    db.list_plugins().unwrap_or_default().into_iter().find(|p| {
        p.get("kind").and_then(|v| v.as_str()) == Some("mcp")
            && (p
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.eq_ignore_ascii_case(&needle))
                .unwrap_or(false)
                || p.get("name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.eq_ignore_ascii_case(&needle))
                    .unwrap_or(false))
    })
}

pub fn create_mcp_server(db: &ZetoDb, args: &Value) -> Result<Value, String> {
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "MCP server `name` is required.".to_string())?;
    let raw_transport = args
        .get("transport")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let url = args
        .get("url")
        .or_else(|| args.get("endpoint"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let command = args
        .get("command")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();

    let transport = if !raw_transport.is_empty() {
        raw_transport
    } else if url.starts_with("http://") || url.starts_with("https://") {
        "http".to_string()
    } else {
        "stdio".to_string()
    };

    if matches!(transport.as_str(), "http" | "sse") && url.is_empty() {
        return Err("HTTP/SSE MCP server requires a `url` (http:// or https://).".to_string());
    }
    if transport == "stdio" && command.is_empty() {
        return Err("stdio MCP server requires a `command` (e.g. 'npx', 'uvx', 'python', 'node').".to_string());
    }

    let id = args
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("mcp-{}", slugify(name)));

    let cmd_args: Vec<Value> = args
        .get("args")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| json!(s)))
                .collect()
        })
        .unwrap_or_default();
    let description = args
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let headers = args
        .get("headers")
        .filter(|v| v.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let env = args
        .get("env")
        .filter(|v| v.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let cwd = args
        .get("cwd")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let record = json!({
        "id": id,
        "name": name,
        "kind": "mcp",
        "transport": transport,
        "url": if url.is_empty() { Value::Null } else { json!(url) },
        "endpoint": if url.is_empty() { Value::Null } else { json!(url) },
        "command": if command.is_empty() { Value::Null } else { json!(command) },
        "args": cmd_args,
        "headers": headers,
        "env": env,
        "cwd": cwd.map(|c| json!(c)).unwrap_or(Value::Null),
        "tools": [],
        "status": "disconnected",
        "connected": false,
        "description": description,
        "enabled": args.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
        "createdAt": chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    });
    db.upsert_plugin(&record)
}

pub fn delete_mcp_server(db: &ZetoDb, id_or_name: &str) -> Result<bool, String> {
    let Some(found) = resolve_mcp_server(db, id_or_name) else {
        return Ok(false);
    };
    let id = found.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if id.is_empty() {
        return Ok(false);
    }
    db.delete_plugin(id)
}

#[cfg(test)]
mod tests {
    use super::super::build_render_preview_html;
    use super::*;

    #[test]
    fn parses_skill_md_frontmatter_and_json_skills() {
        let md = "---\nname: Code Reviewer\ndescription: Finds bugs and risks fast.\n---\n\n# Steps\n1. Read diff.\n2. Flag bugs.";
        let (name, desc, body) = parse_skill_file(md, "fallback");
        assert_eq!(name, "Code Reviewer");
        assert_eq!(desc, "Finds bugs and risks fast.");
        assert!(body.contains("Read diff."));

        let js = r#"{"name":"SQL Helper","description":"Writes safe SQL","content":"Always parameterize queries."}"#;
        let (n2, d2, b2) = parse_skill_file(js, "fallback");
        assert_eq!(n2, "SQL Helper");
        assert_eq!(d2, "Writes safe SQL");
        assert_eq!(b2, "Always parameterize queries.");
    }

    #[test]
    fn assigned_ref_matcher_matches_id_or_name() {
        let list = vec!["skill-code-reviewer".to_string(), "GitHub".to_string()];
        assert!(is_ref_in_list(&list, &json!({ "id": "skill-code-reviewer", "name": "Code Reviewer" }), "Code Reviewer"));
        assert!(!is_ref_in_list(&list, &json!({ "id": "skill-other", "name": "Other" }), "Other"));
        assert!(is_ref_in_list(&list, &json!({ "id": "mcp-gh", "name": "GitHub" }), "github"));
    }

    #[test]
    fn mcp_enrichment_reports_enabled_disconnected_and_disabled_states() {
        let mut live = std::collections::BTreeSet::new();
        live.insert("mcp-live".to_string());
        let servers = vec![
            json!({ "id": "mcp-live", "name": "Live", "transport": "http", "enabled": true, "status": "disconnected" }),
            json!({ "id": "mcp-down", "name": "Blender MCP", "transport": "stdio", "enabled": true, "status": "disconnected", "lastError": "EOF" }),
            json!({ "id": "mcp-off", "name": "Off", "transport": "stdio", "enabled": false, "status": "connected" }),
        ];
        let enriched = enrich_mcp_servers_with_pool(servers, &live);
        assert_eq!(enriched[0]["connected"], json!(true));
        assert_eq!(enriched[0]["status"], json!("connected"));
        assert_eq!(enriched[1]["connected"], json!(false));
        assert_eq!(enriched[1]["status"], json!("disconnected"));
        assert_eq!(enriched[2]["connected"], json!(false));
        assert_eq!(enriched[2]["status"], json!("disabled"));
    }

    #[test]
    fn render_preview_wraps_snippet_with_theme_and_error_trap() {
        let html = build_render_preview_html("<svg viewBox='0 0 10 10'></svg>", "svg", "dark", 300, 100);
        assert!(html.contains("ZETO_PREVIEW_JSERR:"));
        assert!(html.contains("--bg-canvas:#1c1c1e"));
        assert!(html.contains("width:300px;height:100px;"));
        assert!(html.contains("<svg viewBox='0 0 10 10'></svg>"));
    }

    #[test]
    fn unified_skill_hierarchy_stores_indexes_loads_and_deletes() {
        let dir = std::env::temp_dir().join(format!("zeto-unified-skill-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).unwrap();

        let saved = save_hierarchical_skill(
            &db,
            "rust",
            "cargo_debugging",
            "Cargo Debugging",
            "Diagnose GNU linker and cargo errors quickly",
            "# Cargo Debugging\n- Check dlltool shim",
            None,
        )
        .unwrap();
        assert_eq!(saved["id"], json!("skills/rust/cargo_debugging"));
        assert_eq!(saved["path"], json!("skills/rust/cargo_debugging/SKILL.md"));
        let disk_path = dir.join("memory/skills/rust/cargo_debugging/SKILL.md");
        assert!(disk_path.is_file());
        let index_md = std::fs::read_to_string(dir.join("memory/INDEX.md")).unwrap();
        assert!(index_md.contains("skills/rust/cargo_debugging"));

        assert_eq!(list_custom_skills(&db).len(), 1);
        assert!(get_custom_skill(&db, "Cargo Debugging").is_some());
        assert!(get_custom_skill(&db, "skills/rust/cargo_debugging").is_some());
        assert!(get_custom_skill(&db, "cargo_debugging").is_some());

        // Legacy KV migration moves old records cleanly into memory/skills/custom/<slug>/SKILL.md
        db.set_kv(
            CUSTOM_SKILLS_KV,
            &json!([{ "name": "Legacy Tool", "description": "Old KV skill", "content": "Old steps" }]),
        )
        .unwrap();
        let all = list_custom_skills(&db);
        assert_eq!(all.len(), 2);
        assert!(dir.join("memory/skills/custom/legacy_tool/SKILL.md").is_file());
        assert_eq!(db.get_kv(CUSTOM_SKILLS_KV).unwrap().unwrap().as_array().unwrap().len(), 0);

        assert!(delete_custom_skill(&db, "skills/rust/cargo_debugging").unwrap());
        assert!(!disk_path.exists());
        let index_after = std::fs::read_to_string(dir.join("memory/INDEX.md")).unwrap();
        assert!(!index_after.contains("skills/rust/cargo_debugging"));

        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
