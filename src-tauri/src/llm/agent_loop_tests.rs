//! End-to-end tests of the provider loops against a local mock HTTP server:
//! tool-round limits, the runaway guard, retries, Stop / emergency pause,
//! fallback order, and project instructions. No real provider is ever called.

use super::project_instructions::ProjectInstructions;
use super::retry::RetryPolicy;
use super::round_policy::{main_turn_rounds, EMPTY_CLOSING_REPLY, TEST_EMERGENCY_PAUSE};
use super::turn_stream_providers::{StreamTurnParams, StreamTurnState};
use super::*;
use axum::body::{Body, Bytes};
use axum::http::StatusCode;
use axum::response::Response;
use std::path::PathBuf;

const KINDS: [&str; 3] = ["openai", "anthropic", "gemini"];

enum Reply {
    Ok(Value),
    Status(u16, Vec<(&'static str, String)>, String),
    /// Streams one SSE event, then drops the connection.
    Broken(Value),
}

type Requests = Arc<Mutex<Vec<Value>>>;
type Script = Arc<dyn Fn(usize, &Value) -> Reply + Send + Sync>;

async fn serve(script: Script, streaming: bool) -> (String, Requests) {
    let requests: Requests = Arc::default();
    let seen = requests.clone();
    let app = axum::Router::new().fallback(move |body: Bytes| {
        let (seen, script) = (seen.clone(), script.clone());
        async move {
            let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let index = {
                let mut log = seen.lock().unwrap();
                log.push(body.clone());
                log.len() - 1
            };
            match script(index, &body) {
                Reply::Ok(event) => {
                    let text = if streaming { format!("data: {event}\n\n") } else { event.to_string() };
                    Response::new(Body::from(text))
                }
                Reply::Status(status, headers, text) => {
                    let mut builder = Response::builder().status(StatusCode::from_u16(status).unwrap());
                    for (name, value) in headers {
                        builder = builder.header(name, value);
                    }
                    builder.body(Body::from(text)).unwrap()
                }
                Reply::Broken(event) => {
                    let chunks = futures_util::stream::unfold(0, move |n| {
                        let event = event.clone();
                        async move {
                            match n {
                                0 => Some((Ok(Bytes::from(format!("data: {event}\n\n"))), 1)),
                                1 => {
                                    tokio::time::sleep(Duration::from_millis(100)).await;
                                    Some((Err(std::io::Error::other("dropped")), 2))
                                }
                                _ => None,
                            }
                        }
                    });
                    Response::new(Body::from_stream(chunks))
                }
            }
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, requests)
}

/// A provider reply holding plain text, shaped for `kind`.
fn text_reply(kind: &str, streaming: bool, text: &str) -> Value {
    match (kind, streaming) {
        ("gemini", _) => json!({ "candidates": [{ "content": { "parts": [{ "text": text }] } }] }),
        ("anthropic", true) => json!({ "type": "content_block_delta", "delta": { "text": text } }),
        ("anthropic", false) => json!({ "content": [{ "type": "text", "text": text }] }),
        (_, true) => json!({ "choices": [{ "delta": { "content": text } }] }),
        (_, false) => json!({ "choices": [{ "message": { "role": "assistant", "content": text } }] }),
    }
}

/// A provider reply asking for one tool call. Anthropic's streamed form needs two
/// events, so it is returned as a pre-joined SSE payload by `Reply::Status`.
fn tool_reply(kind: &str, streaming: bool, name: &str, args: Value) -> Reply {
    let id = format!("call_{}", uuid::Uuid::new_v4().simple());
    let call = json!({ "id": id, "index": 0, "type": "function", "function": { "name": name, "arguments": args.to_string() } });
    Reply::Ok(match (kind, streaming) {
        ("gemini", _) => json!({ "candidates": [{ "content": { "parts": [{ "functionCall": { "name": name, "args": args } }] } }] }),
        ("anthropic", false) => json!({ "content": [{ "type": "tool_use", "id": id, "name": name, "input": args }] }),
        ("anthropic", true) => {
            let start = json!({ "type": "content_block_start", "content_block": { "type": "tool_use", "id": id, "name": name } });
            let delta = json!({ "type": "content_block_delta", "delta": { "partial_json": args.to_string() } });
            return Reply::Status(200, Vec::new(), format!("data: {start}\n\ndata: {delta}\n\n"));
        }
        (_, true) => json!({ "choices": [{ "delta": { "tool_calls": [call] } }] }),
        (_, false) => json!({ "choices": [{ "message": { "role": "assistant", "content": null, "tool_calls": [call] } }] }),
    })
}

fn offers_tools(body: &Value) -> bool {
    body.get("tools").is_some() && body.pointer("/tool_choice/type").and_then(Value::as_str) != Some("none")
}

/// Keeps calling `read_file` (a new path each time) until tools are withdrawn.
fn busy_model(kind: &'static str, streaming: bool) -> Script {
    Arc::new(move |i, body| {
        if offers_tools(body) {
            tool_reply(kind, streaming, "read_file", json!({ "path": format!("f{i}.txt") }))
        } else {
            Reply::Ok(text_reply(kind, streaming, "final answer"))
        }
    })
}

struct Harness {
    llm: LlmService,
    dir: PathBuf,
    ws: PathBuf,
}

impl Harness {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("zeto-loop-{}", uuid::Uuid::new_v4().simple()));
        let ws = dir.join("ws");
        std::fs::create_dir_all(ws.join("src")).unwrap();
        let db = ZetoDb::open(Some(dir.join("data"))).unwrap();
        let browser = BrowserService::new(&dir.join("data"), &dir.join("data").join("artifacts"));
        let mut llm = LlmService::new(db, browser, tokio::sync::broadcast::channel(16).0);
        llm.retry_policy = RetryPolicy { base_delay_ms: 5, max_delay_ms: 20, ..RetryPolicy::default() };
        Self { llm, dir, ws }
    }

    fn write(&self, rel: &str, body: &str) {
        std::fs::write(self.ws.join(rel), body).unwrap();
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        TEST_EMERGENCY_PAUSE.with(|p| p.set(false));
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

struct Turn {
    result: Result<String, String>,
    reply: String,
    steps: Vec<Value>,
}

impl Turn {
    fn has_step(&self, needle: &str) -> bool {
        has_label(&self.steps, needle)
    }
}

fn has_label(steps: &[Value], needle: &str) -> bool {
    steps.iter().any(|s| s["label"].as_str().is_some_and(|l| l.contains(needle)))
}

struct Main<'a> {
    kind: &'static str,
    url: &'a str,
    max_rounds: usize,
    fallback: Option<(Value, String)>,
    model: &'a str,
    voice: bool,
}

impl<'a> Main<'a> {
    fn new(kind: &'static str, url: &'a str) -> Self {
        Self { kind, url, max_rounds: 8, fallback: None, model: "mock-model", voice: false }
    }

    async fn run(self, h: &Harness) -> Turn {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let turn = self.run_with(h, tx).await;
        drop(rx);
        turn
    }

    async fn run_with(self, h: &Harness, tx: tokio::sync::mpsc::UnboundedSender<(String, Value)>) -> Turn {
        let instructions = ProjectInstructions::new(h.ws.to_str(), "sandbox", None);
        let params = StreamTurnParams {
            chat_id: "chat-test",
            groupie_id: None,
            reasoning_effort: None,
            workspace_path: h.ws.to_str(),
            permission_level: "sandbox",
            tx: &tx,
            active_model: self.model,
            kind: self.kind,
            endpoint: self.url,
            api_key: "test-key",
            browser_enabled: false,
            computer_enabled: false,
            is_assistant: false,
            voice_call: self.voice,
            allow_memory: false,
            allow_episodic: false,
            include_sub_agents: false,
            full_system: "system",
            attached_images: &[],
            max_rounds: self.max_rounds,
            instructions: &instructions,
        };
        let (mut steps, mut reply, mut thinking) = (Vec::new(), String::new(), String::new());
        let mut title = TitleStreamFilter::new(false);
        let (mut first, mut think_tok, mut ans_tok) = (None, None, None);
        let mut state = StreamTurnState {
            executed_steps: &mut steps,
            full_reply: &mut reply,
            full_thinking: &mut thinking,
            title_filter: &mut title,
            first_answer_at: &mut first,
            api_think_tokens: &mut think_tok,
            api_answer_tokens: &mut ans_tok,
        };
        let msgs = vec![json!({ "role": "user", "content": "hi" })];
        let fallback = self.fallback;
        let result = h.llm.stream_with_fallback(&params, msgs, &mut state, || fallback).await.map_err(|(_, e)| e);
        Turn { result, reply, steps }
    }
}

/// Runs a sub-agent to completion and returns its final record.
async fn run_sub(h: &Harness, kind: &str, url: &str) -> SubAgentRecord {
    run_sub_model(h, kind, url, "mock-model").await
}

async fn run_sub_model(h: &Harness, kind: &str, url: &str, model: &str) -> SubAgentRecord {
    h.llm.begin_active_turn_with_config("chat-test", "hi", 4, 450_000, "balanced", Vec::new());
    let record = SubAgentRecord::from_json(&json!({ "id": "a1", "status": "running" })).unwrap();
    h.llm.active_turns.lock().unwrap().get_mut("chat-test").unwrap().sub_agents.push(record);
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    h.llm
        .run_sub_agent_loop(
            "chat-test", None, "a1", "Helper", None,
            json!({ "provider": kind, "endpoint": url, "apiKey": "test-key" }),
            model, "", "sub system", "do it", true, h.ws.to_str(), "sandbox", "mock-model", tx,
        )
        .await;
    let map = h.llm.active_turns.lock().unwrap();
    map["chat-test"].sub_agents[0].clone()
}

fn assert_closing_round(requests: &Requests, rounds: usize) {
    let log = requests.lock().unwrap();
    assert_eq!(log.len(), rounds);
    assert!(log[..rounds - 1].iter().all(offers_tools));
    assert!(!offers_tools(&log[rounds - 1]));
    let limit = format!("tool-round limit ({rounds})");
    assert!(log[rounds - 1].to_string().contains(&limit), "model is told why");
    assert!(!log[rounds - 2].to_string().contains(&limit));
}

#[tokio::test]
async fn main_turns_stop_at_the_clamped_limit_with_a_closing_round() {
    for kind in KINDS {
        for (setting, expected) in [(1, 4), (6, 6)] {
            let h = Harness::new();
            let (url, requests) = serve(busy_model(kind, true), true).await;
            let mut main = Main::new(kind, &url);
            main.max_rounds = main_turn_rounds(&json!({ "maxToolRounds": setting }), false);
            let turn = main.run(&h).await;
            assert!(turn.result.is_ok(), "{kind}: {:?}", turn.result);
            assert!(turn.reply.contains("final answer"), "{kind}: {}", turn.reply);
            assert!(turn.has_step("Reached the tool-round limit"), "{kind}");
            assert_closing_round(&requests, expected);
        }
    }
}

#[tokio::test]
async fn sub_agents_stop_at_the_clamped_limit_with_a_closing_round() {
    for kind in KINDS {
        for (setting, expected) in [(1, 4), (6, 6)] {
            let h = Harness::new();
            let patch = json!({ "maxSubAgentToolRounds": setting });
            h.llm.db.patch_ui_settings(patch.as_object().unwrap()).unwrap();
            let (url, requests) = serve(busy_model(kind, false), false).await;
            let sa = run_sub(&h, kind, &url).await;
            assert_eq!(sa.status, "done", "{kind}: {:?}", sa.error);
            assert!(sa.reply.contains("final answer"), "{kind}: {}", sa.reply);
            assert!(has_label(&sa.steps, "Reached the tool-round limit"), "{kind}");
            assert_closing_round(&requests, expected);
        }
    }
}

#[tokio::test]
async fn closing_round_never_runs_tools_even_if_asked() {
    let h = Harness::new();
    let script: Script = Arc::new(|i, _| tool_reply("openai", true, "read_file", json!({ "path": format!("f{i}.txt") })));
    let (url, requests) = serve(script, true).await;
    let mut main = Main::new("openai", &url);
    main.max_rounds = 4;
    let turn = main.run(&h).await;
    assert_eq!(requests.lock().unwrap().len(), 4);
    assert_eq!(turn.steps.iter().filter(|s| s["label"].as_str().unwrap().starts_with("Read ")).count(), 3);
    assert_eq!(turn.reply, EMPTY_CLOSING_REPLY);
}

#[tokio::test]
async fn runaway_guard_nudges_then_closes_a_repeating_loop() {
    for kind in KINDS {
        let h = Harness::new();
        h.write("same.txt", "unchanged");
        let script: Script = Arc::new(move |_, body| {
            if offers_tools(body) {
                tool_reply(kind, true, "read_file", json!({ "path": "same.txt" }))
            } else {
                Reply::Ok(text_reply(kind, true, "blocked, stopping"))
            }
        });
        let (url, requests) = serve(script, true).await;
        let mut main = Main::new(kind, &url);
        main.max_rounds = 30;
        let turn = main.run(&h).await;
        let log = requests.lock().unwrap();
        assert_eq!(log.len(), 6, "{kind}");
        assert!(log[3].to_string().contains("identical results 3 rounds"), "{kind}");
        assert!(!offers_tools(&log[5]));
        assert!(turn.has_step("nudged the model") && turn.has_step("repeating tool loop"), "{kind}");
        assert!(turn.reply.contains("blocked, stopping"), "{kind}");
    }
}

#[tokio::test]
async fn runaway_guard_ignores_polling() {
    let h = Harness::new();
    let script: Script = Arc::new(|_, body| {
        if offers_tools(body) {
            tool_reply("openai", true, "get_background_run", json!({ "id": "run-1" }))
        } else {
            Reply::Ok(text_reply("openai", true, "done"))
        }
    });
    let (url, requests) = serve(script, true).await;
    let mut main = Main::new("openai", &url);
    main.max_rounds = 12;
    let turn = main.run(&h).await;
    assert_eq!(requests.lock().unwrap().len(), 12);
    assert!(!turn.has_step("repeating tool loop") && !turn.has_step("nudged"));
}

fn rate_limited_once(kind: &'static str, streaming: bool, retry_after: &'static str) -> Script {
    Arc::new(move |i, _| {
        if i == 0 {
            Reply::Status(429, vec![("retry-after", retry_after.into())], "slow down".into())
        } else {
            Reply::Ok(text_reply(kind, streaming, "recovered"))
        }
    })
}

#[tokio::test]
async fn rate_limits_are_retried_for_every_provider_style() {
    for kind in KINDS {
        let h = Harness::new();
        let (url, requests) = serve(rate_limited_once(kind, true, "0"), true).await;
        let turn = Main::new(kind, &url).run(&h).await;
        assert!(turn.reply.contains("recovered"), "{kind}: {:?}", turn.result);
        assert!(turn.has_step("Rate limited, retrying in 0s (2/4)"), "{kind}");
        assert_eq!(requests.lock().unwrap().len(), 2);

        let (url, requests) = serve(rate_limited_once(kind, false, "0"), false).await;
        let sa = run_sub(&h, kind, &url).await;
        assert_eq!(sa.reply, "recovered", "{kind}: {:?}", sa.error);
        assert!(has_label(&sa.steps, "Rate limited"), "{kind}");
        assert_eq!(requests.lock().unwrap().len(), 2);
    }
}

#[tokio::test]
async fn retry_after_is_honoured_or_fails_fast() {
    let h = Harness::new();
    let (url, _) = serve(rate_limited_once("openai", true, "1"), true).await;
    let started = Instant::now();
    let turn = Main::new("openai", &url).run(&h).await;
    assert!(started.elapsed() >= Duration::from_secs(1));
    assert!(turn.has_step("retrying in 1s"));

    let (url, requests) = serve(rate_limited_once("openai", true, "120"), true).await;
    let turn = Main::new("openai", &url).run(&h).await;
    let err = turn.result.unwrap_err();
    assert!(err.contains("asked to wait 120s") && err.contains("60s retry limit"), "{err}");
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn attempts_are_capped_and_permanent_errors_are_not_retried() {
    let cases: [(u16, &str, usize); 7] = [
        (503, "unavailable", 4),
        (401, "bad key", 1),
        (400, "bad request", 1),
        (404, "no such model", 1),
        (500, "maximum context length exceeded", 1),
        (429, "{\"error\":{\"code\":\"insufficient_quota\",\"message\":\"no credit\"}}", 1),
        (402, "payment required", 1),
    ];
    for kind in KINDS {
        for (status, body, expected) in cases {
            // Gemini has its own two-step fallback for any 400 (thinking config).
            let expected = if kind == "gemini" && status == 400 { 3 } else { expected };
            let h = Harness::new();
            let script: Script = Arc::new(move |_, _| Reply::Status(status, Vec::new(), body.into()));
            let (url, requests) = serve(script, true).await;
            let turn = Main::new(kind, &url).run(&h).await;
            assert!(turn.result.is_err(), "{kind} {status}");
            assert_eq!(requests.lock().unwrap().len(), expected, "{kind} {status}");
        }
    }
}

#[tokio::test]
async fn nothing_is_retried_after_tokens_were_streamed() {
    for kind in KINDS {
        let h = Harness::new();
        let script: Script = Arc::new(move |_, _| Reply::Broken(text_reply(kind, true, "partial")));
        let (url, requests) = serve(script, true).await;
        let mut main = Main::new(kind, &url);
        main.fallback = Some((json!({ "provider": kind, "endpoint": url.clone(), "apiKey": "k" }), "other".into()));
        let turn = main.run(&h).await;
        assert!(turn.result.is_err(), "{kind}");
        assert_eq!(turn.reply, "partial", "{kind}");
        assert_eq!(requests.lock().unwrap().len(), 1, "{kind}");
    }
}

#[tokio::test]
async fn retries_run_before_the_fallback_model() {
    let h = Harness::new();
    let down: Script = Arc::new(|_, _| Reply::Status(503, Vec::new(), "down".into()));
    let (primary, primary_log) = serve(down, true).await;
    let ok: Script = Arc::new(|_, _| Reply::Ok(text_reply("anthropic", true, "from fallback")));
    let (backup, backup_log) = serve(ok, true).await;
    let mut main = Main::new("openai", &primary);
    main.fallback = Some((json!({ "provider": "anthropic", "endpoint": backup, "apiKey": "k" }), "backup-model".into()));
    let turn = main.run(&h).await;
    assert_eq!(turn.result.as_deref(), Ok("backup-model"));
    assert_eq!(primary_log.lock().unwrap().len(), 4);
    assert_eq!(backup_log.lock().unwrap().len(), 1);
    let labels: Vec<&str> = turn.steps.iter().filter_map(|s| s["label"].as_str()).collect();
    assert_eq!(labels.len(), 4, "{labels:?}");
    assert!(labels[2].contains("(4/4)") && labels[3].contains("fallback model"), "{labels:?}");
}

#[derive(Clone, Copy)]
enum Cancel {
    Stop,
    Pause,
}

#[tokio::test]
async fn stop_and_emergency_pause_cancel_a_backoff_wait() {
    for cancel in [Cancel::Stop, Cancel::Pause] {
        let h = Harness::new();
        let (url, requests) = serve(rate_limited_once("openai", true, "30"), true).await;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut main = Main::new("openai", &url);
        main.fallback = Some((json!({ "provider": "openai", "endpoint": url.clone(), "apiKey": "k" }), "other".into()));
        let started = Instant::now();
        let (turn, _) = tokio::join!(main.run_with(&h, tx), async {
            while let Some((event, _)) = rx.recv().await {
                if event == "step" {
                    break;
                }
            }
            match cancel {
                Cancel::Stop => rx.close(),
                Cancel::Pause => TEST_EMERGENCY_PAUSE.with(|p| p.set(true)),
            }
        });
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(turn.result.is_ok(), "{:?}", turn.result);
        assert_eq!(requests.lock().unwrap().len(), 1, "no retry and no fallback");
        assert!(turn.has_step("Stopped before finishing") || turn.has_step("Emergency pause"));
    }
}

#[tokio::test]
async fn stopping_a_sub_agent_cancels_its_backoff_wait() {
    let h = Harness::new();
    let (url, requests) = serve(rate_limited_once("openai", false, "30"), false).await;
    let started = Instant::now();
    let (_, _) = tokio::join!(run_sub(&h, "openai", &url), async {
        while requests.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        h.llm.active_turns.lock().unwrap().get_mut("chat-test").unwrap().sub_agents[0].status = "stopped".into();
    });
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn pause_and_stop_block_further_tools() {
    for kind in KINDS {
        // Pause arrives while the model is answering: its tool calls must not run.
        let h = Harness::new();
        let script: Script = Arc::new(move |_, _| {
            TEST_EMERGENCY_PAUSE.with(|p| p.set(true));
            tool_reply(kind, true, "read_file", json!({ "path": "a.txt" }))
        });
        let (url, requests) = serve(script, true).await;
        let turn = Main::new(kind, &url).run(&h).await;
        assert_eq!(requests.lock().unwrap().len(), 1, "{kind}");
        assert!(turn.has_step("Emergency pause") && !turn.has_step("Read "), "{kind}");
        assert!(turn.reply.contains("Emergency pause"), "{kind}");
        TEST_EMERGENCY_PAUSE.with(|p| p.set(false));

        // Stop (the event channel is gone): the same, without any tool.
        let (url, requests) = serve(busy_model(kind, true), true).await;
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        drop(rx);
        let turn = Main::new(kind, &url).run_with(&h, tx).await;
        assert_eq!(requests.lock().unwrap().len(), 1, "{kind}");
        assert!(!turn.has_step("Read "), "{kind}");

        // A paused sub-agent does not even call the provider.
        TEST_EMERGENCY_PAUSE.with(|p| p.set(true));
        let (url, requests) = serve(busy_model(kind, false), false).await;
        let sa = run_sub(&h, kind, &url).await;
        assert!(requests.lock().unwrap().is_empty(), "{kind}");
        assert!(sa.reply.contains("Emergency pause"), "{kind}");
        TEST_EMERGENCY_PAUSE.with(|p| p.set(false));
    }
}

/// Reads `src/a.rs` twice, then answers.
fn reads_nested(kind: &'static str, streaming: bool) -> Script {
    Arc::new(move |i, _| match i {
        0 | 1 => tool_reply(kind, streaming, "read_file", json!({ "path": "src/a.rs", "start_line": i + 1 })),
        _ => Reply::Ok(text_reply(kind, streaming, "done")),
    })
}

#[tokio::test]
async fn nested_instructions_arrive_once_after_a_tool_touches_the_folder() {
    for kind in KINDS {
        let h = Harness::new();
        h.write("AGENTS.md", "ROOT-RULE");
        h.write("src/AGENTS.md", "NESTED-RULE");
        h.write("src/a.rs", "fn a() {}\nfn b() {}");

        let (url, requests) = serve(reads_nested(kind, true), true).await;
        Main::new(kind, &url).run(&h).await;
        {
            let log = requests.lock().unwrap();
            assert_eq!(log.len(), 3, "{kind}");
            assert!(!log[0].to_string().contains("NESTED-RULE"), "{kind}");
            assert_eq!(log[1].to_string().matches("NESTED-RULE").count(), 1, "{kind}");
            assert_eq!(log[2].to_string().matches("NESTED-RULE").count(), 1, "{kind}");
        }

        let (url, requests) = serve(reads_nested(kind, false), false).await;
        let sa = run_sub(&h, kind, &url).await;
        assert_eq!(sa.status, "done", "{kind}: {:?}", sa.error);
        let log = requests.lock().unwrap();
        let first = log[0].to_string();
        assert!(first.contains("ROOT-RULE") && !first.contains("NESTED-RULE"), "{kind}");
        assert_eq!(log[2].to_string().matches("NESTED-RULE").count(), 1, "{kind}");
        assert_eq!(log[2].to_string().matches("ROOT-RULE").count(), 1, "{kind}");
    }
}

#[path = "agent_recovery_tests.rs"]
mod recovery;
