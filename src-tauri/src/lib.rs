pub mod apply_patch;
pub mod backup;
pub mod browser;
pub mod code_intel;
pub mod connectors;
pub mod crash_report;
pub mod credentials;
pub mod cron_resilience;
pub mod db;
pub mod desktop_overlay;
pub mod disk_cleanup;
pub mod docs;
pub mod edit_diffs;
pub mod git;
pub mod hooks;
pub mod kanban;
pub mod learn_mode;
pub mod llm;
pub mod mcp_oauth;
pub mod mcp_pool;
pub mod permissions;
pub mod powershell;
pub mod pty_sessions;
pub mod self_repo_guard;
pub mod server;
pub mod shadow_diff;
pub mod shadow_vault;
pub mod skill_audit;
pub mod skill_guard;
pub mod skill_memory;
pub mod skills;
pub mod terminal_backends;
pub mod tool_cache;
pub mod tts;
pub mod updater;
pub mod url_safety;
pub mod web_search;
pub mod workflows;

use db::ZetoDb;
use tauri::{
    Manager, PhysicalPosition, PhysicalSize, Url, WebviewBuilder,
    WebviewUrl, WebviewWindowBuilder,
};

fn fit_main_window_to_work_area(win: &tauri::Window) {
    let monitor = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        return;
    };
    let work = monitor.work_area();
    let scale = monitor.scale_factor().max(0.5);
    let work_w = work.size.width as f64 / scale;
    let work_h = work.size.height as f64 / scale;

    // Fit comfortably inside the usable work area (excluding taskbar / dock)
    // so the composer and bottom sidebar controls are never clipped on 125%/150% DPI laptops.
    let target_w = 1440.0_f64
        .min((work_w * 0.94).floor())
        .min(work_w)
        .max(640.0_f64.min(work_w));
    let target_h = 900.0_f64
        .min((work_h * 0.94).floor())
        .min(work_h)
        .max(480.0_f64.min(work_h));

    let phys_w = (target_w * scale).round().max(1.0) as u32;
    let phys_h = (target_h * scale).round().max(1.0) as u32;
    let clamped_w = phys_w.min(work.size.width);
    let clamped_h = phys_h.min(work.size.height);

    let min_w = (960.0_f64.min(work_w) * scale).round() as u32;
    let min_h = (620.0_f64.min(work_h) * scale).round() as u32;
    let _ = win.set_min_size(Some(PhysicalSize::new(min_w, min_h)));
    let _ = win.set_size(PhysicalSize::new(clamped_w, clamped_h));

    let offset_x = ((work.size.width.saturating_sub(clamped_w)) / 2) as i32;
    let offset_y = ((work.size.height.saturating_sub(clamped_h)) / 2) as i32;
    let _ = win.set_position(PhysicalPosition::new(
        work.position.x + offset_x,
        work.position.y + offset_y,
    ));
}

const INAPP_BROWSER_PREFIX: &str = "inapp-browser-";
const AGENT_POPUP_PREFIX: &str = "agent-popup-";
pub(crate) const INAPP_BROWSER_CDP_PORT: u16 = 9230;

fn sanitize_tab_label(tab_id: &str) -> String {
    let clean: String = tab_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let trimmed = clean.trim_matches('-');
    if trimmed.is_empty() {
        format!("{INAPP_BROWSER_PREFIX}default")
    } else {
        format!("{INAPP_BROWSER_PREFIX}{trimmed}")
    }
}

fn normalize_inapp_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Empty URL".to_string());
    }
    let candidate = if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed == "about:blank"
    {
        trimmed.to_string()
    } else if trimmed.contains('.') || trimmed.starts_with("localhost") || trimmed.starts_with("127.0.0.1") {
        format!("https://{}", trimmed)
    } else {
        format!("https://www.google.com/search?q={}", urlencoding::encode(trimmed))
    };
    Url::parse(&candidate).map_err(|e| format!("Invalid URL '{}': {}", candidate, e))
}

fn sanitize_popup_label(chat_id: &str) -> String {
    let clean: String = chat_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let trimmed = clean.trim_matches('-');
    if trimmed.is_empty() {
        format!("{AGENT_POPUP_PREFIX}default")
    } else {
        format!("{AGENT_POPUP_PREFIX}{trimmed}")
    }
}

fn hide_all_inapp_webviews_for_window(
    app: &tauri::AppHandle,
    owner_label: &str,
    except_label: Option<&str>,
) {
    for (lbl, wv) in app.webviews() {
        if lbl.starts_with(INAPP_BROWSER_PREFIX)
            && except_label != Some(lbl.as_str())
            && wv.window().label() == owner_label
        {
            let _ = wv.hide();
        }
    }
}

#[derive(Clone)]
pub struct ApiRuntimeConfig {
    pub port: u16,
    pub token: String,
}

#[derive(Clone, Default)]
pub struct ApiRuntimeState {
    inner: std::sync::Arc<(std::sync::Mutex<Option<ApiRuntimeConfig>>, std::sync::Condvar)>,
}

impl ApiRuntimeState {
    pub fn set(&self, cfg: ApiRuntimeConfig) {
        let (lock, cvar) = &*self.inner;
        if let Ok(mut guard) = lock.lock() {
            *guard = Some(cfg);
            cvar.notify_all();
        }
    }

    pub fn wait_ready(&self, timeout: std::time::Duration) -> Option<ApiRuntimeConfig> {
        let (lock, cvar) = &*self.inner;
        let Ok(guard) = lock.lock() else {
            return None;
        };
        if let Some(cfg) = guard.as_ref() {
            return Some(cfg.clone());
        }
        let Ok((guard, _)) = cvar.wait_timeout_while(guard, timeout, |opt| opt.is_none()) else {
            return None;
        };
        guard.clone()
    }
}

#[tauri::command]
async fn get_api_connection_info(
    state: tauri::State<'_, ApiRuntimeState>,
) -> Result<serde_json::Value, String> {
    let st = state.inner().clone();
    let cfg = tauri::async_runtime::spawn_blocking(move || {
        st.wait_ready(std::time::Duration::from_secs(12))
    })
    .await
    .map_err(|e| format!("Failed waiting for local API startup: {e}"))?
    .ok_or_else(|| "Timed out waiting for local API server to initialize.".to_string())?;
    Ok(serde_json::json!({
        "port": cfg.port,
        "token": cfg.token,
        "baseUrl": format!("http://127.0.0.1:{}", cfg.port),
    }))
}

fn compute_child_webview_bounds(
    host_win: &tauri::Window,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    let scale = host_win.scale_factor().unwrap_or(1.0).max(0.5);
    let min_top = (32.0 * scale).round() as i32;
    let mut px = (x.max(0.0) * scale).round() as i32;
    let mut py = (y.max(32.0) * scale).round().max(min_top as f64) as i32;
    let mut pw = (width.max(40.0) * scale).round() as u32;
    let mut ph = (height.max(40.0) * scale).round() as u32;
    if let Ok(inner) = host_win.inner_size() {
        if inner.width > 40 && inner.height > 40 {
            px = px.clamp(0, inner.width.saturating_sub(40) as i32);
            py = py.clamp(min_top.min(inner.height.saturating_sub(40) as i32), inner.height.saturating_sub(40) as i32);
            pw = pw.min(inner.width.saturating_sub(px as u32)).max(40);
            ph = ph.min(inner.height.saturating_sub(py as u32)).max(40);
        }
    }
    (PhysicalPosition::new(px, py), PhysicalSize::new(pw, ph))
}

#[tauri::command]
fn window_minimize(webview: tauri::Webview) -> Result<(), String> {
    webview.window().minimize().map_err(|e| e.to_string())
}

#[tauri::command]
fn window_toggle_maximize(webview: tauri::Webview) -> Result<bool, String> {
    let window = webview.window();
    let cur = window.is_maximized().unwrap_or(false);
    if cur {
        window.unmaximize().map_err(|e| e.to_string())?;
    } else {
        window.maximize().map_err(|e| e.to_string())?;
    }
    Ok(window.is_maximized().unwrap_or(!cur))
}

#[tauri::command]
fn window_is_maximized(webview: tauri::Webview) -> Result<bool, String> {
    Ok(webview.window().is_maximized().unwrap_or(false))
}

#[tauri::command]
fn window_close(app: tauri::AppHandle, webview: tauri::Webview) -> Result<(), String> {
    let window = webview.window();
    let target_label = window.label().to_string();
    for (lbl, wv) in app.webviews() {
        if lbl.starts_with(INAPP_BROWSER_PREFIX)
            && (target_label == "main" || wv.window().label() == target_label)
        {
            let _ = wv.close();
        }
    }
    if window.close().is_err() {
        let _ = window.destroy();
    }
    if target_label == "main" {
        app.exit(0);
    }
    Ok(())
}

#[tauri::command]
async fn open_agent_popup_window(
    app: tauri::AppHandle,
    chat_id: String,
    title: String,
) -> Result<serde_json::Value, String> {
    let cid = chat_id.trim();
    if cid.is_empty() {
        return Err("Missing agent chat id".to_string());
    }
    let label = sanitize_popup_label(cid);
    if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(serde_json::json!({ "ok": true, "label": label, "focused": true }));
    }

    let query = format!("popupChat={}", urlencoding::encode(cid));
    // Use WebviewUrl::App so Tauri grants trusted IPC & capabilities in both dev and release.
    let url = WebviewUrl::App(std::path::PathBuf::from(format!("index.html?{query}")));

    let win_title = if title.trim().is_empty() {
        "Chat — Zeto".to_string()
    } else {
        format!("{} — Zeto", title.trim())
    };

    // Independent top-level window (no .parent()) so minimizing the main app keeps it open.
    let win = WebviewWindowBuilder::new(&app, &label, url)
        .title(&win_title)
        .inner_size(540.0, 700.0)
        .min_inner_size(420.0, 460.0)
        .resizable(true)
        .decorations(false)
        .shadow(true)
        .center()
        .visible(true)
        .focused(true)
        .build()
        .map_err(|e| format!("Failed to open agent popup window: {e}"))?;

    let _ = win.show();
    let _ = win.set_focus();
    Ok(serde_json::json!({ "ok": true, "label": label, "focused": false }))
}

#[tauri::command]
fn inapp_browser_hide_all(app: tauri::AppHandle, webview: tauri::Webview) -> Result<(), String> {
    hide_all_inapp_webviews_for_window(&app, webview.window().label(), None);
    Ok(())
}

#[tauri::command]
async fn inapp_browser_sync(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    tab_id: String,
    visible: bool,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    url: Option<String>,
) -> Result<serde_json::Value, String> {
    let host_win = webview.window();
    let owner_label = host_win.label().to_string();
    let label = sanitize_tab_label(&tab_id);
    if !visible || width < 40.0 || height < 40.0 {
        hide_all_inapp_webviews_for_window(&app, &owner_label, None);
        return Ok(serde_json::json!({ "ok": true, "visible": false }));
    }

    hide_all_inapp_webviews_for_window(&app, &owner_label, Some(&label));
    // Convert CSS logical coordinates using the parent window's authoritative scale_factor()
    // and pass PhysicalPosition/PhysicalSize so wry skips child hwnd_dpi drift on 125%/150% DPI.
    let (pos, size) = compute_child_webview_bounds(&host_win, x, y, width, height);

    if let Some(wv) = app.get_webview(&label) {
        let _ = wv.set_position(pos);
        let _ = wv.set_size(size);
        let _ = wv.show();
        let current_url = wv.url().ok().map(|u| u.to_string()).unwrap_or_default();
        return Ok(serde_json::json!({
            "ok": true,
            "visible": true,
            "created": false,
            "url": current_url,
        }));
    }

    // Do not spawn a webview until the tab actually has a URL to load
    let Some(raw_url) = url.filter(|s| !s.trim().is_empty()) else {
        return Ok(serde_json::json!({ "ok": true, "visible": false, "url": "" }));
    };

    let initial_url = normalize_inapp_url(&raw_url)?;
    let profile_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Zeto")
        .join("inapp-browser-profile");
    let _ = std::fs::create_dir_all(&profile_dir);

    let builder = {
        let b = WebviewBuilder::new(&label, WebviewUrl::External(initial_url.clone()));
        #[cfg(windows)]
        {
            b.data_directory(profile_dir.clone())
                .additional_browser_args(&format!("--remote-debugging-port={}", INAPP_BROWSER_CDP_PORT))
        }
        #[cfg(not(windows))]
        {
            let _ = (&profile_dir, INAPP_BROWSER_CDP_PORT);
            b
        }
    };

    if let Err(first_err) = host_win.add_child(builder, pos, size) {
        if let Some(existing) = app.get_webview(&label) {
            let _ = existing.set_position(pos);
            let _ = existing.set_size(size);
            let _ = existing.show();
            let _ = existing.navigate(initial_url.clone());
        } else {
            // Fallback without custom data_directory/args if WebView2 environment conflicts
            let fallback = WebviewBuilder::new(&label, WebviewUrl::External(initial_url.clone()));
            if let Err(e) = host_win.add_child(fallback, pos, size) {
                if let Some(existing) = app.get_webview(&label) {
                    let _ = existing.set_position(pos);
                    let _ = existing.set_size(size);
                    let _ = existing.show();
                    let _ = existing.navigate(initial_url.clone());
                } else {
                    return Err(format!("Failed to create in-app browser webview: {first_err} | fallback: {e}"));
                }
            }
        }
    }

    if let Some(wv) = app.get_webview(&label) {
        let _ = wv.show();
    }

    Ok(serde_json::json!({
        "ok": true,
        "visible": true,
        "created": true,
        "url": initial_url.to_string(),
    }))
}

#[tauri::command]
async fn inapp_browser_navigate(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    tab_id: String,
    url: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<serde_json::Value, String> {
    let host_win = webview.window();
    let parsed = normalize_inapp_url(&url)?;
    let label = sanitize_tab_label(&tab_id);
    hide_all_inapp_webviews_for_window(&app, host_win.label(), Some(&label));

    if let Some(wv) = app.get_webview(&label) {
        if width >= 40.0 && height >= 40.0 {
            let (pos, size) = compute_child_webview_bounds(&host_win, x, y, width, height);
            let _ = wv.set_position(pos);
            let _ = wv.set_size(size);
            let _ = wv.show();
        } else {
            let _ = wv.hide();
        }
        wv.navigate(parsed.clone())
            .map_err(|e| format!("Navigation failed: {}", e))?;
        return Ok(serde_json::json!({
            "ok": true,
            "url": parsed.to_string(),
        }));
    }
    if width < 40.0 || height < 40.0 {
        return Ok(serde_json::json!({
            "ok": true,
            "visible": false,
            "url": parsed.to_string(),
        }));
    }

    inapp_browser_sync(app, webview, tab_id, true, x, y, width, height, Some(parsed.to_string())).await
}

#[tauri::command]
fn inapp_browser_nav(app: tauri::AppHandle, tab_id: String, action: String) -> Result<(), String> {
    let label = sanitize_tab_label(&tab_id);
    let wv = app
        .get_webview(&label)
        .ok_or_else(|| "Browser tab is not open yet".to_string())?;
    let js = match action.as_str() {
        "back" => "window.history.back()",
        "forward" => "window.history.forward()",
        "reload" => "window.location.reload()",
        _ => return Err(format!("Unsupported nav action: {}", action)),
    };
    wv.eval(js).map_err(|e| format!("Nav failed: {}", e))
}

#[tauri::command]
fn inapp_browser_close(app: tauri::AppHandle, tab_id: String) -> Result<(), String> {
    let label = sanitize_tab_label(&tab_id);
    if let Some(wv) = app.get_webview(&label) {
        let _ = wv.close();
    }
    Ok(())
}

#[tauri::command]
fn inapp_browser_url(app: tauri::AppHandle, tab_id: String) -> Result<serde_json::Value, String> {
    let label = sanitize_tab_label(&tab_id);
    if let Some(wv) = app.get_webview(&label) {
        let current_url = wv.url().ok().map(|u| u.to_string()).unwrap_or_default();
        return Ok(serde_json::json!({ "ok": true, "exists": true, "url": current_url }));
    }
    Ok(serde_json::json!({ "ok": true, "exists": false, "url": "" }))
}

static CURSOR_POSITIONS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, (f64, f64)>>> =
    std::sync::OnceLock::new();

fn cursor_positions() -> &'static std::sync::Mutex<std::collections::HashMap<String, (f64, f64)>> {
    CURSOR_POSITIONS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

const CURSOR_SVG: &str = r##"<svg width="22" height="22" viewBox="0 0 24 24" fill="none" style="display:block;margin-left:-3px;margin-top:-2px;filter:drop-shadow(0 2px 6px rgba(0,0,0,0.5))"><path d="M4 3L19 11.5L12.5 13.5L9.5 20L4 3Z" fill="#3b82f6" stroke="#ffffff" stroke-width="1.6" stroke-linejoin="round"/></svg>"##;

#[tauri::command]
fn inapp_browser_set_agent_lock(
    app: tauri::AppHandle,
    tab_id: String,
    locked: bool,
) -> Result<(), String> {
    let label = sanitize_tab_label(&tab_id);
    if !locked {
        if let Ok(mut map) = cursor_positions().lock() {
            map.remove(&label);
        }
    }
    let Some(wv) = app.get_webview(&label) else {
        return Ok(());
    };
    let js = if locked {
        let saved_pos = cursor_positions()
            .lock()
            .ok()
            .and_then(|m| m.get(&label).copied());
        let saved_js = match saved_pos {
            Some((sx, sy)) => format!("{{x:{sx},y:{sy}}}"),
            None => "null".to_string(),
        };
        format!(
            r##"(function(){{
              if(!document.getElementById('__zeto_agent_lock')){{
                var el=document.createElement('div');
                el.id='__zeto_agent_lock';
                el.style.cssText='position:fixed;inset:0;z-index:2147483645;pointer-events:all;cursor:not-allowed;background:transparent;box-shadow:inset 0 0 0 3px #3b82f6,inset 0 0 22px rgba(59,130,246,0.55);';
                document.documentElement.appendChild(el);
              }}
              if(!document.getElementById('__zeto_agent_banner')){{
                var bn=document.createElement('div');
                bn.id='__zeto_agent_banner';
                bn.style.cssText='position:fixed;top:12px;left:50%;transform:translateX(-50%);z-index:2147483647;pointer-events:none;display:flex;align-items:center;gap:8px;padding:6px 14px;border-radius:999px;background:rgba(11,18,32,0.92);border:1px solid rgba(59,130,246,0.8);color:#f1f5f9;font:600 12px/1.2 -apple-system,BlinkMacSystemFont,Segoe UI,sans-serif;box-shadow:0 6px 22px rgba(0,0,0,0.35);white-space:nowrap;';
                var dot=document.createElement('span');
                dot.style.cssText='width:8px;height:8px;border-radius:999px;background:#3b82f6;box-shadow:0 0 10px #3b82f6;flex-shrink:0;';
                var tx=document.createElement('span');
                tx.textContent='Zeto is controlling your browser';
                bn.appendChild(dot);bn.appendChild(tx);
                document.documentElement.appendChild(bn);
              }}
              if(!document.getElementById('__zeto_agent_cursor')){{
                var sp=null;
                try{{ sp=JSON.parse(sessionStorage.getItem('__zeto_cursor_pos')||'null'); }}catch(e){{}}
                var p=window.__zetoCursorPos||sp||{saved_js}||{{x:Math.round(window.innerWidth*0.45),y:Math.round(window.innerHeight*0.35)}};
                window.__zetoCursorPos=p;
                var cur=document.createElement('div');
                cur.id='__zeto_agent_cursor';
                cur.style.cssText='position:fixed;top:0;left:0;z-index:2147483647;pointer-events:none;transition:transform 260ms cubic-bezier(0.22,1,0.36,1);will-change:transform;transform:translate('+p.x+'px,'+p.y+'px);';
                cur.innerHTML='{svg}';
                var cap=document.createElement('div');
                cap.id='__zeto_agent_cursor_label';
                cap.style.cssText='margin-top:4px;margin-left:10px;padding:4px 10px;border-radius:999px;background:rgba(11,18,32,0.92);border:1px solid rgba(59,130,246,0.75);color:#e2e8f0;font:500 11px/1.2 -apple-system,BlinkMacSystemFont,Segoe UI,sans-serif;max-width:240px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;box-shadow:0 4px 14px rgba(0,0,0,0.35);display:none;';
                cur.appendChild(cap);
                document.documentElement.appendChild(cur);
              }}
            }})();"##,
            saved_js = saved_js,
            svg = CURSOR_SVG,
        )
    } else {
        r##"(function(){
          var el=document.getElementById('__zeto_agent_lock');
          if(el) el.remove();
          var bn=document.getElementById('__zeto_agent_banner');
          if(bn) bn.remove();
          var cur=document.getElementById('__zeto_agent_cursor');
          if(cur) cur.remove();
          window.__zetoCursorPos=null;
          try{ sessionStorage.removeItem('__zeto_cursor_pos'); }catch(e){}
        })();"##
            .to_string()
    };
    let _ = wv.eval(&js);
    Ok(())
}

#[tauri::command]
fn inapp_browser_move_cursor(
    app: tauri::AppHandle,
    tab_id: String,
    x: Option<f64>,
    y: Option<f64>,
    selector: Option<String>,
    text: Option<String>,
    label: Option<String>,
    clicking: Option<bool>,
    perform_click: Option<bool>,
) -> Result<(), String> {
    let label_key = sanitize_tab_label(&tab_id);
    if let (Some(cx), Some(cy)) = (x, y) {
        if let Ok(mut map) = cursor_positions().lock() {
            map.insert(label_key.clone(), (cx, cy));
        }
    }
    let Some(wv) = app.get_webview(&label_key) else {
        return Ok(());
    };
    let sel_j = serde_json::to_string(&selector.unwrap_or_default()).unwrap_or_else(|_| "\"\"".into());
    let txt_j = serde_json::to_string(&text.unwrap_or_default()).unwrap_or_else(|_| "\"\"".into());
    let lbl_j = serde_json::to_string(&desktop_overlay::shorten_caption(&label.unwrap_or_default(), 48))
        .unwrap_or_else(|_| "\"\"".into());
    let x_js = x.map(|v| format!("{v}")).unwrap_or_else(|| "null".into());
    let y_js = y.map(|v| format!("{v}")).unwrap_or_else(|| "null".into());
    let click_js = if clicking.unwrap_or(false) { "true" } else { "false" };
    let do_click_js = if perform_click.unwrap_or(false) { "true" } else { "false" };

    let js = format!(
        r##"(function(){{
          var sp=null;
          try{{ sp=JSON.parse(sessionStorage.getItem('__zeto_cursor_pos')||'null'); }}catch(e){{}}
          var startPos=window.__zetoCursorPos||sp||{{x:Math.round(window.innerWidth*0.45),y:Math.round(window.innerHeight*0.35)}};
          var cur=document.getElementById('__zeto_agent_cursor');
          if(!cur){{
            cur=document.createElement('div');
            cur.id='__zeto_agent_cursor';
            cur.style.cssText='position:fixed;top:0;left:0;z-index:2147483647;pointer-events:none;transition:transform 260ms cubic-bezier(0.22,1,0.36,1);will-change:transform;transform:translate('+startPos.x+'px,'+startPos.y+'px);';
            cur.innerHTML='{svg}';
            var capNew=document.createElement('div');
            capNew.id='__zeto_agent_cursor_label';
            capNew.style.cssText='margin-top:4px;margin-left:10px;padding:4px 10px;border-radius:999px;background:rgba(11,18,32,0.92);border:1px solid rgba(59,130,246,0.75);color:#e2e8f0;font:500 11px/1.2 -apple-system,BlinkMacSystemFont,Segoe UI,sans-serif;max-width:240px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;box-shadow:0 4px 14px rgba(0,0,0,0.35);display:none;';
            cur.appendChild(capNew);
            document.documentElement.appendChild(cur);
          }}
          var cap=document.getElementById('__zeto_agent_cursor_label');
          var lblTxt={lbl_j};
          if(cap){{
            if(lblTxt){{ cap.textContent=lblTxt; cap.style.display='block'; }}
            else if(!cap.textContent){{ cap.style.display='none'; }}
          }}
          var tx={x_js}, ty={y_js};
          var sel={sel_j}, txt={txt_j}.trim().toLowerCase();
          var targetEl=null;
          if(sel){{ try{{ targetEl=document.querySelector(sel); }}catch(e){{}} }}
          if(!targetEl && txt){{
            var findBest=function(qs){{
              var list=document.querySelectorAll(qs);
              var exact=null, exactArea=Infinity, partial=null, partialArea=Infinity;
              for(var i=0;i<list.length;i++){{
                var c=list[i];
                var rc=c.getBoundingClientRect();
                if(rc.width<2||rc.height<2) continue;
                var cs=window.getComputedStyle(c);
                if(cs.visibility==='hidden'||cs.display==='none'||parseFloat(cs.opacity||'1')===0) continue;
                var t=(c.innerText||c.textContent||c.getAttribute('aria-label')||c.getAttribute('placeholder')||'').trim().replace(/\s+/g,' ').toLowerCase();
                if(!t) continue;
                var area=rc.width*rc.height;
                if(t===txt && area<exactArea){{ exact=c; exactArea=area; }}
                else if(t.indexOf(txt)>=0 && area<partialArea){{ partial=c; partialArea=area; }}
              }}
              return exact||partial;
            }};
            targetEl=findBest('a,button,input,textarea,select,[role="button"],[role="link"],[role="tab"],[role="menuitem"],summary')
              ||findBest('li,tr,[role="row"],[onclick],[tabindex]');
          }}
          if(targetEl && (tx===null || ty===null)){{
            var r=targetEl.getBoundingClientRect();
            if({do_click_js} && (r.top<0 || r.bottom>window.innerHeight)){{
              targetEl.scrollIntoView({{block:'center',inline:'center',behavior:'instant'}});
              r=targetEl.getBoundingClientRect();
            }}
            tx=Math.round(r.left+r.width/2);
            ty=Math.round(r.top+r.height/2);
          }}
          if(tx===null || ty===null){{
            tx=startPos.x;
            ty=startPos.y;
          }}
          window.__zetoCursorPos={{x:tx,y:ty}};
          try{{ sessionStorage.setItem('__zeto_cursor_pos',JSON.stringify({{x:tx,y:ty}})); }}catch(e){{}}
          cur.style.transform='translate('+tx+'px,'+ty+'px)';
          if({click_js}){{
            var rip=document.createElement('div');
            rip.style.cssText='position:fixed;left:'+(tx-14)+'px;top:'+(ty-14)+'px;width:28px;height:28px;border-radius:50%;border:2px solid #3b82f6;z-index:2147483646;pointer-events:none;opacity:0.95;transform:scale(0.4);transition:transform 360ms ease-out,opacity 360ms ease-out;';
            document.documentElement.appendChild(rip);
            requestAnimationFrame(function(){{ rip.style.transform='scale(1.6)'; rip.style.opacity='0'; }});
            setTimeout(function(){{ rip.remove(); }},400);
          }}
          if({do_click_js}){{
            setTimeout(function(){{
              var lk=document.getElementById('__zeto_agent_lock');
              var prevPe=lk?lk.style.pointerEvents:'';
              if(lk) lk.style.pointerEvents='none';
              try{{
                var el=targetEl||document.elementFromPoint(tx,ty);
                if(el){{
                  if(el.focus) try{{ el.focus({{preventScroll:true}}); }}catch(e){{}}
                  var opts={{bubbles:true,cancelable:true,clientX:tx,clientY:ty,view:window,button:0}};
                  el.dispatchEvent(new PointerEvent('pointerover',opts));
                  el.dispatchEvent(new MouseEvent('mouseover',opts));
                  el.dispatchEvent(new PointerEvent('pointerdown',opts));
                  el.dispatchEvent(new MouseEvent('mousedown',opts));
                  el.dispatchEvent(new PointerEvent('pointerup',opts));
                  el.dispatchEvent(new MouseEvent('mouseup',opts));
                  if(typeof el.click==='function') el.click();
                  else el.dispatchEvent(new MouseEvent('click',opts));
                }}
              }} finally {{
                if(lk) lk.style.pointerEvents=prevPe||'all';
              }}
            }}, 140);
          }}
        }})();"##,
        svg = CURSOR_SVG,
    );
    let _ = wv.eval(&js);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let web_only = std::env::args().any(|a| a == "--web-only")
        || matches!(std::env::var("ZETO_WEB_ONLY").as_deref(), Ok("1" | "true" | "yes"));

    if web_only {
        let zeto_db = ZetoDb::open(None).expect("Failed to initialize Zeto redb database");
        crash_report::install_panic_hook(zeto_db.clone());
        let preferred_port = std::env::var("ZET_OPERATOR_PORT")
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
            .or(Some(4201));
        let api_token = std::env::var("ZETO_API_TOKEN")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(server::generate_session_token);
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<u16, String>>(1);
        let tok_for_log = api_token.clone();
        std::thread::spawn(move || {
            if let Ok(Ok(port)) = ready_rx.recv_timeout(std::time::Duration::from_secs(10)) {
                eprintln!("[zeto] web-only API listening on http://127.0.0.1:{port} (token: {tok_for_log})");
            }
        });
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("Failed to create tokio runtime");
        rt.block_on(async move {
            server::start_embedded_server(zeto_db, preferred_port, api_token, ready_tx).await;
        });
        return;
    }

    let ctx = tauri::generate_context!();
    #[cfg(desktop)]
    let has_updater_plugin_conf = ctx.config().plugins.0.contains_key("updater");

    let mut builder = tauri::Builder::default();

    // Register single-instance guard FIRST so a second launch focuses the existing
    // window and exits cleanly BEFORE touching zeto.redb or binding any port.
    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
                if let Some(win) = app.get_window("main") {
                    let _ = win.unminimize();
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }))
            .plugin(tauri_plugin_process::init());
        if has_updater_plugin_conf {
            builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
        }
    }

    let api_runtime_state = ApiRuntimeState::default();
    let api_runtime_for_setup = api_runtime_state.clone();

    builder
        .manage(api_runtime_state)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            get_api_connection_info,
            window_minimize,
            window_toggle_maximize,
            window_is_maximized,
            window_close,
            open_agent_popup_window,
            inapp_browser_sync,
            inapp_browser_navigate,
            inapp_browser_nav,
            inapp_browser_close,
            inapp_browser_hide_all,
            inapp_browser_url,
            inapp_browser_set_agent_lock,
            inapp_browser_move_cursor,
            updater::updater_get_status,
            updater::updater_check,
            updater::updater_download_and_install,
            updater::updater_restart,
        ])
        .setup(move |app| {
            let zeto_db = ZetoDb::open(None)
                .map_err(|e| std::io::Error::other(format!("Failed to initialize Zeto redb database: {e}")))?;
            crash_report::install_panic_hook(zeto_db.clone());

            // Dynamic OS-assigned ephemeral port (127.0.0.1:0) by default so Zeto never
            // collides with another local service; ZET_OPERATOR_PORT can still override.
            let preferred_port = std::env::var("ZET_OPERATOR_PORT")
                .ok()
                .and_then(|s| s.parse::<u16>().ok());
            let api_token = server::generate_session_token();

            let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<u16, String>>(1);
            let server_db = zeto_db.clone();
            let server_token = api_token.clone();
            std::thread::spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                    .expect("Failed to create tokio runtime");
                rt.block_on(async move {
                    server::start_embedded_server(server_db, preferred_port, server_token, ready_tx).await;
                });
            });

            let bound_port = match ready_rx.recv_timeout(std::time::Duration::from_secs(10)) {
                Ok(Ok(port)) => port,
                Ok(Err(err)) => {
                    return Err(Box::new(std::io::Error::other(format!(
                        "Embedded API server failed to start: {err}"
                    ))));
                }
                Err(err) => {
                    return Err(Box::new(std::io::Error::other(format!(
                        "Timed out waiting for embedded API server startup: {err}"
                    ))));
                }
            };

            api_runtime_for_setup.set(ApiRuntimeConfig {
                port: bound_port,
                token: api_token,
            });

            if let Some(win) = app.get_window("main") {
                fit_main_window_to_work_area(&win);
                let _ = win.show();
                let _ = win.set_focus();
            }
            Ok(())
        })
        .run(ctx)
        .expect("Error while running Zeto desktop application");
}