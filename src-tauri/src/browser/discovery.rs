use super::{
    BrowserService, EXTERNAL_CDP_PORT, INTERNAL_CDP_PORT,
};
#[cfg(windows)]
use super::CREATE_NO_WINDOW;
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

impl BrowserService {
    pub async fn discover_local_browsers(&self) -> Value {
        let binaries = discover_installed_browsers();
        let probe_client = reqwest::Client::builder()
            .connect_timeout(Duration::from_millis(250))
            .timeout(Duration::from_millis(450))
            .http1_only()
            .build()
            .unwrap_or_else(|_| self.http.clone());

        let ports: Vec<u16> = (9222..=9230).collect();
        let futs = ports.into_iter().map(|port| {
            let client = probe_client.clone();
            async move {
                let ver_url = format!("http://127.0.0.1:{port}/json/version");
                let Ok(resp) = client.get(&ver_url).send().await else {
                    return None;
                };
                if !resp.status().is_success() {
                    return None;
                }
                let Ok(ver) = resp.json::<Value>().await else {
                    return None;
                };
                let mut tabs: Vec<Value> = Vec::new();
                if let Ok(r2) = client
                    .get(format!("http://127.0.0.1:{port}/json/list"))
                    .send()
                    .await
                {
                    if let Ok(Value::Array(arr)) = r2.json::<Value>().await {
                        for it in arr {
                            if it.get("type").and_then(|v| v.as_str()) == Some("page") {
                                tabs.push(json!({
                                    "id": it.get("id").and_then(|v| v.as_str()).unwrap_or(""),
                                    "title": it.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                                    "url": it.get("url").and_then(|v| v.as_str()).unwrap_or(""),
                                }));
                            }
                        }
                    }
                }
                Some(json!({
                    "port": port,
                    "cdpUrl": format!("http://127.0.0.1:{port}"),
                    "browser": ver.get("Browser").and_then(|v| v.as_str()).unwrap_or("Chromium"),
                    "protocolVersion": ver.get("Protocol-Version").and_then(|v| v.as_str()).unwrap_or(""),
                    "isInternal": port == INTERNAL_CDP_PORT,
                    "tabCount": tabs.len(),
                    "tabs": tabs
                }))
            }
        });
        let endpoints: Vec<Value> = futures_util::future::join_all(futs)
            .await
            .into_iter()
            .flatten()
            .collect();

        let (mode, cdp_url, cdp_port) = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (g.mode.clone(), g.cdp_url.clone(), g.cdp_port)
        };
        json!({
            "ok": true,
            "binaries": binaries,
            "endpoints": endpoints,
            "activeMode": mode,
            "activeCdpUrl": cdp_url.unwrap_or_else(|| format!("http://127.0.0.1:{cdp_port}")),
            "activeCdpPort": cdp_port,
            "internalPort": INTERNAL_CDP_PORT
        })
    }

    pub async fn launch_local_browser(
        &self,
        browser: Option<&str>,
        port: Option<u16>,
        url: Option<&str>,
        headless: bool,
        attach: bool,
    ) -> Result<Value, String> {
        let chosen = browser.unwrap_or("chrome").trim().to_lowercase();
        let target_port = port.unwrap_or(EXTERNAL_CDP_PORT);
        let exe = find_browser_binary_by_name(&chosen)
            .or_else(|| find_chromium_binary().map(|(_, p)| p))
            .ok_or_else(|| format!("No local executable found for browser '{chosen}'."))?;

        let profile_path = self
            .data_dir
            .join(format!("local-cdp-{chosen}-{target_port}"));
        let _ = std::fs::create_dir_all(&profile_path);

        let mut cmd = Command::new(&exe);
        cmd.arg(format!("--remote-debugging-port={target_port}"))
            .arg(format!("--user-data-dir={}", profile_path.to_string_lossy()))
            .arg("--window-size=1280,860")
            .arg("--no-first-run")
            .arg("--no-default-browser-check");
        if headless {
            cmd.arg("--headless=new");
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }
        }
        let start_url = url
            .map(|s| normalize_url(s))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "about:blank".to_string());
        cmd.arg(&start_url);

        cmd.spawn()
            .map_err(|e| format!("Failed to launch {chosen} ({exe}): {e}"))?;

        let cdp_base = format!("http://127.0.0.1:{target_port}");
        let mut ready = false;
        for _ in 0..25 {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if let Ok(resp) = self
                .http
                .get(format!("{cdp_base}/json/version"))
                .send()
                .await
            {
                if resp.status().is_success() {
                    ready = true;
                    break;
                }
            }
        }
        if !ready {
            return Err(format!(
                "Launched {chosen} but CDP port {target_port} did not respond in time."
            ));
        }

        if attach {
            self.configure_ext(
                None,
                None,
                Some("cdp"),
                Some(Some(&cdp_base)),
                Some(Some(target_port)),
            )
            .await;
            if let Ok((_tid, ws)) = self.ensure_tab_ws_url(None).await {
                self.spawn_tab_monitor(None, ws.clone());
                let _ = self.refresh_tab_snapshot(None, &ws).await;
            }
        }

        Ok(json!({
            "ok": true,
            "browser": chosen,
            "executablePath": exe,
            "port": target_port,
            "cdpUrl": cdp_base,
            "attached": attach,
            "state": self.state_json()
        }))
    }
}

pub(super) fn normalize_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("about:")
    {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    }
}

pub(super) fn extract_port_from_url(url: &str) -> Option<u16> {
    let without_scheme = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .unwrap_or(url);
    let host_port = without_scheme.split('/').next()?;
    let port_str = host_port.rsplit(':').next()?;
    port_str.parse::<u16>().ok()
}

pub fn discover_installed_browsers() -> Vec<Value> {
    let mut out = Vec::new();

    #[cfg(windows)]
    let groups: Vec<(&str, &str, Vec<String>)> = {
        let local_app = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let dynamic_chrome = if local_app.is_empty() {
            String::new()
        } else {
            format!(r"{local_app}\Google\Chrome\Application\chrome.exe")
        };
        let dynamic_brave = if local_app.is_empty() {
            String::new()
        } else {
            format!(r"{local_app}\BraveSoftware\Brave-Browser\Application\brave.exe")
        };
        vec![
            (
                "chrome",
                "Google Chrome",
                vec![
                    r"C:\Program Files\Google\Chrome\Application\chrome.exe".to_string(),
                    r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe".to_string(),
                    dynamic_chrome,
                ],
            ),
            (
                "edge",
                "Microsoft Edge",
                vec![
                    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".to_string(),
                    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe".to_string(),
                ],
            ),
            (
                "brave",
                "Brave",
                vec![
                    r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe".to_string(),
                    dynamic_brave,
                ],
            ),
        ]
    };

    #[cfg(target_os = "macos")]
    let groups: Vec<(&str, &str, Vec<String>)> = vec![
        (
            "chrome",
            "Google Chrome",
            vec!["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".to_string()],
        ),
        (
            "edge",
            "Microsoft Edge",
            vec!["/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge".to_string()],
        ),
        (
            "brave",
            "Brave",
            vec!["/Applications/Brave Browser.app/Contents/MacOS/Brave Browser".to_string()],
        ),
        (
            "chromium",
            "Chromium",
            vec!["/Applications/Chromium.app/Contents/MacOS/Chromium".to_string()],
        ),
    ];

    #[cfg(all(unix, not(target_os = "macos")))]
    let groups: Vec<(&str, &str, Vec<String>)> = vec![
        (
            "chrome",
            "Google Chrome",
            vec![
                "/usr/bin/google-chrome-stable".to_string(),
                "/usr/bin/google-chrome".to_string(),
                "/usr/local/bin/google-chrome".to_string(),
            ],
        ),
        (
            "chromium",
            "Chromium",
            vec![
                "/usr/bin/chromium".to_string(),
                "/usr/bin/chromium-browser".to_string(),
                "/snap/bin/chromium".to_string(),
            ],
        ),
        (
            "edge",
            "Microsoft Edge",
            vec![
                "/usr/bin/microsoft-edge-stable".to_string(),
                "/usr/bin/microsoft-edge".to_string(),
            ],
        ),
        (
            "brave",
            "Brave",
            vec![
                "/usr/bin/brave-browser".to_string(),
                "/usr/bin/brave".to_string(),
            ],
        ),
    ];

    for (id, name, paths) in groups {
        if let Some(found) = paths
            .into_iter()
            .find(|p| !p.is_empty() && Path::new(p).exists())
        {
            out.push(json!({
                "id": id,
                "name": name,
                "path": found
            }));
        }
    }
    out
}

fn find_browser_binary_by_name(name: &str) -> Option<String> {
    let list = discover_installed_browsers();
    for item in list {
        if item.get("id").and_then(|v| v.as_str()) == Some(name) {
            if let Some(p) = item.get("path").and_then(|v| v.as_str()) {
                return Some(p.to_string());
            }
        }
    }
    None
}

pub fn find_chromium_binary() -> Option<(String, String)> {
    for item in discover_installed_browsers() {
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("Chromium");
        if let Some(path) = item.get("path").and_then(|v| v.as_str()) {
            if !path.is_empty() && Path::new(path).exists() {
                return Some((name.to_string(), path.to_string()));
            }
        }
    }
    None
}

pub fn open_external_browser(url: &str, browser: Option<&str>) -> Value {
    let target_url = normalize_url(url);
    let chosen = browser.unwrap_or("default").trim().to_lowercase();
    let exe_opt = match chosen.as_str() {
        "chrome" => find_browser_binary_by_name("chrome"),
        "edge" => find_browser_binary_by_name("edge"),
        "brave" => find_browser_binary_by_name("brave"),
        "chromium" => find_browser_binary_by_name("chromium"),
        "firefox" => {
            #[cfg(windows)]
            let cands = [
                r"C:\Program Files\Mozilla Firefox\firefox.exe",
                r"C:\Program Files (x86)\Mozilla Firefox\firefox.exe",
            ];
            #[cfg(target_os = "macos")]
            let cands = ["/Applications/Firefox.app/Contents/MacOS/firefox"];
            #[cfg(all(unix, not(target_os = "macos")))]
            let cands = ["/usr/bin/firefox", "/snap/bin/firefox"];
            cands.iter().find(|p| Path::new(p).exists()).map(|s| s.to_string())
        }
        _ => None,
    };

    let res = if let Some(exe) = exe_opt {
        Command::new(exe).arg(&target_url).spawn().map(|_| ())
    } else {
        #[cfg(windows)]
        {
            if !(target_url.starts_with("http://") || target_url.starts_with("https://")) {
                Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "Only http/https URLs may be opened externally"))
            } else {
                let mut cmd = Command::new("rundll32.exe");
                cmd.args(["url.dll,FileProtocolHandler", &target_url]);
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(CREATE_NO_WINDOW);
                cmd.spawn().map(|_| ())
            }
        }
        #[cfg(target_os = "macos")]
        {
            Command::new("open").arg(&target_url).status().map(|_| ())
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            Command::new("xdg-open").arg(&target_url).status().map(|_| ())
        }
    };

    match res {
        Ok(()) => json!({ "ok": true, "target": "external", "browser": chosen, "url": target_url }),
        Err(e) => {
            json!({ "ok": false, "target": "external", "browser": chosen, "url": target_url, "error": e.to_string() })
        }
    }
}
