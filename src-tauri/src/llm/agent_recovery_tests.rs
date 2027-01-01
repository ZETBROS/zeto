//! Mock-server tests for what happens when a long turn goes wrong: a late failure,
//! a context overflow, an error inside a 200 reply, and output-limit handling.

use super::super::turn_recovery::keep_partial_work;
use super::*;

fn sse(events: &[Value]) -> Reply {
    let body: String = events.iter().map(|e| format!("data: {e}\n\n")).collect();
    Reply::Status(200, Vec::new(), body)
}

/// A rejection that is never retried and has no special handling.
fn forbidden() -> Reply {
    Reply::Status(403, Vec::new(), "access revoked".into())
}

fn read_call(kind: &str, streaming: bool, path: &str) -> Reply {
    tool_reply(kind, streaming, "read_file", json!({ "path": path }))
}

#[tokio::test]
async fn a_late_failure_keeps_the_work_on_every_provider() {
    for kind in KINDS {
        let h = Harness::new();
        h.write("notes.txt", "hello");
        let script: Script = Arc::new(move |i, _| match i {
            0 => read_call(kind, true, "notes.txt"),
            _ => forbidden(),
        });
        let (url, requests) = serve(script, true).await;
        let mut main = Main::new(kind, &url);
        main.fallback = Some((json!({ "provider": kind, "endpoint": url.clone(), "apiKey": "k" }), "other".into()));
        let mut turn = main.run(&h).await;
        assert_eq!(requests.lock().unwrap().len(), 2, "{kind}: no fallback after real work");
        let error = turn.result.clone().unwrap_err();
        let note = keep_partial_work(&mut turn.reply, &turn.steps, error).unwrap();
        assert!(note.contains("The turn stopped early") && note.contains("HTTP 403"), "{kind}: {note}");
        assert!(note.contains("Completed before the error (1 tool step(s)") && note.contains("notes.txt"), "{kind}: {note}");
        assert!(turn.has_step("Read "), "{kind}");
    }
}

#[tokio::test]
async fn a_failure_before_any_work_stays_a_plain_error_and_uses_the_fallback() {
    for kind in KINDS {
        let h = Harness::new();
        let (url, _) = serve(Arc::new(|_, _| forbidden()), true).await;
        let mut turn = Main::new(kind, &url).run(&h).await;
        let error = turn.result.clone().unwrap_err();
        assert_eq!(keep_partial_work(&mut turn.reply, &turn.steps, error.clone()), Err(error));
        assert!(turn.reply.is_empty(), "{kind}");

        let (backup, backup_log) = serve(Arc::new(move |_, _| Reply::Ok(text_reply(kind, true, "saved"))), true).await;
        let mut main = Main::new(kind, &url);
        main.fallback = Some((json!({ "provider": kind, "endpoint": backup, "apiKey": "k" }), "backup".into()));
        let turn = main.run(&h).await;
        assert_eq!(turn.result.as_deref(), Ok("backup"), "{kind}");
        assert_eq!(backup_log.lock().unwrap().len(), 1, "{kind}");
    }
}

#[tokio::test]
async fn a_sub_agent_keeps_its_work_when_a_late_request_fails() {
    for kind in KINDS {
        let h = Harness::new();
        h.write("notes.txt", "hello");
        let script: Script = Arc::new(move |i, _| match i {
            0 => read_call(kind, false, "notes.txt"),
            _ => forbidden(),
        });
        let (url, _) = serve(script, false).await;
        let sa = run_sub(&h, kind, &url).await;
        assert_eq!(sa.status, "error", "{kind}");
        let error = sa.error.clone().unwrap_or_default();
        assert!(error.contains("403") && error.contains("notes.txt"), "{kind}: {error}");
        assert!(has_label(&sa.steps, "Read ") && has_label(&sa.steps, "work so far is kept"), "{kind}");
    }
}

/// Reads three large files, then rejects any request still carrying the first one in
/// full (or, with `always`, every later request) as too long for the context window.
fn overflowing_model(kind: &'static str, streaming: bool, always: bool) -> Script {
    Arc::new(move |i, body| {
        let text = body.to_string();
        if i < 3 {
            read_call(kind, streaming, &format!("big{i}.txt"))
        } else if always || text.contains(&"file0 ".repeat(200)) {
            Reply::Status(400, Vec::new(), "maximum context length exceeded".into())
        } else {
            Reply::Ok(text_reply(kind, streaming, "fits now"))
        }
    })
}

fn big_files(h: &Harness) {
    for i in 0..3 {
        h.write(&format!("big{i}.txt"), &format!("file{i} ").repeat(1_500));
    }
}

#[tokio::test]
async fn context_overflow_trims_older_output_and_retries() {
    for kind in KINDS {
        let h = Harness::new();
        big_files(&h);
        let (url, requests) = serve(overflowing_model(kind, true, false), true).await;
        let turn = Main::new(kind, &url).run(&h).await;
        assert!(turn.reply.contains("fits now"), "{kind}: {:?}", turn.result);
        assert!(turn.has_step("trimmed older tool output"), "{kind}");
        let last = requests.lock().unwrap().last().unwrap().to_string();
        assert!(last.contains(&"file2 ".repeat(200)), "{kind}: the latest round is whole");

        let (url, _) = serve(overflowing_model(kind, false, false), false).await;
        let sa = run_sub(&h, kind, &url).await;
        assert_eq!(sa.reply, "fits now", "{kind}: {:?}", sa.error);
        assert!(has_label(&sa.steps, "trimmed older tool output"), "{kind}");
    }
}

#[tokio::test]
async fn a_second_overflow_ends_the_turn_and_keeps_the_work() {
    for kind in KINDS {
        let h = Harness::new();
        big_files(&h);
        let (url, _) = serve(overflowing_model(kind, true, true), true).await;
        let mut turn = Main::new(kind, &url).run(&h).await;
        let error = turn.result.clone().unwrap_err();
        assert!(error.contains("context limit exceeded"), "{kind}: {error}");
        assert_eq!(turn.steps.iter().filter(|s| s["label"].as_str().is_some_and(|l| l.contains("trimmed"))).count(), 1);
        let note = keep_partial_work(&mut turn.reply, &turn.steps, error).unwrap();
        assert!(note.contains("3 tool step(s)"), "{kind}: {note}");

        let (url, _) = serve(overflowing_model(kind, false, true), false).await;
        let sa = run_sub(&h, kind, &url).await;
        assert_eq!(sa.status, "error", "{kind}");
        assert!(sa.error.unwrap().contains("3 tool step(s)"), "{kind}");
    }
}

/// An error object as each provider style puts it inside a 200 reply.
fn in_stream_error(kind: &str, code: u16, name: &str) -> Value {
    match kind {
        "anthropic" => json!({ "type": "error", "error": { "type": name, "message": name } }),
        "gemini" => json!({ "error": { "code": code, "message": name, "status": name } }),
        _ => json!({ "error": { "type": name, "message": name } }),
    }
}

/// An event that carries no output.
fn preamble(kind: &str) -> Value {
    match kind {
        "anthropic" => json!({ "type": "message_start", "message": {} }),
        "gemini" => json!({ "candidates": [{}] }),
        _ => json!({ "choices": [{ "delta": { "role": "assistant" } }] }),
    }
}

#[tokio::test]
async fn errors_and_breaks_before_any_content_are_retried() {
    for kind in KINDS {
        for broken in [false, true] {
            let h = Harness::new();
            let script: Script = Arc::new(move |i, _| match (i, broken) {
                (0, false) => sse(&[preamble(kind), in_stream_error(kind, 529, "overloaded_error")]),
                (0, true) => Reply::Broken(preamble(kind)),
                _ => Reply::Ok(text_reply(kind, true, "recovered")),
            });
            let (url, requests) = serve(script, true).await;
            let turn = Main::new(kind, &url).run(&h).await;
            assert_eq!(turn.reply, "recovered", "{kind} {broken}: {:?}", turn.result);
            assert!(turn.has_step("retrying"), "{kind} {broken}");
            assert_eq!(requests.lock().unwrap().len(), 2, "{kind} {broken}");
        }

        let h = Harness::new();
        let script: Script = Arc::new(move |i, _| match i {
            0 => Reply::Status(200, Vec::new(), in_stream_error(kind, 529, "overloaded_error").to_string()),
            _ => Reply::Ok(text_reply(kind, false, "recovered")),
        });
        let (url, _) = serve(script, false).await;
        let sa = run_sub(&h, kind, &url).await;
        assert_eq!(sa.reply, "recovered", "{kind}: {:?}", sa.error);
    }
}

#[tokio::test]
async fn an_error_after_content_is_not_retried_and_keeps_the_text() {
    for kind in KINDS {
        let h = Harness::new();
        let script: Script = Arc::new(move |_, _| {
            sse(&[text_reply(kind, true, "partial answer"), in_stream_error(kind, 529, "overloaded_error")])
        });
        let (url, requests) = serve(script, true).await;
        let mut turn = Main::new(kind, &url).run(&h).await;
        assert_eq!(requests.lock().unwrap().len(), 1, "{kind}");
        let error = turn.result.clone().unwrap_err();
        assert!(error.contains("overloaded_error"), "{kind}: {error}");
        keep_partial_work(&mut turn.reply, &turn.steps, error).unwrap();
        assert!(turn.reply.starts_with("partial answer\n\n**The turn stopped early:**"), "{kind}: {}", turn.reply);
    }
}

#[tokio::test]
async fn a_permanent_in_stream_error_is_never_an_empty_success() {
    for kind in KINDS {
        let h = Harness::new();
        let script: Script = Arc::new(move |_, _| sse(&[in_stream_error(kind, 401, "authentication_error")]));
        let (url, requests) = serve(script, true).await;
        let turn = Main::new(kind, &url).run(&h).await;
        assert!(turn.result.clone().unwrap_err().contains("authentication_error"), "{kind}");
        assert_eq!(requests.lock().unwrap().len(), 1, "{kind}");
    }
}

fn max_tokens_sent(requests: &Requests) -> Vec<u64> {
    requests.lock().unwrap().iter().filter_map(|b| b["max_tokens"].as_u64()).collect()
}

#[tokio::test]
async fn claude_requests_carry_the_limit_of_the_model() {
    let cases = [
        ("claude-sonnet-4-6-20260101", 64_000, 16_000),
        ("us.anthropic.claude-opus-5-6-v1:0", 64_000, 16_000),
        ("claude-haiku-4-5-20251001", 64_000, 16_000),
        ("claude-sonnet-4-5-20250929", 4_096, 4_096),
        ("kimi-k2", 4_096, 4_096),
    ];
    for (model, streaming, whole) in cases {
        let h = Harness::new();
        let (url, requests) = serve(Arc::new(|_, _| Reply::Ok(text_reply("anthropic", true, "ok"))), true).await;
        let mut main = Main::new("anthropic", &url);
        main.model = model;
        main.run(&h).await;
        let mut main = Main::new("anthropic", &url);
        (main.model, main.voice) = (model, true);
        main.run(&h).await;
        assert_eq!(max_tokens_sent(&requests), [streaming, 4_096], "{model}");

        let (url, requests) = serve(Arc::new(|_, _| Reply::Ok(text_reply("anthropic", false, "ok"))), false).await;
        run_sub_model(&h, "anthropic", &url, model).await;
        h.llm.anthropic_reply(&url, "k", model, "s", &[json!({ "role": "user", "content": "hi" })]).await.unwrap();
        assert_eq!(max_tokens_sent(&requests), [whole, whole], "{model}");
    }
}

/// Rejects any `max_tokens` above 32000, after one tool round's worth of asking.
fn limited_model(streaming: bool) -> Script {
    Arc::new(move |_, body| {
        let asked = body["max_tokens"].as_u64().unwrap_or(0);
        if asked > 32_000 || (!streaming && asked > 8_000) {
            let limit = if streaming { 32_000 } else { 8_000 };
            let message = format!("max_tokens: {asked} > {limit}, which is the maximum allowed number of output tokens");
            let body = json!({ "type": "error", "error": { "type": "invalid_request_error", "message": message }, "request_id": "req_45821" });
            Reply::Status(400, Vec::new(), body.to_string())
        } else if body["messages"].as_array().is_some_and(|m| m.len() == 1) {
            read_call("anthropic", streaming, "missing.txt")
        } else {
            Reply::Ok(text_reply("anthropic", streaming, "ok"))
        }
    })
}

#[tokio::test]
async fn a_rejected_limit_is_lowered_resent_and_remembered() {
    let model = "claude-opus-4-6";
    let h = Harness::new();
    let (url, requests) = serve(limited_model(true), true).await;
    let mut main = Main::new("anthropic", &url);
    main.model = model;
    let turn = main.run(&h).await;
    assert_eq!(turn.reply, "ok", "{:?}", turn.result);
    assert_eq!(max_tokens_sent(&requests), [64_000, 32_000, 32_000]);

    let (url, requests) = serve(limited_model(false), false).await;
    let sa = run_sub_model(&h, "anthropic", &url, model).await;
    assert_eq!(sa.reply, "ok", "{:?}", sa.error);
    assert_eq!(max_tokens_sent(&requests), [16_000, 8_000, 8_000]);

    let (url, requests) = serve(limited_model(false), false).await;
    let msgs = [json!({ "role": "user", "content": "hi" }), json!({ "role": "user", "content": "again" })];
    assert_eq!(h.llm.anthropic_reply(&url, "k", model, "s", &msgs).await.as_deref(), Ok("ok"));
    assert_eq!(max_tokens_sent(&requests), [16_000, 8_000]);
}

/// A reply that hit the output limit while writing the arguments of `name`.
fn cut_call(kind: &str, streaming: bool, name: &str, partial: &str) -> Reply {
    let call = json!({ "id": "c1", "index": 0, "type": "function", "function": { "name": name, "arguments": partial } });
    let block = json!({ "type": "tool_use", "id": "c1", "name": name });
    // Gemini and non-streamed Claude deliver an object, missing whatever did not fit.
    let object = json!({ "path": "out.txt", "content": "half of the f" });
    Reply::Ok(match (kind, streaming) {
        ("gemini", _) => json!({ "candidates": [{ "content": { "parts": [{ "functionCall": { "name": name, "args": object } }] }, "finishReason": "MAX_TOKENS" }] }),
        ("anthropic", false) => json!({ "content": [{ "type": "tool_use", "id": "c1", "name": name, "input": object }], "stop_reason": "max_tokens" }),
        ("anthropic", true) => {
            return sse(&[
                json!({ "type": "content_block_start", "content_block": block }),
                json!({ "type": "content_block_delta", "delta": { "partial_json": partial } }),
                json!({ "type": "message_delta", "delta": { "stop_reason": "max_tokens" } }),
            ]);
        }
        (_, true) => json!({ "choices": [{ "delta": { "tool_calls": [call] }, "finish_reason": "length" }] }),
        (_, false) => json!({ "choices": [{ "message": { "role": "assistant", "content": null, "tool_calls": [call] }, "finish_reason": "length" }] }),
    })
}

fn writes_too_much(kind: &'static str, streaming: bool) -> Script {
    Arc::new(move |i, _| match i {
        0 => cut_call(kind, streaming, "write_file", "{\"path\":\"out.txt\",\"content\":\"half of the f"),
        _ => Reply::Ok(text_reply(kind, streaming, "done")),
    })
}

/// Every tool call in an OpenAI-style history must still hold valid JSON.
fn assert_arguments_are_json(request: &Value) {
    for msg in request["messages"].as_array().into_iter().flatten() {
        for call in msg["tool_calls"].as_array().into_iter().flatten() {
            let args = call["function"]["arguments"].as_str().unwrap();
            assert!(serde_json::from_str::<Value>(args).is_ok(), "{args}");
        }
    }
}

#[tokio::test]
async fn a_cut_off_tool_call_is_not_run() {
    for kind in KINDS {
        let h = Harness::new();
        let (url, requests) = serve(writes_too_much(kind, true), true).await;
        let turn = Main::new(kind, &url).run(&h).await;
        assert_eq!(turn.reply, "done", "{kind}: {:?}", turn.result);
        assert!(turn.has_step("Tool call not run: write_file"), "{kind}");
        assert!(!h.ws.join("out.txt").exists(), "{kind}");
        let second = requests.lock().unwrap()[1].clone();
        assert!(second.to_string().contains("cut off by the output limit"), "{kind}");
        assert_arguments_are_json(&second);

        let (url, requests) = serve(writes_too_much(kind, false), false).await;
        let sa = run_sub(&h, kind, &url).await;
        assert_eq!(sa.reply, "done", "{kind}: {:?}", sa.error);
        assert!(has_label(&sa.steps, "Tool call not run: write_file"), "{kind}");
        assert!(!h.ws.join("out.txt").exists(), "{kind}");
        let second = requests.lock().unwrap()[1].clone();
        assert!(second.to_string().contains("cut off by the output limit"), "{kind}");
        assert_arguments_are_json(&second);
    }
}

#[tokio::test]
async fn a_tool_without_arguments_still_runs() {
    for kind in ["openai", "anthropic"] {
        let h = Harness::new();
        let script: Script = Arc::new(move |i, _| match (i, kind) {
            (0, "openai") => sse(&[json!({ "choices": [{ "delta": { "tool_calls": [{ "id": "c1", "index": 0, "function": { "name": "list_agents", "arguments": "" } }] }, "finish_reason": "tool_calls" }] })]),
            (0, _) => sse(&[json!({ "type": "content_block_start", "content_block": { "type": "tool_use", "id": "c1", "name": "list_agents" } })]),
            _ => Reply::Ok(text_reply(kind, true, "done")),
        });
        let (url, requests) = serve(script, true).await;
        let turn = Main::new(kind, &url).run(&h).await;
        assert_eq!(turn.reply, "done", "{kind}: {:?}", turn.result);
        assert!(!turn.has_step("Tool call not run"), "{kind}");
        let second = requests.lock().unwrap()[1].clone();
        assert!(!second.to_string().contains("was not run"), "{kind}");
        assert_arguments_are_json(&second);
    }
}

fn cut_text(kind: &str, streaming: bool) -> Value {
    let mut reply = text_reply(kind, streaming, "half an ans");
    match (kind, streaming) {
        ("gemini", _) => reply["candidates"][0]["finishReason"] = json!("MAX_TOKENS"),
        ("anthropic", true) => {}
        ("anthropic", false) => reply["stop_reason"] = json!("max_tokens"),
        _ => reply["choices"][0]["finish_reason"] = json!("length"),
    }
    reply
}

#[tokio::test]
async fn a_cut_off_answer_says_so() {
    for kind in KINDS {
        let h = Harness::new();
        let script: Script = Arc::new(move |_, _| {
            if kind == "anthropic" {
                sse(&[cut_text(kind, true), json!({ "type": "message_delta", "delta": { "stop_reason": "max_tokens" } })])
            } else {
                Reply::Ok(cut_text(kind, true))
            }
        });
        let (url, _) = serve(script, true).await;
        let turn = Main::new(kind, &url).run(&h).await;
        assert!(turn.reply.starts_with("half an ans\n\n*[Cut off:"), "{kind}: {}", turn.reply);

        let (url, _) = serve(Arc::new(move |_, _| Reply::Ok(cut_text(kind, false))), false).await;
        let sa = run_sub(&h, kind, &url).await;
        assert!(sa.reply.contains("half an ans\n\n*[Cut off:"), "{kind}: {}", sa.reply);
    }
}

#[tokio::test]
async fn a_thinking_block_first_does_not_hide_the_answer() {
    let h = Harness::new();
    let thinking = json!({ "type": "thinking", "thinking": "", "signature": "s" });
    let both = json!({ "content": [thinking.clone(), { "type": "text", "text": "the answer" }] });
    let only = json!({ "content": [thinking], "stop_reason": "max_tokens" });
    let script: Script = Arc::new(move |i, _| Reply::Ok(if i == 0 { both.clone() } else { only.clone() }));
    let (url, _) = serve(script, false).await;
    let msgs = [json!({ "role": "user", "content": "hi" })];
    let ask = || h.llm.anthropic_reply(&url, "k", "claude-opus-5-6", "s", &msgs);
    assert_eq!(ask().await.as_deref(), Ok("the answer"));
    assert!(ask().await.is_err_and(|e| e.contains("no text") && e.contains("max_tokens")));
}
