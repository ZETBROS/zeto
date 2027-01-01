use crate::db::{now_iso, now_time_label, ZetoDb};
use crate::llm::LlmService;
use crate::{skill_memory, skills};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::Duration;
use tokio::sync::broadcast;

const SETTINGS_KV: &str = "learn_mode_settings";
const STATE_KV: &str = "learn_mode_state";
const REVIEWS_KV: &str = "learn_mode_reviews";

static LAST_ACTIVITY_MS: AtomicI64 = AtomicI64::new(0);
static LEARN_RUNNING: AtomicBool = AtomicBool::new(false);

pub fn record_activity() {
    LAST_ACTIVITY_MS.store(chrono::Utc::now().timestamp_millis(), Ordering::Relaxed);
}

pub fn idle_duration_secs() -> u64 {
    let last = LAST_ACTIVITY_MS.load(Ordering::Relaxed);
    if last <= 0 {
        return 0;
    }
    let now = chrono::Utc::now().timestamp_millis();
    ((now - last).max(0) / 1000) as u64
}

pub fn get_settings(db: &ZetoDb) -> Value {
    let stored = db.get_kv(SETTINGS_KV).ok().flatten();
    let obj = stored.as_ref().and_then(|v| v.as_object());
    json!({
        "enabled": obj.and_then(|o| o.get("enabled")).and_then(|v| v.as_bool()).unwrap_or(false),
        "idleMinutes": obj.and_then(|o| o.get("idleMinutes")).and_then(|v| v.as_u64()).unwrap_or(10).clamp(1, 240),
        "minMessages": obj.and_then(|o| o.get("minMessages")).and_then(|v| v.as_u64()).unwrap_or(4).clamp(2, 100),
    })
}

pub fn save_settings(db: &ZetoDb, patch: &Value) -> Result<Value, String> {
    let cur = get_settings(db);
    let enabled = patch
        .get("enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or_else(|| cur["enabled"].as_bool().unwrap_or(false));
    let idle_minutes = patch
        .get("idleMinutes")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| cur["idleMinutes"].as_u64().unwrap_or(10))
        .clamp(1, 240);
    let min_messages = patch
        .get("minMessages")
        .and_then(|v| v.as_u64())
        .unwrap_or_else(|| cur["minMessages"].as_u64().unwrap_or(4))
        .clamp(2, 100);
    let next = json!({
        "enabled": enabled,
        "idleMinutes": idle_minutes,
        "minMessages": min_messages,
    });
    db.set_kv(SETTINGS_KV, &next)?;
    Ok(next)
}

fn load_state(db: &ZetoDb) -> Value {
    db.get_kv(STATE_KV)
        .ok()
        .flatten()
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({ "lastRunAt": Value::Null, "reflectedCounts": {} }))
}

fn save_state(db: &ZetoDb, state: &Value) {
    let _ = db.set_kv(STATE_KV, state);
}

pub fn list_reviews(db: &ZetoDb) -> Vec<Value> {
    db.get_kv(REVIEWS_KV)
        .ok()
        .flatten()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

fn save_reviews(db: &ZetoDb, reviews: &[Value]) -> Result<(), String> {
    db.set_kv(REVIEWS_KV, &json!(reviews))
}

pub fn get_overview(db: &ZetoDb) -> Value {
    let settings = get_settings(db);
    let state = load_state(db);
    let reviews = list_reviews(db);
    let pending_review_count = reviews
        .iter()
        .filter(|r| r.get("status").and_then(|v| v.as_str()) == Some("pending_review"))
        .count();
    json!({
        "ok": true,
        "settings": settings,
        "state": {
            "running": LEARN_RUNNING.load(Ordering::Relaxed),
            "idleSecs": idle_duration_secs(),
            "lastRunAt": state.get("lastRunAt").cloned().unwrap_or(Value::Null),
            "pendingReviewCount": pending_review_count,
        },
        "reviews": reviews,
    })
}

fn slugify(raw: &str) -> String {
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
        "learned_workflow".to_string()
    } else {
        clean.chars().take(48).collect()
    }
}

fn extract_json_obj(raw: &str) -> Option<Value> {
    let t = raw.trim();
    if let Ok(v) = serde_json::from_str::<Value>(t) {
        if v.is_object() {
            return Some(v);
        }
    }
    let start = t.find('{')?;
    let end = t.rfind('}')?;
    if end <= start {
        return None;
    }
    serde_json::from_str::<Value>(&t[start..=end]).ok().filter(|v| v.is_object())
}

fn notify_assistant_chat(
    db: &ZetoDb,
    events_tx: &broadcast::Sender<Value>,
    review: &Value,
) {
    let title = review["name"].as_str().unwrap_or("New skill");
    let target = review["skillPath"].as_str().unwrap_or("");
    let desc = review["description"].as_str().unwrap_or("");
    let msg_text = format!(
        "Learn Mode created a new skill while Zeto was idle: **{title}** (`{target}`).\n\
         - {desc}\n\
         - It's already available to all agents via `use_skill`. Open **Assistant Settings → Learn Mode** to review, edit, approve, or remove it."
    );
    if let Ok(mut asst) = db.get_assistant() {
        if let Some(obj) = asst.as_object_mut() {
            let mut msgs = obj
                .get("messages")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            msgs.push(json!({
                "id": format!("msg-learn-{}", uuid::Uuid::new_v4().simple()),
                "role": "head-agent",
                "text": msg_text,
                "timestamp": now_time_label(),
                "sentAt": crate::db::now_local_stamp(),
                "learnReviewId": review["id"],
            }));
            obj.insert("messages".into(), json!(msgs));
        }
        let _ = db.set_kv("assistant_profile", &asst);
    }
    let _ = events_tx.send(json!({
        "type": "learn_skill_created",
        "review": review,
    }));
}

/// Runs a single Learn Mode pass using the Main Assistant model to synthesize reusable
/// skills from idle chats and pending reflections. Saves into both `memory/skills/`
/// and Zeto's shared custom skills registry (usable by all agents), and queues a review item.
pub async fn run_learn_pass(
    db: &ZetoDb,
    llm: &LlmService,
    events_tx: &broadcast::Sender<Value>,
    force: bool,
) -> Result<Value, String> {
    if LEARN_RUNNING.swap(true, Ordering::SeqCst) {
        return Ok(json!({ "ok": true, "skipped": true, "reason": "Learn pass already running." }));
    }
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            LEARN_RUNNING.store(false, Ordering::SeqCst);
        }
    }
    let _guard = Guard;

    if !force && !llm.active_turns.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
        return Ok(json!({ "ok": true, "skipped": true, "reason": "Harness has active turns." }));
    }

    let settings = get_settings(db);
    let min_msgs = settings["minMessages"].as_u64().unwrap_or(4) as usize;
    let mut state = load_state(db);
    let mut reflected_map: HashMap<String, usize> = state
        .get("reflectedCounts")
        .and_then(|v| v.as_object())
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| v.as_u64().map(|n| (k.clone(), n as usize)))
                .collect()
        })
        .unwrap_or_default();

    let chats = db.list_chats().unwrap_or_default();
    let mut new_reflections = 0usize;
    let ma_model = db
        .get_assistant()
        .ok()
        .and_then(|a| a.get("modelId").and_then(|v| v.as_str()).map(ToString::to_string))
        .unwrap_or_default();

    for chat in chats.iter().take(12) {
        let cid = chat.get("id").and_then(|v| v.as_str()).unwrap_or("");
        if cid.is_empty() || cid == "head-assistant" || cid.starts_with("agent-") {
            continue;
        }
        let msgs = chat
            .get("messages")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        if msgs.len() < min_msgs {
            continue;
        }
        let prev_cnt = reflected_map.get(cid).copied().unwrap_or(0);
        if !force && msgs.len() <= prev_cnt {
            continue;
        }
        if force && msgs.len() == prev_cnt && new_reflections > 0 {
            continue;
        }
        let ws = chat.get("workspacePath").and_then(|v| v.as_str());
        let chat_model = chat
            .get("modelId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&ma_model);
        if llm.reflect_and_queue_pending(cid, chat_model, ws, &msgs).await.is_ok() {
            reflected_map.insert(cid.to_string(), msgs.len());
            new_reflections += 1;
        }
        if new_reflections >= 3 {
            break;
        }
    }

    let pending = skill_memory::list_pending(&db.data_dir).unwrap_or_default();
    if pending.is_empty() {
        if let Some(obj) = state.as_object_mut() {
            obj.insert("lastRunAt".into(), json!(now_iso()));
            obj.insert("reflectedCounts".into(), json!(reflected_map));
        }
        save_state(db, &state);
        return Ok(json!({
            "ok": true,
            "created": 0,
            "reflectedChats": new_reflections,
            "message": "No new lessons waiting to synthesize into a skill.",
        }));
    }

    let mut digest = String::new();
    let mut pending_files = Vec::new();
    for item in pending.iter().take(5) {
        let fname = item.get("file").and_then(|v| v.as_str()).unwrap_or("");
        if !fname.is_empty() {
            pending_files.push(fname.to_string());
        }
        let target = item.get("suggestedTarget").and_then(|v| v.as_str()).unwrap_or("");
        let body = item
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .chars()
            .take(1800)
            .collect::<String>();
        digest.push_str(&format!("### {fname} (suggested: {target})\n{body}\n\n"));
    }

    let prompt = format!(
        "You are Zeto's Main Assistant running in idle Learn Mode.\n\
         Review these pending chat reflection notes and decide whether they contain ONE clear, reusable, practical skill (workflow, fix pattern, stack convention, or user preference) worth saving for all agents.\n\
         Never include secrets, API keys, tokens, or personal credentials.\n\
         Return STRICT JSON ONLY:\n\
         {{\"create\":true,\"name\":\"Short Skill Name\",\"description\":\"1-line description of when agents should use it\",\"category\":\"lowercase_category\",\"skill\":\"specific_skill_slug\",\"keywords\":[\"kw1\",\"kw2\"],\"rules\":[\"crisp rule 1\",\"crisp rule 2\"],\"markdown\":\"# Short Skill Name\\n\\n## When to use\\n...\\n## Instructions\\n- ...\"}}\n\
         If the notes are just noise/trivial with no reusable skill, return {{\"create\":false}}.\n\n\
         [Pending Reflections]\n{digest}"
    );

    let synth_opt = if !ma_model.trim().is_empty() {
        llm.call_fast_ephemeral_model(
            &ma_model,
            "You synthesize concise, reusable Markdown skills from post-chat lessons. Reply with JSON only.",
            vec![json!({ "role": "user", "content": prompt })],
            1400,
        )
        .await
        .ok()
        .and_then(|(raw, _)| extract_json_obj(&raw))
    } else {
        None
    };

    let Some(synth) = synth_opt else {
        if let Some(obj) = state.as_object_mut() {
            obj.insert("lastRunAt".into(), json!(now_iso()));
            obj.insert("reflectedCounts".into(), json!(reflected_map));
        }
        save_state(db, &state);
        return Ok(json!({
            "ok": true,
            "created": 0,
            "reflectedChats": new_reflections,
            "pendingCount": pending.len(),
            "message": "Configure a Main Assistant model to synthesize learned skills automatically.",
        }));
    };

    if synth.get("create").and_then(|v| v.as_bool()) != Some(true) {
        if let Some(obj) = state.as_object_mut() {
            obj.insert("lastRunAt".into(), json!(now_iso()));
            obj.insert("reflectedCounts".into(), json!(reflected_map));
        }
        save_state(db, &state);
        return Ok(json!({
            "ok": true,
            "created": 0,
            "reflectedChats": new_reflections,
            "message": "Reviewed pending reflections — no new skill needed right now.",
        }));
    }

    let raw_name = synth.get("name").and_then(|v| v.as_str()).unwrap_or("Learned Skill").trim();
    let skill_name = skill_memory::redact_secrets(raw_name);
    let desc = skill_memory::redact_secrets(
        synth.get("description").and_then(|v| v.as_str()).unwrap_or("Learned workflow skill from recent chats.").trim(),
    );
    let cat = slugify(synth.get("category").and_then(|v| v.as_str()).unwrap_or("general"));
    let leaf = slugify(synth.get("skill").and_then(|v| v.as_str()).unwrap_or(&skill_name));
    let target_rel = format!("skills/{cat}/{leaf}/SKILL.md");
    let rules: Vec<String> = synth
        .get("rules")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(skill_memory::redact_secrets))
                .filter(|s| !s.trim().is_empty())
                .collect()
        })
        .unwrap_or_default();
    let keywords: Vec<String> = synth
        .get("keywords")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let md_raw = synth
        .get("markdown")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(skill_memory::redact_secrets)
        .unwrap_or_else(|| {
            let bullets = rules
                .iter()
                .map(|r| format!("- {r}"))
                .collect::<Vec<_>>()
                .join("\n");
            format!("# {skill_name}\n\n{desc}\n\n## Rules\n{bullets}\n")
        });

    // Single unified skill write: save directly into memory/skills/<cat>/<leaf>/SKILL.md
    // (updates INDEX.md automatically) and record rules in lessons.md + archive pending.
    let saved_skill = skills::save_hierarchical_skill(
        db,
        &cat,
        &leaf,
        &skill_name,
        &desc,
        &md_raw,
        Some("learn_mode"),
    )?;
    if !rules.is_empty() || !pending_files.is_empty() {
        let lessons_rel = format!("skills/{cat}/{leaf}/lessons.md");
        let _ = skill_memory::promote_or_merge(
            &db.data_dir,
            &lessons_rel,
            &rules,
            &keywords,
            &desc,
            pending_files.first().map(String::as_str),
            false,
            false,
        );
    }
    let custom_skill_id = saved_skill
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let review = json!({
        "id": format!("learn-{}", &uuid::Uuid::new_v4().simple().to_string()[..10]),
        "name": skill_name,
        "description": desc,
        "skillPath": target_rel,
        "customSkillId": custom_skill_id,
        "content": md_raw,
        "sourcePendingFiles": pending_files,
        "status": "pending_review",
        "createdAt": now_iso(),
    });
    let mut reviews = list_reviews(db);
    reviews.insert(0, review.clone());
    reviews.truncate(100);
    save_reviews(db, &reviews)?;

    if let Some(obj) = state.as_object_mut() {
        obj.insert("lastRunAt".into(), json!(now_iso()));
        obj.insert("reflectedCounts".into(), json!(reflected_map));
    }
    save_state(db, &state);
    notify_assistant_chat(db, events_tx, &review);

    Ok(json!({
        "ok": true,
        "created": 1,
        "reflectedChats": new_reflections,
        "review": review,
    }))
}

pub fn approve_review(db: &ZetoDb, review_id: &str, patch: &Value) -> Result<Value, String> {
    let mut reviews = list_reviews(db);
    let Some(pos) = reviews.iter().position(|r| r["id"].as_str() == Some(review_id)) else {
        return Err(format!("Learn review '{review_id}' not found."));
    };
    let mut item = reviews[pos].clone();
    let old_name = item["name"].as_str().unwrap_or("").to_string();
    let next_name = patch
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(skill_memory::redact_secrets)
        .unwrap_or(old_name);
    let next_desc = patch
        .get("description")
        .and_then(|v| v.as_str())
        .map(skill_memory::redact_secrets)
        .unwrap_or_else(|| item["description"].as_str().unwrap_or("").to_string());
    let next_content = patch
        .get("content")
        .and_then(|v| v.as_str())
        .map(skill_memory::redact_secrets)
        .unwrap_or_else(|| item["content"].as_str().unwrap_or("").to_string());
    let skill_path = item["skillPath"].as_str().unwrap_or("").to_string();

    let skill_id_old = item["customSkillId"].as_str().unwrap_or("").to_string();
    let (cat, leaf) = {
        let norm = skill_path
            .strip_prefix("skills/")
            .unwrap_or(&skill_path);
        let mut parts = norm.split('/').filter(|s| !s.is_empty());
        let c = parts.next().unwrap_or("custom").to_string();
        let l = parts.next().map(ToString::to_string).unwrap_or_else(|| slugify(&next_name));
        (c, l)
    };
    let updated_skill = skills::save_hierarchical_skill(
        db,
        &cat,
        &leaf,
        &next_name,
        &next_desc,
        &next_content,
        Some("learn_mode"),
    )?;
    if !skill_id_old.is_empty() && skill_id_old != updated_skill["id"].as_str().unwrap_or("") {
        let _ = skills::delete_custom_skill(db, &skill_id_old);
    }
    if let Some(obj) = item.as_object_mut() {
        obj.insert("name".into(), json!(next_name));
        obj.insert("description".into(), json!(next_desc));
        obj.insert("content".into(), json!(next_content));
        obj.insert("customSkillId".into(), updated_skill["id"].clone());
        obj.insert("status".into(), json!("approved"));
        obj.insert("reviewedAt".into(), json!(now_iso()));
    }
    reviews[pos] = item.clone();
    save_reviews(db, &reviews)?;
    Ok(json!({ "ok": true, "review": item, "skill": updated_skill }))
}

pub fn reject_review(db: &ZetoDb, review_id: &str) -> Result<Value, String> {
    let mut reviews = list_reviews(db);
    let Some(pos) = reviews.iter().position(|r| r["id"].as_str() == Some(review_id)) else {
        return Err(format!("Learn review '{review_id}' not found."));
    };
    let mut item = reviews[pos].clone();
    if let Some(skill_id) = item["customSkillId"].as_str().filter(|s| !s.is_empty()) {
        let _ = skills::delete_custom_skill(db, skill_id);
    } else if let Some(name) = item["name"].as_str().filter(|s| !s.is_empty()) {
        let _ = skills::delete_custom_skill(db, name);
    }
    if let Some(obj) = item.as_object_mut() {
        obj.insert("status".into(), json!("rejected"));
        obj.insert("reviewedAt".into(), json!(now_iso()));
    }
    reviews[pos] = item.clone();
    save_reviews(db, &reviews)?;
    Ok(json!({ "ok": true, "review": item }))
}

pub fn spawn_learn_mode_ticker(
    db: ZetoDb,
    llm: LlmService,
    events_tx: broadcast::Sender<Value>,
) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        loop {
            interval.tick().await;
            let settings = get_settings(&db);
            if settings["enabled"].as_bool() != Some(true) {
                continue;
            }
            let idle_req_secs = settings["idleMinutes"].as_u64().unwrap_or(10) * 60;
            if idle_duration_secs() < idle_req_secs {
                continue;
            }
            if !llm.active_turns.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
                continue;
            }
            let _ = run_learn_pass(&db, &llm, &events_tx, false).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_review_approve_reject_sync_custom_skills() {
        let dir = std::env::temp_dir().join(format!("zeto-learn-{}", uuid::Uuid::new_v4().simple()));
        let db = ZetoDb::open(Some(dir.clone())).unwrap();

        let s = save_settings(&db, &json!({ "enabled": true, "idleMinutes": 5, "minMessages": 3 })).unwrap();
        assert_eq!(s["enabled"], json!(true));
        assert_eq!(s["idleMinutes"], json!(5));
        assert_eq!(s["minMessages"], json!(3));

        let saved = skills::save_custom_skill(&db, "Build Debug", "Check logs", "# Build Debug\n", None).unwrap();
        let rev = json!({
            "id": "learn-test1",
            "name": "Build Debug",
            "description": "Check logs",
            "skillPath": "skills/rust/build_debug/SKILL.md",
            "customSkillId": saved["id"],
            "content": "# Build Debug\n",
            "status": "pending_review",
            "createdAt": now_iso(),
        });
        save_reviews(&db, &[rev]).unwrap();

        let app = approve_review(&db, "learn-test1", &json!({ "description": "Check cargo logs" })).unwrap();
        assert_eq!(app["review"]["status"], json!("approved"));
        assert_eq!(skills::list_custom_skills(&db).len(), 1);

        let rej = reject_review(&db, "learn-test1").unwrap();
        assert_eq!(rej["review"]["status"], json!("rejected"));
        assert_eq!(skills::list_custom_skills(&db).len(), 0);

        drop(db);
        let _ = std::fs::remove_dir_all(dir);
    }
}
