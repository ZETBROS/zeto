mod actions;
mod cdp;
mod discovery;
mod session;

use discovery::extract_port_from_url;
pub use discovery::{discover_installed_browsers, find_chromium_binary, open_external_browser};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;

#[cfg(windows)]
pub(super) const CREATE_NO_WINDOW: u32 = 0x08000000;

pub(super) const INTERNAL_CDP_PORT: u16 = 9229;
pub(super) const EXTERNAL_CDP_PORT: u16 = 9222;
pub(super) const VIEWPORT_WIDTH: f64 = 1280.0;
pub(super) const VIEWPORT_HEIGHT: f64 = 860.0;
pub(super) const MAX_RING_ENTRIES: usize = 200;

#[derive(Clone, Debug)]
pub struct AxRefEntry {
    pub ref_id: String,
    pub role: String,
    pub name: String,
    pub value: String,
    pub backend_dom_node_id: i64,
}

#[derive(Clone, Debug)]
pub(super) struct NetworkLogEntry {
    pub(super) id: String,
    pub(super) method: String,
    pub(super) url: String,
    pub(super) status: Option<u16>,
    pub(super) status_text: Option<String>,
    pub(super) ok: Option<bool>,
    pub(super) resource_type: Option<String>,
    pub(super) content_type: Option<String>,
    pub(super) failed: bool,
    pub(super) failure_text: Option<String>,
    pub(super) timestamp: String,
}

impl NetworkLogEntry {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "method": self.method,
            "url": self.url,
            "status": self.status,
            "statusText": self.status_text,
            "ok": self.ok,
            "resourceType": self.resource_type,
            "contentType": self.content_type,
            "failed": self.failed,
            "failureText": self.failure_text,
            "timestamp": self.timestamp
        })
    }
}

#[derive(Clone, Debug)]
pub(super) struct ConsoleLogEntry {
    pub(super) id: String,
    pub(super) level: String,
    pub(super) text: String,
    pub(super) location: Option<String>,
    pub(super) timestamp: String,
}

impl ConsoleLogEntry {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "level": self.level,
            "text": self.text,
            "location": self.location,
            "timestamp": self.timestamp
        })
    }
}

#[derive(Default, Clone)]
pub(super) struct TabState {
    pub(super) target_id: String,
    pub(super) ws_url: String,
    pub(super) current_url: String,
    pub(super) title: String,
    pub(super) screenshot_data_url: Option<String>,
    pub(super) last_screenshot_at: Option<String>,
    pub(super) frame_seq: u64,
    pub(super) streaming: bool,
    pub(super) ax_refs: HashMap<String, AxRefEntry>,
    pub(super) network_logs: VecDeque<NetworkLogEntry>,
    pub(super) console_logs: VecDeque<ConsoleLogEntry>,
}

pub(super) struct BrowserInner {
    pub(super) child: Option<Child>,
    pub(super) headless: bool,
    pub(super) agent_control: bool,
    pub(super) mode: String,
    pub(super) cdp_port: u16,
    pub(super) cdp_url: Option<String>,
    pub(super) preferred_url: Option<String>,
    pub(super) current_url: String,
    pub(super) title: String,
    pub(super) screenshot_data_url: Option<String>,
    pub(super) last_screenshot_at: Option<String>,
    pub(super) frame_seq: u64,
    pub(super) streaming: bool,
    pub(super) last_error: Option<String>,
    pub(super) browser_name: String,
    pub(super) executable_path: String,
    pub(super) tabs: HashMap<String, TabState>,
    pub(super) default_ax_refs: HashMap<String, AxRefEntry>,
    pub(super) default_network_logs: VecDeque<NetworkLogEntry>,
    pub(super) default_console_logs: VecDeque<ConsoleLogEntry>,
    pub(super) monitor_ws_urls: HashMap<String, String>,
}

impl Default for BrowserInner {
    fn default() -> Self {
        Self {
            child: None,
            headless: true,
            agent_control: true,
            mode: "internal".to_string(),
            cdp_port: INTERNAL_CDP_PORT,
            cdp_url: None,
            preferred_url: None,
            current_url: String::new(),
            title: String::new(),
            screenshot_data_url: None,
            last_screenshot_at: None,
            frame_seq: 0,
            streaming: false,
            last_error: None,
            browser_name: "Edge/Chrome".to_string(),
            executable_path: String::new(),
            tabs: HashMap::new(),
            default_ax_refs: HashMap::new(),
            default_network_logs: VecDeque::new(),
            default_console_logs: VecDeque::new(),
            monitor_ws_urls: HashMap::new(),
        }
    }
}

#[derive(Clone)]
pub struct BrowserService {
    pub(super) data_dir: PathBuf,
    pub(super) profile_dir: PathBuf,
    pub(super) http: reqwest::Client,
    pub(super) inner: Arc<Mutex<BrowserInner>>,
    pub(super) frame_tx: Arc<watch::Sender<u64>>,
}

impl BrowserService {
    pub fn new(data_dir: &Path, _artifacts_dir: &Path) -> Self {
        let profile_dir = data_dir.join("browser-profile");
        let _ = std::fs::create_dir_all(&profile_dir);
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(10))
            .http1_only()
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let (name, exe) =
            find_chromium_binary().unwrap_or_else(|| ("Edge/Chrome".into(), String::new()));
        let (frame_tx, _rx) = watch::channel(0u64);
        Self {
            data_dir: data_dir.to_path_buf(),
            profile_dir,
            http,
            inner: Arc::new(Mutex::new(BrowserInner {
                headless: true,
                agent_control: true,
                mode: "internal".to_string(),
                cdp_port: INTERNAL_CDP_PORT,
                browser_name: name,
                executable_path: exe,
                ..BrowserInner::default()
            })),
            frame_tx: Arc::new(frame_tx),
        }
    }

    pub fn subscribe_frames(&self) -> watch::Receiver<u64> {
        self.frame_tx.subscribe()
    }

    pub fn is_agent_control_enabled(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).agent_control
    }

    pub fn set_agent_control(&self, enabled: bool) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).agent_control = enabled;
    }

    pub fn is_attached_to_inapp_webview(&self) -> bool {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.mode == "cdp" && g.cdp_port == crate::INAPP_BROWSER_CDP_PORT
    }

    pub fn set_preferred_url(&self, url: Option<String>) {
        let cleaned = url
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != "about:blank");
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.preferred_url = cleaned;
    }

    pub(super) fn active_cdp_base_url(&self) -> String {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.mode == "cdp" {
            if let Some(u) = &g.cdp_url {
                if !u.trim().is_empty() {
                    return u.trim_end_matches('/').to_string();
                }
            }
            return format!("http://127.0.0.1:{}", g.cdp_port);
        }
        format!("http://127.0.0.1:{INTERNAL_CDP_PORT}")
    }

    pub fn state_json(&self) -> Value {
        self.state_json_for_tab(None)
    }

    pub fn state_json_for_tab(&self, tab_id: Option<&str>) -> Value {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let active_cdp_port = if g.mode == "cdp" {
            g.cdp_port
        } else {
            INTERNAL_CDP_PORT
        };
        let active_cdp_url = if g.mode == "cdp" {
            g.cdp_url
                .clone()
                .unwrap_or_else(|| format!("http://127.0.0.1:{active_cdp_port}"))
        } else {
            format!("http://127.0.0.1:{active_cdp_port}")
        };
        if let Some(tid) = tab_id.filter(|s| !s.is_empty()) {
            if let Some(ts) = g.tabs.get(tid) {
                return json!({
                    "ok": true,
                    "tabId": tid,
                    "running": !ts.current_url.is_empty() && ts.current_url != "about:blank",
                    "headless": g.headless,
                    "agentControl": g.agent_control,
                    "mode": g.mode,
                    "cdpUrl": active_cdp_url,
                    "cdpPort": active_cdp_port,
                    "inAppCdpPort": crate::INAPP_BROWSER_CDP_PORT,
                    "currentUrl": ts.current_url,
                    "title": ts.title,
                    "screenshotDataUrl": ts.screenshot_data_url,
                    "lastScreenshotAt": ts.last_screenshot_at,
                    "frameSeq": ts.frame_seq,
                    "streaming": ts.streaming,
                    "viewport": { "width": VIEWPORT_WIDTH as i64, "height": VIEWPORT_HEIGHT as i64 },
                    "browserName": g.browser_name,
                    "executablePath": g.executable_path,
                    "networkCount": ts.network_logs.len(),
                    "consoleCount": ts.console_logs.len(),
                    "axRefCount": ts.ax_refs.len(),
                    "canGoBack": true,
                    "canGoForward": true,
                    "lastError": g.last_error
                });
            }
            return json!({
                "ok": true,
                "tabId": tid,
                "running": false,
                "headless": g.headless,
                "agentControl": g.agent_control,
                "mode": g.mode,
                "cdpUrl": active_cdp_url,
                "cdpPort": active_cdp_port,
                "inAppCdpPort": crate::INAPP_BROWSER_CDP_PORT,
                "currentUrl": "",
                "title": "",
                "screenshotDataUrl": Value::Null,
                "lastScreenshotAt": Value::Null,
                "frameSeq": 0,
                "streaming": false,
                "viewport": { "width": VIEWPORT_WIDTH as i64, "height": VIEWPORT_HEIGHT as i64 },
                "browserName": g.browser_name,
                "executablePath": g.executable_path,
                "networkCount": 0,
                "consoleCount": 0,
                "axRefCount": 0,
                "canGoBack": false,
                "canGoForward": false,
                "lastError": Value::Null
            });
        }
        let running = g.child.is_some() || !g.current_url.is_empty() || g.mode == "cdp";
        json!({
            "ok": true,
            "running": running,
            "headless": g.headless,
            "agentControl": g.agent_control,
            "mode": g.mode,
            "cdpUrl": active_cdp_url,
            "cdpPort": active_cdp_port,
            "inAppCdpPort": crate::INAPP_BROWSER_CDP_PORT,
            "currentUrl": g.current_url,
            "title": g.title,
            "screenshotDataUrl": g.screenshot_data_url,
            "lastScreenshotAt": g.last_screenshot_at,
            "frameSeq": g.frame_seq,
            "streaming": g.streaming,
            "viewport": { "width": VIEWPORT_WIDTH as i64, "height": VIEWPORT_HEIGHT as i64 },
            "browserName": g.browser_name,
            "executablePath": g.executable_path,
            "networkCount": g.default_network_logs.len(),
            "consoleCount": g.default_console_logs.len(),
            "axRefCount": g.default_ax_refs.len(),
            "canGoBack": true,
            "canGoForward": true,
            "lastError": g.last_error
        })
    }

    pub fn network_and_console(&self, tab_id: Option<&str>, limit: usize) -> Value {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let cap = limit.clamp(1, MAX_RING_ENTRIES);
        if let Some(tid) = tab_id.filter(|s| !s.is_empty()) {
            if let Some(ts) = g.tabs.get(tid) {
                let net: Vec<Value> = ts
                    .network_logs
                    .iter()
                    .rev()
                    .take(cap)
                    .rev()
                    .map(|e| e.to_json())
                    .collect();
                let con: Vec<Value> = ts
                    .console_logs
                    .iter()
                    .rev()
                    .take(cap)
                    .rev()
                    .map(|e| e.to_json())
                    .collect();
                return json!({
                    "ok": true,
                    "running": !ts.current_url.is_empty(),
                    "network": net,
                    "console": con,
                    "networkCount": ts.network_logs.len(),
                    "consoleCount": ts.console_logs.len()
                });
            }
            return json!({
                "ok": true,
                "running": false,
                "network": [],
                "console": [],
                "networkCount": 0,
                "consoleCount": 0
            });
        }
        let net: Vec<Value> = g
            .default_network_logs
            .iter()
            .rev()
            .take(cap)
            .rev()
            .map(|e| e.to_json())
            .collect();
        let con: Vec<Value> = g
            .default_console_logs
            .iter()
            .rev()
            .take(cap)
            .rev()
            .map(|e| e.to_json())
            .collect();
        json!({
            "ok": true,
            "running": g.child.is_some() || !g.current_url.is_empty() || g.mode == "cdp",
            "network": net,
            "console": con,
            "networkCount": g.default_network_logs.len(),
            "consoleCount": g.default_console_logs.len()
        })
    }

    pub async fn configure(&self, headless: Option<bool>, agent_control: Option<bool>) -> Value {
        self.configure_ext(headless, agent_control, None, None, None)
            .await
    }

    pub async fn configure_ext(
        &self,
        headless: Option<bool>,
        agent_control: Option<bool>,
        mode: Option<&str>,
        cdp_url: Option<Option<&str>>,
        cdp_port: Option<Option<u16>>,
    ) -> Value {
        let mut need_restart = false;
        let mut mode_changed = false;
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(h) = headless {
                if g.headless != h {
                    g.headless = h;
                    need_restart = g.child.is_some() && g.mode == "internal";
                }
            }
            if let Some(ac) = agent_control {
                g.agent_control = ac;
            }
            if let Some(m) = mode {
                let next = if m.eq_ignore_ascii_case("cdp") {
                    "cdp".to_string()
                } else {
                    "internal".to_string()
                };
                if g.mode != next {
                    g.mode = next;
                    mode_changed = true;
                }
            }
            if let Some(url_opt) = cdp_url {
                let next_url = url_opt
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                if g.cdp_url != next_url {
                    if let Some(ref u) = next_url {
                        if let Some(p) = extract_port_from_url(u) {
                            g.cdp_port = p;
                        }
                        g.mode = "cdp".to_string();
                    }
                    g.cdp_url = next_url;
                    mode_changed = true;
                }
            }
            if let Some(port_opt) = cdp_port {
                if let Some(p) = port_opt {
                    if g.cdp_port != p || g.mode != "cdp" {
                        g.cdp_port = p;
                        g.cdp_url = Some(format!("http://127.0.0.1:{p}"));
                        g.mode = "cdp".to_string();
                        mode_changed = true;
                    }
                }
            }
            if mode_changed {
                g.tabs.clear();
                g.monitor_ws_urls.clear();
                g.streaming = false;
                if g.mode == "internal" {
                    g.cdp_port = INTERNAL_CDP_PORT;
                    g.cdp_url = None;
                }
            }
        }
        if need_restart {
            self.close().await;
            let _ = self.ensure_internal_cdp().await;
        }
        self.state_json()
    }

    pub async fn close(&self) -> Value {
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(mut child) = g.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            g.current_url.clear();
            g.title.clear();
            g.screenshot_data_url = None;
            g.streaming = false;
            g.tabs.clear();
            g.monitor_ws_urls.clear();
            g.default_ax_refs.clear();
            g.default_network_logs.clear();
            g.default_console_logs.clear();
            if g.mode == "cdp" && g.cdp_port == crate::INAPP_BROWSER_CDP_PORT {
                g.mode = "internal".to_string();
                g.cdp_url = None;
            }
        }
        json!({ "ok": true, "closed": true, "state": self.state_json() })
    }

    pub async fn close_tab(&self, tab_id: &str) -> Value {
        let base = self.active_cdp_base_url();
        let target_id = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.monitor_ws_urls.remove(tab_id);
            g.tabs.remove(tab_id).map(|t| t.target_id)
        };
        if let Some(tid) = target_id.filter(|s| !s.is_empty()) {
            let url = format!("{base}/json/close/{tid}");
            let _ = self.http.get(&url).send().await;
        }
        json!({ "ok": true, "closedTabId": tab_id })
    }
}

#[cfg(test)]
mod tests {
    use super::actions::{key_to_vk, resolve_coords};
    use super::discovery::{extract_port_from_url, normalize_url};
    use super::session::compact_ax_tree;
    use super::*;

    #[test]
    fn test_compact_ax_tree_filters_and_assigns_refs() {
        let tree = json!({
            "nodes": [
                { "ignored": true, "role": { "value": "button" }, "name": { "value": "Hidden" }, "backendDOMNodeId": 10 },
                { "ignored": false, "role": { "value": "link" }, "name": { "value": "Sign in" }, "backendDOMNodeId": 21 },
                { "ignored": false, "role": { "value": "textbox" }, "name": { "value": "Search" }, "value": { "value": "rust" }, "backendDOMNodeId": 22 },
                { "ignored": false, "role": { "value": "generic" }, "name": { "value": "wrapper" }, "backendDOMNodeId": 23 }
            ]
        });
        let (lines, refs) = compact_ax_tree(&tree, 50);
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0].ref_id, "e1");
        assert_eq!(refs[0].backend_dom_node_id, 21);
        assert_eq!(lines[0], "[e1] link \"Sign in\"");
        assert_eq!(lines[1], "[e2] textbox \"Search\" value=\"rust\"");
    }

    #[test]
    fn test_resolve_coords_and_normalize_url() {
        assert_eq!(resolve_coords(0.5, 0.5, true), (640.0, 430.0));
        assert_eq!(resolve_coords(100.0, 200.0, false), (100.0, 200.0));
        assert_eq!(normalize_url("example.com"), "https://example.com");
        assert_eq!(
            normalize_url("http://127.0.0.1:4200"),
            "http://127.0.0.1:4200"
        );
        assert_eq!(
            extract_port_from_url("http://127.0.0.1:9222/json"),
            Some(9222)
        );
        assert_eq!(key_to_vk("Enter"), 13);
        assert_eq!(key_to_vk("Escape"), 27);
    }
}
