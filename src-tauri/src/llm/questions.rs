use super::QueuedQuestionReply;
use crate::db::now_time_label;
use serde_json::{json, Value};

fn normalize_question_option(raw: &Value, idx: usize) -> Option<Value> {
    let (raw_label, description, explicit_rec) = if let Some(s) = raw.as_str() {
        (s.trim().to_string(), String::new(), false)
    } else if let Some(obj) = raw.as_object() {
        let lbl = obj
            .get("label")
            .or_else(|| obj.get("text"))
            .or_else(|| obj.get("title"))
            .or_else(|| obj.get("value"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let desc = obj
            .get("description")
            .or_else(|| obj.get("detail"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let rec = obj
            .get("recommended")
            .or_else(|| obj.get("isRecommended"))
            .or_else(|| obj.get("is_recommended"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        (lbl, desc, rec)
    } else {
        return None;
    };
    if raw_label.is_empty() {
        return None;
    }
    let mut label = raw_label;
    let mut recommended = explicit_rec;
    for tag in ["(Recommended)", "(recommended)", "[Recommended]", "[recommended]"] {
        if let Some(stripped) = label.strip_prefix(tag) {
            label = stripped.trim().to_string();
            recommended = true;
        } else if let Some(stripped) = label.strip_suffix(tag) {
            label = stripped.trim().to_string();
            recommended = true;
        }
    }
    if label.is_empty() {
        return None;
    }
    let mut out = json!({
        "id": format!("opt-{}", idx + 1),
        "label": label,
        "recommended": recommended
    });
    if !description.is_empty() {
        if let Some(m) = out.as_object_mut() {
            m.insert("description".into(), json!(description));
        }
    }
    Some(out)
}

fn normalize_single_question(obj: &serde_json::Map<String, Value>, idx: usize) -> Option<Value> {
    let q_text = obj
        .get("question")
        .or_else(|| obj.get("prompt"))
        .or_else(|| obj.get("text"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if q_text.is_empty() {
        return None;
    }
    let id = obj
        .get("id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("q-{}", idx + 1));
    let context = obj
        .get("context")
        .or_else(|| obj.get("description"))
        .or_else(|| obj.get("hint"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let multi_select = obj
        .get("multi_select")
        .or_else(|| obj.get("multiSelect"))
        .or_else(|| obj.get("is_multi_select"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let options: Vec<Value> = obj
        .get("options")
        .or_else(|| obj.get("choices"))
        .or_else(|| obj.get("answers"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .enumerate()
                .filter_map(|(i, o)| normalize_question_option(o, i))
                .take(10)
                .collect()
        })
        .unwrap_or_default();
    let allow_custom = if options.is_empty() {
        true
    } else {
        obj.get("allow_custom")
            .or_else(|| obj.get("allowCustom"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    };
    let placeholder = obj
        .get("placeholder")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    let mut out = json!({
        "id": id,
        "question": q_text,
        "multiSelect": multi_select,
        "allowCustom": allow_custom,
        "options": options
    });
    if let Some(m) = out.as_object_mut() {
        if !context.is_empty() {
            m.insert("context".into(), json!(context));
        }
        if !placeholder.is_empty() {
            m.insert("placeholder".into(), json!(placeholder));
        }
    }
    Some(out)
}

pub(super) fn normalize_ask_user_args(chat_id: &str, question_id: &str, args: &Value) -> Value {
    let title = args
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let mut questions: Vec<Value> = Vec::new();
    if let Some(arr) = args.get("questions").and_then(|v| v.as_array()) {
        for (idx, item) in arr.iter().take(5).enumerate() {
            if let Some(obj) = item.as_object() {
                if let Some(norm) = normalize_single_question(obj, idx) {
                    questions.push(norm);
                }
            } else if let Some(s) = item.as_str() {
                let mut map = serde_json::Map::new();
                map.insert("question".into(), json!(s));
                if let Some(norm) = normalize_single_question(&map, idx) {
                    questions.push(norm);
                }
            }
        }
    }
    if questions.is_empty() {
        if let Some(obj) = args.as_object() {
            if let Some(norm) = normalize_single_question(obj, 0) {
                questions.push(norm);
            }
        }
    }
    if questions.is_empty() {
        questions.push(json!({
            "id": "q-1",
            "question": "Please share your input to continue.",
            "multiSelect": false,
            "allowCustom": true,
            "options": []
        }));
    }
    let kind = if args
        .get("kind")
        .or_else(|| args.get("type"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().eq_ignore_ascii_case("mid"))
        .unwrap_or(false)
    {
        "mid"
    } else {
        "final"
    };
    let mut out = json!({
        "id": question_id,
        "chatId": chat_id,
        "kind": kind,
        "status": "pending",
        "ephemeral": true,
        "questions": questions,
        "createdAt": now_time_label()
    });
    if !title.is_empty() {
        if let Some(m) = out.as_object_mut() {
            m.insert("title".into(), json!(title));
        }
    }
    out
}

pub(super) fn summarize_question_prompt(prompt: &Value) -> String {
    let mut lines: Vec<String> = Vec::new();
    if let Some(qs) = prompt.get("questions").and_then(|v| v.as_array()) {
        for q in qs {
            let text = q.get("question").and_then(|v| v.as_str()).unwrap_or("");
            if text.is_empty() {
                continue;
            }
            lines.push(format!("  - Q: {text}"));
            if let Some(opts) = q.get("options").and_then(|v| v.as_array()) {
                for o in opts {
                    let lbl = o.get("label").and_then(|v| v.as_str()).unwrap_or("");
                    let rec = o.get("recommended").and_then(|v| v.as_bool()).unwrap_or(false);
                    if !lbl.is_empty() {
                        if rec {
                            lines.push(format!("    * {lbl} (Recommended)"));
                        } else {
                            lines.push(format!("    * {lbl}"));
                        }
                    }
                }
            }
        }
    }
    lines.join("\n")
}

pub(super) fn summarize_user_answers(answers: &Value) -> String {
    let Some(arr) = answers.as_array() else {
        return String::new();
    };
    let mut parts: Vec<String> = Vec::new();
    for a in arr {
        let mut chosen: Vec<String> = a
            .get("selected")
            .and_then(|v| v.as_array())
            .map(|sel| {
                sel.iter()
                    .filter_map(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if let Some(custom) = a
            .get("customText")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            chosen.push(custom.to_string());
        }
        if !chosen.is_empty() {
            parts.push(chosen.join(", "));
        }
    }
    parts.join(" · ")
}

pub fn format_user_question_reply(prompt: &Value, status: &str, answers: &Value) -> String {
    let mut lines: Vec<String> = Vec::new();
    let qs = prompt
        .get("questions")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let ans_arr = answers.as_array().cloned().unwrap_or_default();
    for q in &qs {
        let qid = q.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let q_text = q.get("question").and_then(|v| v.as_str()).unwrap_or("").trim();
        if q_text.is_empty() {
            continue;
        }
        if status == "skipped" {
            lines.push(format!("Q: {q_text}\nA: (Skipped — proceed with your best default)"));
            continue;
        }
        let matching = ans_arr
            .iter()
            .find(|a| a.get("questionId").and_then(|v| v.as_str()) == Some(qid));
        let mut chosen: Vec<String> = matching
            .and_then(|a| a.get("selected"))
            .and_then(|v| v.as_array())
            .map(|sel| {
                sel.iter()
                    .filter_map(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if let Some(custom) = matching
            .and_then(|a| a.get("customText"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            chosen.push(custom.to_string());
        }
        let ans_text = if chosen.is_empty() {
            "(No answer provided)".to_string()
        } else {
            chosen.join(", ")
        };
        lines.push(format!("Q: {q_text}\nA: {ans_text}"));
    }
    if lines.is_empty() {
        let fallback = summarize_user_answers(answers);
        if fallback.is_empty() {
            "User skipped your question — proceed with your best default.".to_string()
        } else {
            format!("A: {fallback}")
        }
    } else {
        lines.join("\n\n")
    }
}

pub(super) fn combine_question_replies_preamble(replies: &[QueuedQuestionReply]) -> String {
    let body = replies
        .iter()
        .map(|r| r.formatted_block.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    format!(
        "[User Answered Your Question — Non-Disruptive Reply]\n\
         The user replied to the inline question you asked earlier while you were working:\n\n\
         {body}\n\n\
         Incorporate the user's answer into your ongoing work (do not repeat your earlier completed work unnecessarily) and continue."
    )
}

pub(super) fn emit_question_replies_resolved(
    tx: &tokio::sync::mpsc::UnboundedSender<(String, Value)>,
    executed_steps: &mut Vec<Value>,
    replies: &[QueuedQuestionReply],
) {
    for r in replies {
        let _ = tx.send((
            "question_resolved".to_string(),
            json!({
                "id": r.question_id,
                "status": r.status,
                "answers": r.answers
            }),
        ));
        let detail = if r.status == "skipped" {
            "Skipped — proceed with best default".to_string()
        } else if !r.summary.is_empty() {
            r.summary.clone()
        } else {
            r.formatted_block.clone()
        };
        let step = json!({
            "id": format!("step-{}", uuid::Uuid::new_v4().simple()),
            "kind": "tool",
            "label": "User answer delivered to agent",
            "detail": detail,
            "ephemeral": true,
            "duration": ""
        });
        let _ = tx.send(("step".to_string(), step.clone()));
        executed_steps.push(step);
    }
}

pub(super) fn inject_question_reply_into_gemini_parts(fn_response_parts: &mut [Value], preamble: &str) {
    if let Some(first) = fn_response_parts.first_mut() {
        if let Some(resp) = first
            .pointer_mut("/functionResponse/response")
            .and_then(|v| v.as_object_mut())
        {
            resp.insert("0_user_question_reply".to_string(), json!(preamble));
        }
    }
}

pub(super) fn inject_question_reply_into_anthropic_results(user_results: &mut [Value], preamble: &str) {
    if let Some(first) = user_results.first_mut() {
        if let Some(content) = first.get_mut("content") {
            if let Some(s) = content.as_str() {
                *content = json!(format!("{preamble}\n\n[Tool Result]\n{s}"));
            } else if let Some(arr) = content.as_array_mut() {
                arr.insert(
                    0,
                    json!({ "type": "text", "text": format!("{preamble}\n\n[Tool Result]") }),
                );
            }
        }
    }
}

pub(super) fn inject_question_reply_into_openai_tools(tool_msgs: &mut [Value], preamble: &str) {
    if let Some(first) = tool_msgs.first_mut() {
        if let Some(content) = first.get_mut("content") {
            let s = content.as_str().unwrap_or("");
            *content = json!(format!("{preamble}\n\n[Tool Result]\n{s}"));
        }
    }
}
