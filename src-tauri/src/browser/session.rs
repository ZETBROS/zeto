use super::cdp::{cdp_call, cdp_eval, run_cdp_monitor};
use super::discovery::normalize_url;
use super::{
    AxRefEntry, BrowserService, TabState, EXTERNAL_CDP_PORT, INTERNAL_CDP_PORT, VIEWPORT_HEIGHT,
    VIEWPORT_WIDTH,
};
#[cfg(windows)]
use super::CREATE_NO_WINDOW;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::process::Command;
use std::time::Duration;

fn is_app_self_url(u: &str) -> bool {
    if u.contains("tauri.localhost") {
        return true;
    }
    #[cfg(debug_assertions)]
    if u.starts_with("http://127.0.0.1:4200") || u.starts_with("http://localhost:4200") {
        return true;
    }
    false
}

impl BrowserService {
    pub async fn ensure_monitor_for_tab(&self, tab_id: Option<&str>) -> Result<(), String> {
        let (resolved_tid, ws_url) = self.ensure_tab_ws_url(tab_id).await?;
        self.spawn_tab_monitor(resolved_tid.as_deref(), ws_url);
        Ok(())
    }

    pub(super) fn spawn_tab_monitor(&self, tab_id: Option<&str>, ws_url: String) {
        let tab_key = tab_id
            .filter(|s| !s.is_empty())
            .unwrap_or("__default__")
            .to_string();
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.monitor_ws_urls.get(&tab_key).map(|s| s.as_str()) == Some(ws_url.as_str()) {
                return;
            }
            g.monitor_ws_urls.insert(tab_key.clone(), ws_url.clone());
        }

        let inner = self.inner.clone();
        let frame_tx = self.frame_tx.clone();
        let tab_id_owned = tab_id.filter(|s| !s.is_empty()).map(|s| s.to_string());

        tokio::spawn(async move {
            let _ = run_cdp_monitor(
                inner.clone(),
                frame_tx,
                tab_key.clone(),
                tab_id_owned,
                ws_url.clone(),
            )
            .await;
            let mut g = inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.monitor_ws_urls.get(&tab_key).map(|s| s.as_str()) == Some(ws_url.as_str()) {
                g.monitor_ws_urls.remove(&tab_key);
            }
            if tab_key == "__default__" {
                g.streaming = false;
            } else if let Some(ts) = g.tabs.get_mut(&tab_key) {
                ts.streaming = false;
            }
        });
    }

    pub(super) async fn ensure_tab_ws_url(
        &self,
        tab_id: Option<&str>,
    ) -> Result<(Option<String>, String), String> {
        let default_ws = self.ensure_internal_cdp().await?;
        let base = self.active_cdp_base_url();
        let Some(tid) = tab_id.filter(|s| !s.is_empty()) else {
            return Ok((None, default_ws));
        };
        let existing = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.tabs.get(tid).cloned()
        };
        if let Some(ts) = existing {
            if !ts.ws_url.is_empty() {
                let list_url = format!("{base}/json/list");
                if let Ok(resp) = self.http.get(&list_url).send().await {
                    if let Ok(Value::Array(arr)) = resp.json::<Value>().await {
                        if arr.iter().any(|it| {
                            it.get("id").and_then(|v| v.as_str()) == Some(ts.target_id.as_str())
                        }) {
                            return Ok((Some(tid.to_string()), ts.ws_url));
                        }
                    }
                }
            }
        }

        let is_cdp_mode = { self.inner.lock().unwrap_or_else(|e| e.into_inner()).mode == "cdp" };
        if is_cdp_mode {
            let list_url = format!("{base}/json/list");
            if let Ok(resp) = self.http.get(&list_url).send().await {
                if let Ok(Value::Array(arr)) = resp.json::<Value>().await {
                    for it in arr {
                        if it.get("type").and_then(|v| v.as_str()) == Some("page") {
                            let cur_url = it
                                .get("url")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            if is_app_self_url(&cur_url) {
                                continue;
                            }
                            if let Some(ws) =
                                it.get("webSocketDebuggerUrl").and_then(|v| v.as_str())
                            {
                                let target_id = it
                                    .get("id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let cur_title = it
                                    .get("title")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                                g.tabs.insert(
                                    tid.to_string(),
                                    TabState {
                                        target_id,
                                        ws_url: ws.to_string(),
                                        current_url: cur_url,
                                        title: cur_title,
                                        ..TabState::default()
                                    },
                                );
                                return Ok((Some(tid.to_string()), ws.to_string()));
                            }
                        }
                    }
                }
            }
        }

        let new_url = format!("{base}/json/new?about:blank");
        let resp = self
            .http
            .put(&new_url)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let tab: Value = resp.json().await.map_err(|e| e.to_string())?;
        let target_id = tab
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let ws = tab
            .get("webSocketDebuggerUrl")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or(default_ws);
        let _ = cdp_call(
            &ws,
            "Emulation.setDeviceMetricsOverride",
            json!({ "width": VIEWPORT_WIDTH as i64, "height": VIEWPORT_HEIGHT as i64, "deviceScaleFactor": 2, "mobile": false }),
        )
        .await;
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.tabs.insert(
                tid.to_string(),
                TabState {
                    target_id,
                    ws_url: ws.clone(),
                    ..TabState::default()
                },
            );
        }
        Ok((Some(tid.to_string()), ws))
    }

    fn select_best_page_ws(arr: &[Value], preferred_url: Option<&str>) -> Option<String> {
        let pages: Vec<(&str, &str)> = arr
            .iter()
            .filter(|item| item.get("type").and_then(|v| v.as_str()) == Some("page"))
            .filter_map(|item| {
                let u = item.get("url").and_then(|v| v.as_str()).unwrap_or("");
                if is_app_self_url(u) {
                    return None;
                }
                let ws = item.get("webSocketDebuggerUrl").and_then(|v| v.as_str())?;
                Some((u, ws))
            })
            .collect();
        if pages.is_empty() {
            return None;
        }
        let norm_full = |raw: &str| -> String {
            let s = raw.trim();
            if let Ok(u) = tauri::Url::parse(s) {
                let origin = u.origin().ascii_serialization().to_ascii_lowercase();
                let path = u.path().trim_end_matches('/');
                let q = u.query().map(|v| format!("?{v}")).unwrap_or_default();
                let f = u.fragment().map(|v| format!("#{v}")).unwrap_or_default();
                return format!("{origin}{path}{q}{f}");
            }
            s.trim_end_matches('/').to_ascii_lowercase()
        };
        let norm_path = |raw: &str| -> String {
            if let Ok(u) = tauri::Url::parse(raw.trim()) {
                let origin = u.origin().ascii_serialization().to_ascii_lowercase();
                let path = u.path().trim_end_matches('/');
                return format!("{origin}{path}");
            }
            raw.trim().trim_end_matches('/').to_ascii_lowercase()
        };
        let norm_host = |raw: &str| -> String {
            tauri::Url::parse(raw.trim())
                .ok()
                .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_ascii_lowercase()))
                .unwrap_or_default()
        };

        if let Some(pref) = preferred_url.map(str::trim).filter(|s| !s.is_empty() && *s != "about:blank") {
            let pf = norm_full(pref);
            if let Some((_, ws)) = pages.iter().find(|(u, _)| norm_full(u) == pf) {
                return Some((*ws).to_string());
            }
            let pp = norm_path(pref);
            if let Some((_, ws)) = pages.iter().find(|(u, _)| norm_path(u) == pp) {
                return Some((*ws).to_string());
            }
            let ph = norm_host(pref);
            if !ph.is_empty() {
                if let Some((_, ws)) = pages.iter().find(|(u, _)| norm_host(u) == ph) {
                    return Some((*ws).to_string());
                }
            }
        }
        pages
            .iter()
            .rev()
            .find(|(u, _)| !u.is_empty() && *u != "about:blank")
            .or_else(|| pages.first())
            .map(|(_, ws)| (*ws).to_string())
    }

    async fn probe_inapp_webview_cdp(&self, match_url: Option<&str>) -> Option<String> {
        let pref = match_url
            .map(ToString::to_string)
            .or_else(|| self.inner.lock().unwrap_or_else(|e| e.into_inner()).preferred_url.clone());
        let list_url = format!("http://127.0.0.1:{}/json/list", crate::INAPP_BROWSER_CDP_PORT);
        let resp = tokio::time::timeout(Duration::from_millis(350), self.http.get(list_url).send())
            .await
            .ok()?
            .ok()?;
        let items: Value = tokio::time::timeout(Duration::from_millis(350), resp.json())
            .await
            .ok()?
            .ok()?;
        let arr = items.as_array()?;
        Self::select_best_page_ws(arr, pref.as_deref())
    }

    pub async fn wait_for_inapp_tab_url(&self, url: &str, timeout_ms: u64) {
        let want_host = tauri::Url::parse(url.trim())
            .ok()
            .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_ascii_lowercase()))
            .unwrap_or_default();
        if want_host.is_empty() {
            return;
        }
        let steps = (timeout_ms / 150).max(1);
        for _ in 0..steps {
            if let Ok(Ok(resp)) = tokio::time::timeout(
                Duration::from_millis(250),
                self.http
                    .get(format!("http://127.0.0.1:{}/json/list", crate::INAPP_BROWSER_CDP_PORT))
                    .send(),
            )
            .await
            {
                if let Ok(Value::Array(arr)) = resp.json::<Value>().await {
                    let matched = arr.iter().any(|it| {
                        it.get("type").and_then(|v| v.as_str()) == Some("page")
                            && it
                                .get("url")
                                .and_then(|v| v.as_str())
                                .and_then(|u| tauri::Url::parse(u).ok())
                                .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_ascii_lowercase()))
                                .as_deref()
                                == Some(want_host.as_str())
                    });
                    if matched {
                        return;
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }

    fn bind_inapp_webview_mode(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let port = crate::INAPP_BROWSER_CDP_PORT;
        let was_other = g.mode != "cdp" || g.cdp_port != port;
        g.mode = "cdp".to_string();
        g.cdp_port = port;
        g.cdp_url = Some(format!("http://127.0.0.1:{port}"));
        if let Some(mut child) = g.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if was_other {
            g.tabs.clear();
            g.monitor_ws_urls.clear();
            g.streaming = false;
        }
    }

    async fn cdp_page_ws_url_base(&self, base: &str) -> Result<String, String> {
        let list_url = format!("{base}/json/list");
        let resp = self
            .http
            .get(&list_url)
            .send()
            .await
            .map_err(|e| format!("CDP endpoint {base} unreachable: {e}"))?;
        let items: Value = resp.json().await.map_err(|e| e.to_string())?;
        let pref = self.inner.lock().unwrap_or_else(|e| e.into_inner()).preferred_url.clone();
        if let Some(arr) = items.as_array() {
            if let Some(ws) = Self::select_best_page_ws(arr, pref.as_deref()) {
                return Ok(ws);
            }
        }
        let port_tag = format!(":{}", crate::INAPP_BROWSER_CDP_PORT);
        if base.contains(&port_tag) {
            return Err("No visible in-app browser tab page target available yet.".to_string());
        }
        let new_url = format!("{base}/json/new?about:blank");
        let resp2 = self
            .http
            .put(&new_url)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let tab: Value = resp2.json().await.map_err(|e| e.to_string())?;
        tab.get("webSocketDebuggerUrl")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| "No CDP page target available".to_string())
    }

    pub async fn ensure_internal_cdp(&self) -> Result<String, String> {
        let (mode, base, is_external_custom) = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let base = if g.mode == "cdp" {
                g.cdp_url
                    .clone()
                    .unwrap_or_else(|| format!("http://127.0.0.1:{}", g.cdp_port))
            } else {
                format!("http://127.0.0.1:{INTERNAL_CDP_PORT}")
            };
            let port = crate::INAPP_BROWSER_CDP_PORT;
            let port_tag = format!(":{port}");
            let ext_custom = g.mode == "cdp" && g.cdp_port != port && !base.contains(&port_tag);
            (g.mode.clone(), base, ext_custom)
        };

        // Always prefer the real visible in-app WebView2 so the agent
        // shares the exact same tabs, cookies, logins, and live DOM as the user.
        if !is_external_custom {
            if let Some(ws) = self.probe_inapp_webview_cdp(None).await {
                self.bind_inapp_webview_mode();
                return Ok(ws);
            }
            // Wait briefly for the UI to spawn the child WebView2 on the first browser tool call
            for _ in 0..16 {
                tokio::time::sleep(Duration::from_millis(150)).await;
                if let Some(ws) = self.probe_inapp_webview_cdp(None).await {
                    self.bind_inapp_webview_mode();
                    return Ok(ws);
                }
            }
        }

        if let Ok(ws) = self.cdp_page_ws_url_base(&base).await {
            return Ok(ws);
        }

        if is_external_custom {
            return Err(format!(
                "External CDP endpoint {base} is unreachable. Launch Chrome/Edge with --remote-debugging-port or switch back to Internal mode."
            ));
        }
        if mode == "cdp" {
            {
                let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.mode = "internal".to_string();
                g.cdp_port = INTERNAL_CDP_PORT;
                g.cdp_url = None;
            }
            if let Ok(ws) = self.cdp_page_ws_url_base(&format!("http://127.0.0.1:{INTERNAL_CDP_PORT}")).await {
                return Ok(ws);
            }
        }

        let (exe, headless) = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (g.executable_path.clone(), g.headless)
        };
        if exe.is_empty() {
            return Err("No Chromium/Chrome/Edge executable found on this machine.".to_string());
        }

        let mut cmd = Command::new(&exe);
        cmd.arg(format!("--remote-debugging-port={INTERNAL_CDP_PORT}"))
            .arg(format!("--user-data-dir={}", self.profile_dir.to_string_lossy()))
            .arg("--window-size=1280,860")
            .arg("--force-device-scale-factor=2")
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-gpu");
        if headless {
            cmd.arg("--headless=new");
        }
        cmd.arg("about:blank");

        #[cfg(windows)]
        if headless {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let child = cmd
            .spawn()
            .map_err(|e| format!("Failed to launch internal browser: {e}"))?;
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.child = Some(child);
            g.last_error = None;
        }

        for _ in 0..25 {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if let Ok(ws) = self.cdp_page_ws_url_base(&base).await {
                return Ok(ws);
            }
        }
        Err("Internal browser started but CDP port 9229 did not become ready in time.".to_string())
    }

    pub async fn navigate_internal(
        &self,
        url: &str,
        headless_override: Option<bool>,
    ) -> Result<Value, String> {
        self.navigate_tab(None, url, headless_override).await
    }

    pub async fn navigate_tab(
        &self,
        tab_id: Option<&str>,
        url: &str,
        headless_override: Option<bool>,
    ) -> Result<Value, String> {
        if let Some(h) = headless_override {
            let _ = self.configure(Some(h), None).await;
        }
        let target_url = normalize_url(url);
        self.set_preferred_url(Some(target_url.clone()));
        let (resolved_tid, ws_url) = self.ensure_tab_ws_url(tab_id).await?;

        self.spawn_tab_monitor(resolved_tid.as_deref(), ws_url.clone());

        let _ = cdp_call(&ws_url, "Page.enable", json!({})).await;
        let is_internal = { self.inner.lock().unwrap_or_else(|e| e.into_inner()).mode == "internal" };
        if is_internal {
            let _ = cdp_call(
                &ws_url,
                "Emulation.setDeviceMetricsOverride",
                json!({ "width": VIEWPORT_WIDTH as i64, "height": VIEWPORT_HEIGHT as i64, "deviceScaleFactor": 2, "mobile": false }),
            )
            .await;
        }
        let already_there = if self.is_attached_to_inapp_webview() {
            cdp_eval(&ws_url, "location.href")
                .await
                .ok()
                .map(|cur| {
                    let c = cur.trim().trim_end_matches('/').to_ascii_lowercase();
                    let t = target_url.trim().trim_end_matches('/').to_ascii_lowercase();
                    c == t
                })
                .unwrap_or(false)
        } else {
            false
        };
        if !already_there {
            let _ = cdp_call(&ws_url, "Page.navigate", json!({ "url": target_url })).await?;
            tokio::time::sleep(Duration::from_millis(650)).await;
        } else {
            for _ in 0..8 {
                if cdp_eval(&ws_url, "document.readyState").await.ok().as_deref() == Some("complete") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        }
        let _ = self
            .refresh_tab_snapshot(resolved_tid.as_deref(), &ws_url)
            .await;
        Ok(self.state_json_for_tab(resolved_tid.as_deref()))
    }

    pub async fn refresh_internal_snapshot(&self, ws_url: &str) -> Result<Option<String>, String> {
        self.refresh_tab_snapshot(None, ws_url).await
    }

    pub async fn refresh_tab_snapshot(
        &self,
        tab_id: Option<&str>,
        ws_url: &str,
    ) -> Result<Option<String>, String> {
        let meta = cdp_eval(
            ws_url,
            "JSON.stringify({ url: location.href, title: document.title })",
        )
        .await
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok());

        let shot = cdp_call(
            ws_url,
            "Page.captureScreenshot",
            json!({ "format": "jpeg", "quality": 88, "fromSurface": true }),
        )
        .await?;
        let b64 = shot
            .get("data")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let mut saved_path: Option<String> = None;
        if !b64.is_empty() {
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&b64) {
                let ts = chrono::Utc::now().timestamp_millis();
                let dir = crate::skills::temp_screenshots_dir();
                let fp = dir.join(format!("internal-browser-{ts}.jpg"));
                if std::fs::write(&fp, &bytes).is_ok() {
                    crate::skills::prune_temp_screenshots();
                    saved_path = Some(fp.to_string_lossy().to_string());
                }
            }
        }

        let next_seq = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let next_url = meta
                .as_ref()
                .and_then(|m| m.get("url"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let next_title = meta
                .as_ref()
                .and_then(|m| m.get("title"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let data_url = if !b64.is_empty() {
                Some(format!("data:image/jpeg;base64,{b64}"))
            } else {
                None
            };
            let stamp = chrono::Local::now().format("%I:%M:%S %p").to_string();
            let seq = if let Some(tid) = tab_id {
                let entry = g.tabs.entry(tid.to_string()).or_default();
                if let Some(u) = &next_url {
                    entry.current_url = u.clone();
                }
                if let Some(t) = &next_title {
                    entry.title = t.clone();
                }
                if let Some(du) = &data_url {
                    entry.screenshot_data_url = Some(du.clone());
                    entry.last_screenshot_at = Some(stamp.clone());
                    entry.frame_seq = entry.frame_seq.wrapping_add(1);
                }
                entry.frame_seq
            } else {
                if let Some(u) = next_url {
                    g.current_url = u;
                }
                if let Some(t) = next_title {
                    g.title = t;
                }
                if let Some(du) = data_url {
                    g.screenshot_data_url = Some(du);
                    g.last_screenshot_at = Some(stamp);
                    g.frame_seq = g.frame_seq.wrapping_add(1);
                }
                g.frame_seq
            };
            g.last_error = None;
            seq
        };
        let _ = self.frame_tx.send(next_seq);
        Ok(saved_path)
    }

    pub async fn snapshot_ax_tree(
        &self,
        tab_id: Option<&str>,
        max_refs: usize,
    ) -> Result<Value, String> {
        let (resolved_tid, ws_url) = self.ensure_tab_ws_url(tab_id).await?;
        self.spawn_tab_monitor(resolved_tid.as_deref(), ws_url.clone());

        let _ = cdp_call(&ws_url, "Accessibility.enable", json!({})).await;
        let tree = cdp_call(&ws_url, "Accessibility.getFullAXTree", json!({})).await?;
        let (lines, refs) = compact_ax_tree(&tree, max_refs.clamp(10, 200));

        let (url, title) = {
            let meta = cdp_eval(
                &ws_url,
                "JSON.stringify({ url: location.href, title: document.title })",
            )
            .await
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok());
            (
                meta.as_ref()
                    .and_then(|m| m.get("url"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                meta.as_ref()
                    .and_then(|m| m.get("title"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
            )
        };

        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let map: HashMap<String, AxRefEntry> = refs
                .iter()
                .map(|r| (r.ref_id.clone(), r.clone()))
                .collect();
            if let Some(tid) = resolved_tid.as_deref() {
                let entry = g.tabs.entry(tid.to_string()).or_default();
                entry.ax_refs = map;
                if !url.is_empty() {
                    entry.current_url = url.clone();
                }
                if !title.is_empty() {
                    entry.title = title.clone();
                }
            } else {
                g.default_ax_refs = map;
                if !url.is_empty() {
                    g.current_url = url.clone();
                }
                if !title.is_empty() {
                    g.title = title.clone();
                }
            }
        }

        let refs_json: Vec<Value> = refs
            .iter()
            .map(|r| {
                json!({
                    "ref": r.ref_id,
                    "role": r.role,
                    "name": r.name,
                    "value": r.value,
                    "backendDOMNodeId": r.backend_dom_node_id
                })
            })
            .collect();

        Ok(json!({
            "ok": true,
            "running": true,
            "url": url,
            "title": title,
            "refCount": refs_json.len(),
            "snapshot": lines.join("\n"),
            "refs": refs_json
        }))
    }

    pub async fn read_internal_dom(&self, max_elements: usize) -> Result<Value, String> {
        self.read_tab_dom(None, max_elements).await
    }

    pub async fn read_tab_dom(
        &self,
        tab_id: Option<&str>,
        max_elements: usize,
    ) -> Result<Value, String> {
        let (resolved_tid, ws_url) = self.ensure_tab_ws_url(tab_id).await?;
        self.spawn_tab_monitor(resolved_tid.as_deref(), ws_url.clone());

        let script = format!(
            r#"(function(){{
              const maxEl = {max_elements};
              const text = (document.body ? document.body.innerText : '').replace(/\s+\n/g, '\n').trim().slice(0, 10000);
              const q = document.querySelectorAll('a,button,input,textarea,select,[role="button"],[role="link"],[role="row"],[role="tab"],[tabindex]');
              const els = [];
              for (const el of q) {{
                if (els.length >= maxEl) break;
                const r = el.getBoundingClientRect();
                if (r.width < 2 || r.height < 2) continue;
                const txt = (el.innerText || el.getAttribute('aria-label') || el.getAttribute('placeholder') || el.value || '').trim().replace(/\s+/g,' ').slice(0, 120);
                if (!txt && el.tagName !== 'INPUT' && el.tagName !== 'TEXTAREA') continue;
                let sel = el.id ? ('#' + CSS.escape(el.id)) : el.tagName.toLowerCase();
                els.push({{
                  index: els.length + 1,
                  tag: el.tagName.toLowerCase(),
                  role: el.getAttribute('role') || '',
                  text: txt,
                  href: el.getAttribute('href') || '',
                  selector: sel,
                  x: Math.round(r.left + r.width / 2),
                  y: Math.round(r.top + r.height / 2)
                }});
              }}
              return JSON.stringify({{
                ok: true,
                running: true,
                url: location.href,
                title: document.title,
                textPreview: text,
                interactiveCount: els.length,
                elements: els
              }});
            }})()"#
        );
        let raw = cdp_eval(&ws_url, &script).await?;
        let mut val = serde_json::from_str::<Value>(&raw).map_err(|e| e.to_string())?;

        if let Ok(ax) = self
            .snapshot_ax_tree(resolved_tid.as_deref(), max_elements)
            .await
        {
            if let Some(obj) = val.as_object_mut() {
                if let Some(snap) = ax.get("snapshot") {
                    obj.insert("axSnapshot".into(), snap.clone());
                }
                if let Some(refs) = ax.get("refs") {
                    obj.insert("axRefs".into(), refs.clone());
                    // Avoid duplicating element lists in the same response once AXTree refs are attached.
                    obj.remove("elements");
                }
            }
        }
        Ok(val)
    }

    pub async fn try_external_cdp_read(&self, max_elements: usize) -> Option<Value> {
        let base = format!("http://127.0.0.1:{EXTERNAL_CDP_PORT}");
        let ws = self.cdp_page_ws_url_base(&base).await.ok()?;
        let script = format!(
            "(function(){{ const t=(document.body?document.body.innerText:'').trim().slice(0,10000); return JSON.stringify({{ok:true,engine:'external-cdp',url:location.href,title:document.title,textPreview:t,maxElements:{max_elements}}}); }})()"
        );
        let raw = cdp_eval(&ws, &script).await.ok()?;
        serde_json::from_str::<Value>(&raw).ok()
    }
}

pub(super) fn compact_ax_tree(tree: &Value, max_refs: usize) -> (Vec<String>, Vec<AxRefEntry>) {
    let mut lines = Vec::new();
    let mut refs = Vec::new();
    let Some(nodes) = tree.get("nodes").and_then(|n| n.as_array()) else {
        return (lines, refs);
    };
    let mut counter = 0usize;
    for node in nodes {
        if refs.len() >= max_refs {
            break;
        }
        if node.get("ignored").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        let role = node
            .pointer("/role/value")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let name = node
            .pointer("/name/value")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .replace('\n', " ");
        let value = node
            .pointer("/value/value")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let backend_id = node
            .get("backendDOMNodeId")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);

        let is_interactive = matches!(
            role,
            "button"
                | "link"
                | "textbox"
                | "searchbox"
                | "combobox"
                | "checkbox"
                | "radio"
                | "tab"
                | "menuitem"
                | "slider"
                | "switch"
                | "option"
                | "spinbutton"
                | "listbox"
                | "treeitem"
        );
        let is_landmark = matches!(role, "heading" | "img");
        if !is_interactive && !is_landmark {
            continue;
        }
        if name.is_empty()
            && value.is_empty()
            && !matches!(role, "textbox" | "searchbox" | "combobox")
        {
            continue;
        }
        if backend_id == 0 {
            continue;
        }
        counter += 1;
        let ref_id = format!("e{counter}");
        let short_name: String = name.chars().take(100).collect();
        let short_val: String = value.chars().take(80).collect();
        let line = if short_val.is_empty() {
            format!("[{ref_id}] {role} \"{short_name}\"")
        } else {
            format!("[{ref_id}] {role} \"{short_name}\" value=\"{short_val}\"")
        };
        lines.push(line);
        refs.push(AxRefEntry {
            ref_id,
            role: role.to_string(),
            name: short_name,
            value: short_val,
            backend_dom_node_id: backend_id,
        });
    }
    (lines, refs)
}
