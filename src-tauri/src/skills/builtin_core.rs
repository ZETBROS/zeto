use crate::db::ZetoDb;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;

use super::registry::{get_custom_skill, list_custom_skills_summary, parse_skill_file};

struct BuiltinCoreSpec {
    slug: &'static str,
    trigger: &'static str,
    raw_md: &'static str,
}

const BUILTIN_CORE_SPECS: &[BuiltinCoreSpec] = &[
    BuiltinCoreSpec {
        slug: "root-cause-patch",
        trigger: "Reproduce bugs, isolate root cause, ship minimal fixes + regression tests.",
        raw_md: include_str!("../../../skills/core/root-cause-patch/SKILL.md"),
    },
    BuiltinCoreSpec {
        slug: "safe-restructure",
        trigger: "Multi-file behavior-preserving refactors and library/API upgrades in verified slices.",
        raw_md: include_str!("../../../skills/core/safe-restructure/SKILL.md"),
    },
    BuiltinCoreSpec {
        slug: "readonly-code-review",
        trigger: "Read-only PR/codebase review and bug/concurrency hunting with file:line findings.",
        raw_md: include_str!("../../../skills/core/readonly-code-review/SKILL.md"),
    },
    BuiltinCoreSpec {
        slug: "live-browser-qa",
        trigger: "Live web UI E2E flows, console/network cleanliness, hydration, and mobile layout checks.",
        raw_md: include_str!("../../../skills/core/live-browser-qa/SKILL.md"),
    },
    BuiltinCoreSpec {
        slug: "local-git-ops",
        trigger: "Local Git branches, explicit staging, worktrees, rebases, conflicts, and reflog recovery.",
        raw_md: include_str!("../../../skills/core/local-git-ops/SKILL.md"),
    },
    BuiltinCoreSpec {
        slug: "zeto-skill-forge",
        trigger: "Author or refine Zeto SKILL.md playbooks, update skill README catalogs, and validate evals.",
        raw_md: include_str!("../../../skills/core/zeto-skill-forge/SKILL.md"),
    },
    BuiltinCoreSpec {
        slug: "blueprint-before-code",
        trigger: "Clarify ambiguities (2-4 questions) and draft testable RFCs/specs before coding.",
        raw_md: include_str!("../../../skills/core/blueprint-before-code/SKILL.md"),
    },
    BuiltinCoreSpec {
        slug: "gh-pr-ci-triage",
        trigger: "Remote GitHub gh CLI ops: PRs, paginated review comments, Actions CI triage, releases.",
        raw_md: include_str!("../../../skills/core/gh-pr-ci-triage/SKILL.md"),
    },
    BuiltinCoreSpec {
        slug: "app-security-hardening",
        trigger: "OWASP/authz hardening, injection prevention, secret rotation, and dependency audits.",
        raw_md: include_str!("../../../skills/core/app-security-hardening/SKILL.md"),
    },
    BuiltinCoreSpec {
        slug: "untrusted-artifact-safety",
        trigger: "Vet untrusted GitHub repos, HuggingFace models/datasets, downloads, and archives for malware before running.",
        raw_md: include_str!("../../../skills/core/untrusted-artifact-safety/SKILL.md"),
    },
    BuiltinCoreSpec {
        slug: "profile-and-trim",
        trigger: "Profile measured CPU/memory/SQL/bundle bottlenecks and trim post-build bloat.",
        raw_md: include_str!("../../../skills/core/profile-and-trim/SKILL.md"),
    },
    BuiltinCoreSpec {
        slug: "scratch-feasibility-test",
        trigger: "Time-boxed throwaway prototype in isolated scratch space for one technical unknown.",
        raw_md: include_str!("../../../skills/core/scratch-feasibility-test/SKILL.md"),
    },
    BuiltinCoreSpec {
        slug: "multi-agent-fanout",
        trigger: "Fan-out/fan-in concurrent sub-agents with disjoint file scopes and worktree isolation.",
        raw_md: include_str!("../../../skills/core/multi-agent-fanout/SKILL.md"),
    },
    BuiltinCoreSpec {
        slug: "plugin-creator",
        trigger: "Ask scoping questions first and guide building a Zeto plugin bundle (MCP tools, skills, hooks).",
        raw_md: include_str!("../../../skills/core/plugin-creator/SKILL.md"),
    },
];

fn normalize_skill_key(raw: &str) -> String {
    let low = raw.trim().replace('\\', "/").to_ascii_lowercase();
    low.strip_prefix("memory/")
        .unwrap_or(&low)
        .trim_end_matches("/skill.md")
        .trim_matches('/')
        .to_string()
}

fn slug_match_key(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

fn build_builtin_record(spec: &BuiltinCoreSpec, include_content: bool) -> Value {
    let (name, desc, body) = parse_skill_file(spec.raw_md, spec.slug);
    let id = format!("skills/core/{}", spec.slug);
    let path = format!("{id}/SKILL.md");
    if include_content {
        json!({
            "id": id,
            "name": name,
            "description": desc,
            "category": "core",
            "skill": spec.slug,
            "layer": "core",
            "builtIn": true,
            "path": path,
            "content": body,
            "enabled": true,
            "sourcePath": Value::Null,
            "savedPath": Value::Null,
            "updatedAt": Value::Null,
        })
    } else {
        json!({
            "id": id,
            "name": name,
            "category": "core",
            "layer": "core",
            "builtIn": true,
            "path": path,
            "description": desc,
            "enabled": true,
            "sourcePath": Value::Null,
            "savedPath": Value::Null,
            "updatedAt": Value::Null,
        })
    }
}

pub fn list_builtin_core_skills() -> Vec<Value> {
    BUILTIN_CORE_SPECS
        .iter()
        .map(|spec| build_builtin_record(spec, true))
        .collect()
}

pub fn is_builtin_core_skill(id_or_name: &str) -> bool {
    get_builtin_core_skill(id_or_name).is_some()
}

fn get_builtin_core_skill(id_or_name: &str) -> Option<Value> {
    let norm = normalize_skill_key(id_or_name);
    if norm.is_empty() {
        return None;
    }
    let norm_slug = slug_match_key(&norm);
    BUILTIN_CORE_SPECS.iter().find_map(|spec| {
        let id = format!("skills/core/{}", spec.slug);
        let legacy_id = format!("skill-{}", spec.slug);
        let core_prefixed = format!("core/{}", spec.slug);
        let matched = norm == id
            || norm == spec.slug
            || norm == legacy_id
            || norm == core_prefixed
            || norm_slug == spec.slug;
        if matched {
            Some(build_builtin_record(spec, true))
        } else {
            None
        }
    })
}

/// Returns both user-saved custom skills and built-in Layer 1 core skills.
/// User-saved custom skills take precedence if they match a built-in core slug.
pub fn list_all_skills_summary(db: &ZetoDb) -> Vec<Value> {
    let mut out = list_custom_skills_summary(db);
    let mut seen: HashSet<String> = HashSet::new();
    for s in &out {
        if let Some(id) = s.get("id").and_then(|v| v.as_str()) {
            seen.insert(normalize_skill_key(id));
        }
        if let Some(name) = s.get("name").and_then(|v| v.as_str()) {
            seen.insert(slug_match_key(name));
        }
    }
    for spec in BUILTIN_CORE_SPECS {
        let id = format!("skills/core/{}", spec.slug);
        if seen.contains(&id) || seen.contains(spec.slug) {
            continue;
        }
        out.push(build_builtin_record(spec, false));
    }
    out
}

/// Resolves a skill by ID or name, checking user custom skills first and then built-in core skills.
pub fn get_any_skill(db: &ZetoDb, id_or_name: &str) -> Option<Value> {
    get_custom_skill(db, id_or_name).or_else(|| get_builtin_core_skill(id_or_name))
}

/// Reads a flat 1-level `references/<file>.md` sibling for a skill if present on disk.
/// Rejects path traversal or nested subdirectories to enforce strict 1-level depth.
pub fn read_skill_reference(skill: &Value, reference: &str) -> Result<Value, String> {
    let clean = reference.trim().replace('\\', "/");
    let fname = clean.strip_prefix("references/").unwrap_or(&clean);
    if fname.is_empty()
        || fname.contains('/')
        || fname.contains("..")
        || !fname.to_ascii_lowercase().ends_with(".md")
    {
        return Err(format!(
            "Invalid reference '{reference}': provide a flat 1-level markdown filename inside references/ (e.g. 'ffmpeg-recipes.md')."
        ));
    }
    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    if let Some(sp) = skill.get("savedPath").and_then(|v| v.as_str()) {
        if let Some(dir) = Path::new(sp).parent() {
            roots.push(dir.join("references"));
        }
    }
    if let Some(src) = skill.get("sourcePath").and_then(|v| v.as_str()) {
        if let Some(dir) = Path::new(src).parent() {
            roots.push(dir.join("references"));
        }
    }
    for rdir in roots {
        let candidate = rdir.join(fname);
        if candidate.is_file() {
            let content = std::fs::read_to_string(&candidate)
                .map_err(|e| format!("Failed reading reference '{fname}': {e}"))?;
            let guard = crate::skill_guard::scan_skill(fname, &content);
            if guard.get("safe").and_then(|v| v.as_bool()) == Some(false) {
                return Err(format!(
                    "Reference '{fname}' blocked by security guard."
                ));
            }
            return Ok(json!({
                "ok": true,
                "skill": skill.get("name").cloned().unwrap_or(Value::Null),
                "reference": format!("references/{fname}"),
                "content": content,
            }));
        }
    }
    Err(format!(
        "Reference 'references/{fname}' not found for skill '{}'.",
        skill.get("name").and_then(|v| v.as_str()).unwrap_or("")
    ))
}

/// Copies flat 1-level `references/*.md` files alongside an imported SKILL.md into the saved
/// skill's directory (skipping any file that fails `skill_guard`).
pub(crate) fn copy_sibling_references(source_skill_file: &Path, saved_skill_file: &Path) {
    let Some(src_refs) = source_skill_file.parent().map(|d| d.join("references")) else {
        return;
    };
    if !src_refs.is_dir() {
        return;
    }
    let Some(dst_refs) = saved_skill_file.parent().map(|d| d.join("references")) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&src_refs) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().to_string();
        if !fname.to_ascii_lowercase().ends_with(".md") {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&p) else {
            continue;
        };
        if crate::skill_guard::scan_skill(&fname, &content)
            .get("safe")
            .and_then(|v| v.as_bool())
            != Some(true)
        {
            continue;
        }
        if std::fs::create_dir_all(&dst_refs).is_ok() {
            let _ = std::fs::write(dst_refs.join(&fname), content.as_bytes());
        }
    }
}

/// Compact Tier-1 progressive-disclosure Core Skills index (~230 tokens total) injected into
/// Zeto's static system prompt prefix.
pub fn format_core_skills_index() -> String {
    let mut lines = Vec::with_capacity(BUILTIN_CORE_SPECS.len() + 2);
    lines.push("[Core Skills]".to_string());
    lines.push(
        "When a task matches a slug below, load it first with `use_skill({ skill: \"<slug>\" })`. Check `list_skills` via `toolbox` for custom skills."
            .to_string(),
    );
    for spec in BUILTIN_CORE_SPECS {
        lines.push(format!("- `{}`: {}", spec.slug, spec.trigger));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skills::registry::save_custom_skill;

    fn validate_skill_md(folder_name: &str, raw: &str, label: &str) {
        assert!(
            !folder_name.is_empty()
                && folder_name.len() <= 64
                && !folder_name.contains("--")
                && folder_name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "{label}: invalid slug '{folder_name}'"
        );
        let lines = raw.lines().count();
        assert!(
            lines <= 200,
            "{label}: SKILL.md has {lines} lines (target <= 200)"
        );
        let (name, desc, body) = parse_skill_file(raw, "fallback");
        assert_eq!(name, folder_name, "{label}: frontmatter name must match folder");
        assert!(
            !desc.is_empty() && desc != ">-" && desc != ">" && desc != "|",
            "{label}: broken description parse: '{desc}'"
        );
        assert!(
            desc.contains("Use when") && desc.contains("Do NOT use when"),
            "{label}: description must contain 'Use when' and 'Do NOT use when': {desc}"
        );
        assert!(
            body.contains("## Non-Negotiable Guardrails")
                && body.contains("## Mandatory Verification Gate"),
            "{label}: missing required body sections"
        );
        let guard = crate::skill_guard::scan_skill(&name, raw);
        assert_eq!(
            guard["safe"],
            json!(true),
            "{label}: failed skill_guard scan: {guard}"
        );
    }

    #[test]
    fn all_13_core_skills_parse_and_pass_spec_and_guard() {
        assert_eq!(BUILTIN_CORE_SPECS.len(), 14);
        let builtins = list_builtin_core_skills();
        assert_eq!(builtins.len(), 14);
        for spec in BUILTIN_CORE_SPECS {
            validate_skill_md(spec.slug, spec.raw_md, spec.slug);
        }
    }

    #[test]
    fn all_local_domain_skills_and_references_pass_spec_and_guard() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let local_root = manifest_dir.join("..").join("local-skills");
        assert!(local_root.is_dir(), "expected local-skills directory at {}", local_root.display());

        let mut skill_count = 0usize;
        let mut ref_count = 0usize;
        let packs = std::fs::read_dir(&local_root).expect("read local-skills");
        for pack_entry in packs.flatten() {
            let pack_path = pack_entry.path();
            if !pack_path.is_dir() {
                continue;
            }
            for skill_entry in std::fs::read_dir(&pack_path).expect("read pack").flatten() {
                let skill_dir = skill_entry.path();
                if !skill_dir.is_dir() {
                    continue;
                }
                let slug = skill_entry.file_name().to_string_lossy().to_string();
                let skill_md = skill_dir.join("SKILL.md");
                assert!(skill_md.is_file(), "missing SKILL.md in {}", skill_dir.display());
                let raw = std::fs::read_to_string(&skill_md).expect("read SKILL.md");
                validate_skill_md(&slug, &raw, &skill_md.to_string_lossy());
                skill_count += 1;

                let refs_dir = skill_dir.join("references");
                if refs_dir.is_dir() {
                    for ref_entry in std::fs::read_dir(&refs_dir).expect("read references").flatten() {
                        let ref_path = ref_entry.path();
                        assert!(
                            ref_path.is_file(),
                            "references/ must be flat 1-level files only: {}",
                            ref_path.display()
                        );
                        let ref_name = ref_entry.file_name().to_string_lossy().to_string();
                        let ref_text = std::fs::read_to_string(&ref_path).expect("read ref");
                        assert!(
                            !ref_text.contains("references/"),
                            "2-level reference link forbidden inside {}",
                            ref_path.display()
                        );
                        let guard = crate::skill_guard::scan_skill(&ref_name, &ref_text);
                        assert_eq!(
                            guard["safe"],
                            json!(true),
                            "reference {} failed skill_guard: {guard}",
                            ref_path.display()
                        );
                        ref_count += 1;
                    }
                }
            }
        }
        assert_eq!(skill_count, 21, "expected 21 local Layer 2 domain skills");
        assert_eq!(ref_count, 18, "expected 18 flat 1-level reference playbooks");
    }

    #[test]
    fn get_any_skill_resolves_core_and_allows_custom_override() {
        let dir = std::env::temp_dir().join(format!(
            "zeto-core-skills-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");

        let all_before = list_all_skills_summary(&db);
        assert_eq!(all_before.len(), 14);
        assert!(get_any_skill(&db, "plugin-creator").is_some());
        assert!(get_any_skill(&db, "root-cause-patch").is_some());
        assert!(get_any_skill(&db, "skills/core/root-cause-patch").is_some());
        assert!(get_any_skill(&db, "root_cause_patch").is_some());
        assert!(get_any_skill(&db, "untrusted-artifact-safety").is_some());
        assert!(is_builtin_core_skill("local-git-ops"));
        assert!(is_builtin_core_skill("untrusted-artifact-safety"));
        assert!(!is_builtin_core_skill("nonexistent-skill"));

        save_custom_skill(
            &db,
            "root-cause-patch",
            "Custom team debugging override",
            "# Custom Debug\nRun team diagnostics first.",
            None,
        )
        .expect("save override");

        let all_after = list_all_skills_summary(&db);
        assert_eq!(all_after.len(), 14, "custom override should replace built-in entry");
        let resolved = get_any_skill(&db, "root-cause-patch").expect("resolved override");
        assert_eq!(resolved["description"], json!("Custom team debugging override"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn importing_local_skill_copies_flat_references_and_blocks_traversal() {
        let dir = std::env::temp_dir().join(format!(
            "zeto-ref-import-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let db = ZetoDb::open(Some(dir.clone())).expect("open temp db");
        let src_skill = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("local-skills")
            .join("media-and-audio")
            .join("video-pipeline-edit")
            .join("SKILL.md");

        let saved = crate::skills::save_skill_from_file(
            &db,
            &src_skill.to_string_lossy(),
            None,
            None,
            Some("media-and-audio"),
        )
        .expect("import local skill");
        assert_eq!(saved["name"], json!("video-pipeline-edit"));

        let loaded = get_any_skill(&db, "video-pipeline-edit").expect("load imported skill");
        let ref_ok = read_skill_reference(&loaded, "ffmpeg-recipes.md").expect("read flat ref");
        assert_eq!(ref_ok["ok"], json!(true));
        assert!(ref_ok["content"]
            .as_str()
            .unwrap_or("")
            .contains("yuv420p"));

        assert!(read_skill_reference(&loaded, "../SKILL.md").is_err());
        assert!(read_skill_reference(&loaded, "nested/foo.md").is_err());
        assert!(read_skill_reference(&loaded, "missing.md").is_err());

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn core_skills_index_is_compact_and_complete() {
        let idx = format_core_skills_index();
        assert!(idx.starts_with("[Core Skills]\n"));
        assert!(idx.len() < 2000, "Tier-1 index too large: {} chars", idx.len());
        assert!(!idx.to_lowercase().contains("episodic"));
        for spec in BUILTIN_CORE_SPECS {
            assert!(idx.contains(&format!("`{}`", spec.slug)), "missing {}", spec.slug);
        }
    }
}
