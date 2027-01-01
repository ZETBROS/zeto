use super::{
    BrowserInner, ConsoleLogEntry, NetworkLogEntry, MAX_RING_ENTRIES, VIEWPORT_HEIGHT,
    VIEWPORT_WIDTH,
};
use base64::Engine;
use serde_json::{json, Value};
use sha1_mini::sha1_base64;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::watch;

mod sha1_mini {
    use base64::Engine;
    pub fn sha1_base64(input: &[u8]) -> String {
        let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
        let mut msg = input.to_vec();
        let bit_len = (msg.len() as u64) * 8;
        msg.push(0x80);
        while (msg.len() % 64) != 56 {
            msg.push(0);
        }
        msg.extend_from_slice(&bit_len.to_be_bytes());
        for chunk in msg.chunks_exact(64) {
            let mut w = [0u32; 80];
            for i in 0..16 {
                w[i] = u32::from_be_bytes([
                    chunk[i * 4],
                    chunk[i * 4 + 1],
                    chunk[i * 4 + 2],
                    chunk[i * 4 + 3],
                ]);
            }
            for i in 16..80 {
                w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
            }
            let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
            for i in 0..80 {
                let (f, k) = match i {
                    0..=19 => ((b & c) | ((!b) & d), 0x5A827999),
                    20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                    40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                    _ => (b ^ c ^ d, 0xCA62C1D6),
                };
                let temp = a
                    .rotate_left(5)
                    .wrapping_add(f)
                    .wrapping_add(e)
                    .wrapping_add(k)
                    .wrapping_add(w[i]);
                e = d;
                d = c;
                c = b.rotate_left(30);
                b = a;
                a = temp;
            }
            h[0] = h[0].wrapping_add(a);
            h[1] = h[1].wrapping_add(b);
            h[2] = h[2].wrapping_add(c);
            h[3] = h[3].wrapping_add(d);
            h[4] = h[4].wrapping_add(e);
        }
        let mut digest = [0u8; 20];
        for (i, word) in h.iter().enumerate() {
            digest[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        base64::engine::general_purpose::STANDARD.encode(digest)
    }
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut buf);
    buf
}

pub(super) async fn run_cdp_monitor(
    inner: Arc<Mutex<BrowserInner>>,
    frame_tx: Arc<watch::Sender<u64>>,
    tab_key: String,
    tab_id: Option<String>,
    ws_url: String,
) -> Result<(), String> {
    let stream = ws_connect(&ws_url).await?;
    let (mut rd, mut wr) = stream.into_split();

    let init_cmds = [
        json!({ "id": 1, "method": "Page.enable", "params": {} }),
        json!({ "id": 2, "method": "Runtime.enable", "params": {} }),
        json!({ "id": 3, "method": "Log.enable", "params": {} }),
        json!({ "id": 4, "method": "Network.enable", "params": {} }),
        json!({
            "id": 5,
            "method": "Page.startScreencast",
            "params": {
                "format": "jpeg",
                "quality": 76,
                "maxWidth": VIEWPORT_WIDTH as i64,
                "maxHeight": VIEWPORT_HEIGHT as i64,
                "everyNthFrame": 1
            }
        }),
    ];
    for cmd in init_cmds {
        let s = cmd.to_string();
        ws_write_text(&mut wr, s.as_bytes()).await?;
    }

    {
        let mut g = inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref tid) = tab_id {
            if let Some(ts) = g.tabs.get_mut(tid) {
                ts.streaming = true;
            }
        } else {
            g.streaming = true;
        }
    }

    let mut pending_reqs: HashMap<String, (String, String, Option<String>)> = HashMap::new();
    let mut ack_id: u64 = 100;

    loop {
        {
            let g = inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.monitor_ws_urls.get(&tab_key).map(|s| s.as_str()) != Some(ws_url.as_str()) {
                break;
            }
        }

        let frame = match tokio::time::timeout(Duration::from_secs(30), ws_read_frame(&mut rd)).await
        {
            Ok(Ok(f)) => f,
            Ok(Err(e)) => return Err(e),
            Err(_) => continue,
        };
        let Some(text) = frame else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Some(method) = v.get("method").and_then(|m| m.as_str()) else {
            continue;
        };
        let params = v.get("params").cloned().unwrap_or_else(|| json!({}));

        match method {
            "Page.screencastFrame" => {
                if let Some(session_id) = params.get("sessionId").and_then(|s| s.as_i64()) {
                    ack_id = ack_id.wrapping_add(1);
                    let ack = json!({
                        "id": ack_id,
                        "method": "Page.screencastFrameAck",
                        "params": { "sessionId": session_id }
                    })
                    .to_string();
                    let _ = ws_write_text(&mut wr, ack.as_bytes()).await;
                }
                if let Some(b64) = params.get("data").and_then(|d| d.as_str()) {
                    if !b64.is_empty() {
                        let data_url = format!("data:image/jpeg;base64,{b64}");
                        let stamp = chrono::Local::now().format("%I:%M:%S %p").to_string();
                        let next_seq = {
                            let mut g = inner.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some(ref tid) = tab_id {
                                let entry = g.tabs.entry(tid.clone()).or_default();
                                entry.screenshot_data_url = Some(data_url);
                                entry.last_screenshot_at = Some(stamp);
                                entry.streaming = true;
                                entry.frame_seq = entry.frame_seq.wrapping_add(1);
                                entry.frame_seq
                            } else {
                                g.screenshot_data_url = Some(data_url);
                                g.last_screenshot_at = Some(stamp);
                                g.streaming = true;
                                g.frame_seq = g.frame_seq.wrapping_add(1);
                                g.frame_seq
                            }
                        };
                        let _ = frame_tx.send(next_seq);
                    }
                }
            }
            "Page.frameNavigated" => {
                if params.pointer("/frame/parentId").is_none() {
                    if let Some(url) = params.pointer("/frame/url").and_then(|u| u.as_str()) {
                        let mut g = inner.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(ref tid) = tab_id {
                            if let Some(ts) = g.tabs.get_mut(tid) {
                                ts.current_url = url.to_string();
                            }
                        } else {
                            g.current_url = url.to_string();
                        }
                    }
                }
            }
            "Runtime.consoleAPICalled" => {
                let level = params
                    .get("type")
                    .and_then(|t| t.as_str())
                    .unwrap_or("log")
                    .to_string();
                let args_text = params
                    .get("args")
                    .and_then(|a| a.as_array())
                    .map(|arr| {
                        arr.iter()
                            .map(|arg| {
                                arg.get("value")
                                    .map(|val| match val {
                                        Value::String(s) => s.clone(),
                                        other => other.to_string(),
                                    })
                                    .or_else(|| {
                                        arg.get("description")
                                            .and_then(|d| d.as_str())
                                            .map(|s| s.to_string())
                                    })
                                    .unwrap_or_default()
                            })
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default();
                let entry = ConsoleLogEntry {
                    id: uuid::Uuid::new_v4().simple().to_string()[..8].to_string(),
                    level,
                    text: args_text.chars().take(600).collect(),
                    location: None,
                    timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
                };
                let mut g = inner.lock().unwrap_or_else(|e| e.into_inner());
                let ring = if let Some(ref tid) = tab_id {
                    &mut g.tabs.entry(tid.clone()).or_default().console_logs
                } else {
                    &mut g.default_console_logs
                };
                if ring.len() >= MAX_RING_ENTRIES {
                    ring.pop_front();
                }
                ring.push_back(entry);
            }
            "Log.entryAdded" => {
                if let Some(ent) = params.get("entry") {
                    let level = ent
                        .get("level")
                        .and_then(|v| v.as_str())
                        .unwrap_or("info")
                        .to_string();
                    let text = ent
                        .get("text")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .chars()
                        .take(600)
                        .collect();
                    let location = ent
                        .get("url")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    let entry = ConsoleLogEntry {
                        id: uuid::Uuid::new_v4().simple().to_string()[..8].to_string(),
                        level,
                        text,
                        location,
                        timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
                    };
                    let mut g = inner.lock().unwrap_or_else(|e| e.into_inner());
                    let ring = if let Some(ref tid) = tab_id {
                        &mut g.tabs.entry(tid.clone()).or_default().console_logs
                    } else {
                        &mut g.default_console_logs
                    };
                    if ring.len() >= MAX_RING_ENTRIES {
                        ring.pop_front();
                    }
                    ring.push_back(entry);
                }
            }
            "Network.requestWillBeSent" => {
                if let Some(req_id) = params.get("requestId").and_then(|v| v.as_str()) {
                    let method_s = params
                        .pointer("/request/method")
                        .and_then(|v| v.as_str())
                        .unwrap_or("GET")
                        .to_string();
                    let url_s = params
                        .pointer("/request/url")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let rtype = params
                        .get("type")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    if pending_reqs.len() > 500 {
                        pending_reqs.clear();
                    }
                    pending_reqs.insert(req_id.to_string(), (method_s, url_s, rtype));
                }
            }
            "Network.responseReceived" => {
                let req_id = params
                    .get("requestId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let (method_s, url_s, rtype) = pending_reqs.remove(&req_id).unwrap_or_else(|| {
                    (
                        "GET".to_string(),
                        params
                            .pointer("/response/url")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        params
                            .get("type")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string()),
                    )
                });
                let status = params
                    .pointer("/response/status")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as u16);
                let status_text = params
                    .pointer("/response/statusText")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let content_type = params
                    .pointer("/response/mimeType")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let entry = NetworkLogEntry {
                    id: if req_id.is_empty() {
                        uuid::Uuid::new_v4().simple().to_string()[..8].to_string()
                    } else {
                        req_id
                    },
                    method: method_s,
                    url: url_s,
                    status,
                    status_text,
                    ok: status.map(|s| (200..400).contains(&s)),
                    resource_type: rtype,
                    content_type,
                    failed: false,
                    failure_text: None,
                    timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
                };
                let mut g = inner.lock().unwrap_or_else(|e| e.into_inner());
                let ring = if let Some(ref tid) = tab_id {
                    &mut g.tabs.entry(tid.clone()).or_default().network_logs
                } else {
                    &mut g.default_network_logs
                };
                if ring.len() >= MAX_RING_ENTRIES {
                    ring.pop_front();
                }
                ring.push_back(entry);
            }
            "Network.loadingFailed" => {
                let req_id = params
                    .get("requestId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let (method_s, url_s, rtype) = pending_reqs
                    .remove(&req_id)
                    .unwrap_or_else(|| ("GET".to_string(), String::new(), None));
                let err_txt = params
                    .get("errorText")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let entry = NetworkLogEntry {
                    id: if req_id.is_empty() {
                        uuid::Uuid::new_v4().simple().to_string()[..8].to_string()
                    } else {
                        req_id
                    },
                    method: method_s,
                    url: url_s,
                    status: None,
                    status_text: None,
                    ok: Some(false),
                    resource_type: rtype,
                    content_type: None,
                    failed: true,
                    failure_text: err_txt,
                    timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
                };
                let mut g = inner.lock().unwrap_or_else(|e| e.into_inner());
                let ring = if let Some(ref tid) = tab_id {
                    &mut g.tabs.entry(tid.clone()).or_default().network_logs
                } else {
                    &mut g.default_network_logs
                };
                if ring.len() >= MAX_RING_ENTRIES {
                    ring.pop_front();
                }
                ring.push_back(entry);
            }
            _ => {}
        }
    }
    Ok(())
}

pub(super) async fn cdp_eval(ws_url: &str, expression: &str) -> Result<String, String> {
    let res = cdp_call(
        ws_url,
        "Runtime.evaluate",
        json!({ "expression": expression, "returnByValue": true, "awaitPromise": true }),
    )
    .await?;
    if let Some(val) = res.pointer("/result/value").and_then(|v| v.as_str()) {
        return Ok(val.to_string());
    }
    Ok(res
        .pointer("/result/value")
        .cloned()
        .unwrap_or(Value::Null)
        .to_string())
}

async fn ws_connect(ws_url: &str) -> Result<TcpStream, String> {
    let stripped = ws_url
        .strip_prefix("ws://")
        .ok_or_else(|| format!("Invalid CDP ws URL: {ws_url}"))?;
    let (host_port, path) = match stripped.find('/') {
        Some(idx) => (&stripped[..idx], &stripped[idx..]),
        None => (stripped, "/"),
    };

    let mut stream = TcpStream::connect(host_port)
        .await
        .map_err(|e| format!("CDP TCP connect failed: {e}"))?;

    let key_bytes = random_bytes::<16>();
    let ws_key = base64::engine::general_purpose::STANDARD.encode(key_bytes);
    let expected_accept =
        sha1_base64(format!("{ws_key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes());

    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {ws_key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|e| e.to_string())?;

    let mut hdr_buf = Vec::new();
    let mut b = [0u8; 1];
    while !hdr_buf.ends_with(b"\r\n\r\n") && hdr_buf.len() < 4096 {
        stream.read_exact(&mut b).await.map_err(|e| e.to_string())?;
        hdr_buf.push(b[0]);
    }
    let hdr_str = String::from_utf8_lossy(&hdr_buf);
    if !hdr_str.contains("101") || !hdr_str.contains(&expected_accept) {
        return Err("CDP WebSocket handshake rejected".to_string());
    }
    Ok(stream)
}

pub(super) async fn cdp_call(ws_url: &str, method: &str, params: Value) -> Result<Value, String> {
    let mut stream = ws_connect(ws_url).await?;
    let payload = json!({ "id": 1, "method": method, "params": params }).to_string();
    ws_write_text(&mut stream, payload.as_bytes()).await?;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let frame = tokio::time::timeout_at(deadline, ws_read_frame(&mut stream))
            .await
            .map_err(|_| "CDP call timed out".to_string())??;
        let Some(text) = frame else {
            continue;
        };
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            if v.get("id").and_then(|x| x.as_u64()) == Some(1) {
                if let Some(err) = v.get("error") {
                    return Err(format!("CDP error: {err}"));
                }
                return Ok(v.get("result").cloned().unwrap_or_else(|| json!({})));
            }
        }
    }
}

async fn ws_write_text<W: AsyncWrite + Unpin>(stream: &mut W, data: &[u8]) -> Result<(), String> {
    let mut frame = Vec::with_capacity(data.len() + 14);
    frame.push(0x81);
    let len = data.len();
    if len < 126 {
        frame.push(0x80 | (len as u8));
    } else if len <= 65535 {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(len as u64).to_be_bytes());
    }
    let mask = random_bytes::<4>();
    frame.extend_from_slice(&mask);
    for (i, byte) in data.iter().enumerate() {
        frame.push(byte ^ mask[i % 4]);
    }
    stream.write_all(&frame).await.map_err(|e| e.to_string())
}

async fn ws_read_frame<R: AsyncRead + Unpin>(stream: &mut R) -> Result<Option<String>, String> {
    let mut assembled = Vec::new();
    let mut collecting_text = false;
    loop {
        let mut h = [0u8; 2];
        stream.read_exact(&mut h).await.map_err(|e| e.to_string())?;
        let fin = (h[0] & 0x80) != 0;
        let opcode = h[0] & 0x0F;
        let masked = (h[1] & 0x80) != 0;
        let mut len = (h[1] & 0x7F) as u64;
        if len == 126 {
            let mut ext = [0u8; 2];
            stream
                .read_exact(&mut ext)
                .await
                .map_err(|e| e.to_string())?;
            len = u16::from_be_bytes(ext) as u64;
        } else if len == 127 {
            let mut ext = [0u8; 8];
            stream
                .read_exact(&mut ext)
                .await
                .map_err(|e| e.to_string())?;
            len = u64::from_be_bytes(ext);
        }
        if len > 32 * 1024 * 1024 {
            return Err("CDP WebSocket frame exceeded 32MB limit".to_string());
        }
        let mut mask = [0u8; 4];
        if masked {
            stream
                .read_exact(&mut mask)
                .await
                .map_err(|e| e.to_string())?;
        }
        let mut payload = vec![0u8; len as usize];
        if len > 0 {
            stream
                .read_exact(&mut payload)
                .await
                .map_err(|e| e.to_string())?;
        }
        if masked {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= mask[i % 4];
            }
        }
        match opcode {
            0x8 => return Err("CDP socket closed".to_string()),
            0x9 | 0xA => {
                if !collecting_text {
                    return Ok(None);
                }
            }
            0x1 => {
                if fin {
                    return Ok(Some(String::from_utf8_lossy(&payload).to_string()));
                }
                collecting_text = true;
                assembled.extend_from_slice(&payload);
            }
            0x0 => {
                if collecting_text {
                    assembled.extend_from_slice(&payload);
                    if fin {
                        return Ok(Some(String::from_utf8_lossy(&assembled).to_string()));
                    }
                } else if fin {
                    return Ok(None);
                }
            }
            _ => {
                if !collecting_text {
                    return Ok(None);
                }
            }
        }
    }
}
