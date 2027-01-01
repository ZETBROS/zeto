use super::*;

impl LlmService {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn execute_browser_tool(
        &self,
        name: &str,
        args: &Value,
        browser_enabled: bool,
        step_id: &str,
        started: Instant,
    ) -> (Value, Value) {
        match name {
            "browser_screenshot" => {
                if !browser_enabled {
                    let result = json!({ "ok": false, "error": "Browser skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "browser", "label": "Browser skill disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
                let live_url = self
                    .browser
                    .state_json()
                    .get("currentUrl")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let same_or_current = url.is_empty()
                    || (!live_url.is_empty()
                        && tauri::Url::parse(&live_url)
                            .ok()
                            .and_then(|a| {
                                tauri::Url::parse(url)
                                    .ok()
                                    .map(|b| a.host_str() == b.host_str())
                            })
                            .unwrap_or(false));
                let result = if same_or_current {
                    match self
                        .browser
                        .action_internal(&json!({ "action": "screenshot", "source": "agent" }))
                        .await
                    {
                        Ok(mut st) => {
                            if let Some(obj) = st.as_object_mut() {
                                obj.remove("screenshotDataUrl");
                            }
                            if st.get("filePath").and_then(|v| v.as_str()).is_some() {
                                st
                            } else {
                                skills::browser_screenshot(&self.db.artifacts_dir(), if url.is_empty() { &live_url } else { url })
                            }
                        }
                        Err(_) => skills::browser_screenshot(&self.db.artifacts_dir(), if url.is_empty() { &live_url } else { url }),
                    }
                } else {
                    skills::browser_screenshot(&self.db.artifacts_dir(), url)
                };
                let dur = format!("{}ms", started.elapsed().as_millis());
                let step = json!({
                    "id": step_id,
                    "kind": "browser",
                    "label": format!("Captured screenshot of {url}"),
                    "detail": result.get("filePath").and_then(|v| v.as_str()).unwrap_or(""),
                    "duration": dur
                });
                (result, step)
            }
            "browser_navigate" => {
                if !browser_enabled {
                    let result = json!({ "ok": false, "error": "Browser skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "browser", "label": "Browser skill disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                let raw_url = args.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
                let url_owned = if !raw_url.is_empty() && !raw_url.eq_ignore_ascii_case("about:blank") && !raw_url.contains("://") {
                    let host_part = raw_url.split(['/', '?', '#']).next().unwrap_or("");
                    let has_scheme = host_part
                        .split_once(':')
                        .map(|(l, r)| !l.is_empty() && !l.eq_ignore_ascii_case("localhost") && !r.chars().all(|c| c.is_ascii_digit()))
                        .unwrap_or(false);
                    if has_scheme {
                        raw_url.to_string()
                    } else if host_part.eq_ignore_ascii_case("localhost") || host_part.starts_with("localhost:") || host_part.starts_with("127.0.0.1") {
                        format!("http://{raw_url}")
                    } else {
                        format!("https://{raw_url}")
                    }
                } else {
                    raw_url.to_string()
                };
                let url = url_owned.as_str();
                if !url.is_empty() && !url.eq_ignore_ascii_case("about:blank") {
                    let nav_policy = crate::url_safety::UrlPolicy {
                        allow_loopback: true,
                        allow_private_ips: true,
                        allowed_domains: Vec::new(),
                        blocked_domains: Vec::new(),
                    };
                    if let Err(reason) = crate::url_safety::validate_outbound_url(url, &nav_policy) {
                        return (
                            json!({ "ok": false, "blocked": true, "target": "internal", "error": reason }),
                            json!({ "id": step_id, "kind": "browser", "label": "Blocked unsafe URL", "detail": reason, "duration": "0ms" }),
                        );
                    }
                }
                let new_tab = args.get("new_tab").and_then(|v| v.as_bool()).unwrap_or(false);
                let headless = args.get("headless").and_then(|v| v.as_bool()).unwrap_or(false);
                if !headless && !url.is_empty() && new_tab {
                    self.browser.set_preferred_url(Some(url.to_string()));
                    self.browser.wait_for_inapp_tab_url(url, 1800).await;
                }
                let result = match self.browser.navigate_internal(url, if headless { Some(true) } else { None }).await {
                    Ok(mut st) => {
                        if let Some(obj) = st.as_object_mut() {
                            obj.remove("screenshotDataUrl");
                            obj.insert("target".into(), json!("internal"));
                        }
                        st
                    }
                    Err(e) => json!({ "ok": false, "target": "internal", "error": e }),
                };
                let dur = format!("{}ms", started.elapsed().as_millis());
                let step = json!({
                    "id": step_id,
                    "kind": "browser",
                    "label": if new_tab { format!("Opened {url} in new tab") } else { format!("Opened {url}") },
                    "detail": result.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                    "duration": dur,
                    "url": result.get("currentUrl").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or(url),
                    "newTab": new_tab,
                    "headless": headless,
                    "openPanel": !headless
                });
                (result, step)
            }
            "browser_read" => {
                if !browser_enabled {
                    let result = json!({ "ok": false, "error": "Browser skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "browser", "label": "Browser skill disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                let result = match self.browser.read_internal_dom(45).await {
                    Ok(dom) => dom,
                    Err(e) => json!({ "ok": false, "target": "internal", "error": e }),
                };
                let dur = format!("{}ms", started.elapsed().as_millis());
                let step = json!({
                    "id": step_id,
                    "kind": "browser",
                    "label": "Read internal browser page",
                    "detail": result.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                    "duration": dur
                });
                (result, step)
            }
            "browser_snapshot" => {
                if !browser_enabled {
                    let result = json!({ "ok": false, "error": "Browser skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "browser", "label": "Browser skill disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                let max_refs = args.get("max_refs").and_then(|v| v.as_u64()).unwrap_or(100).clamp(10, 200) as usize;
                let result = match self.browser.snapshot_ax_tree(None, max_refs).await {
                    Ok(snap) => snap,
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let rc = result.get("refCount").and_then(|v| v.as_u64()).unwrap_or(0);
                let step = json!({
                    "id": step_id,
                    "kind": "browser",
                    "label": "Captured AXTree snapshot",
                    "detail": format!("{rc} refs"),
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "browser_network" => {
                if !browser_enabled {
                    let result = json!({ "ok": false, "error": "Browser skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "browser", "label": "Browser skill disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(40).clamp(1, 200) as usize;
                let _ = self.browser.ensure_monitor_for_tab(None).await;
                let result = self.browser.network_and_console(None, limit);
                let nc = result.get("networkCount").and_then(|v| v.as_u64()).unwrap_or(0);
                let cc = result.get("consoleCount").and_then(|v| v.as_u64()).unwrap_or(0);
                let step = json!({
                    "id": step_id,
                    "kind": "browser",
                    "label": "Read browser network & console",
                    "detail": format!("{nc} requests · {cc} logs"),
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "browser_select" => {
                if !browser_enabled {
                    let result = json!({ "ok": false, "error": "Browser skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "browser", "label": "Browser skill disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                let body = json!({
                    "action": "select",
                    "source": "agent",
                    "ref": args.get("ref").and_then(|v| v.as_str()).unwrap_or(""),
                    "selector": args.get("selector").and_then(|v| v.as_str()).unwrap_or(""),
                    "value": args.get("value").and_then(|v| v.as_str()).unwrap_or("")
                });
                let result = match self.browser.action_internal(&body).await {
                    Ok(mut st) => {
                        if let Some(obj) = st.as_object_mut() { obj.remove("screenshotDataUrl"); }
                        st
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let step = json!({
                    "id": step_id,
                    "kind": "browser",
                    "label": "Selected dropdown option",
                    "detail": args.get("value").and_then(|v| v.as_str()).unwrap_or(""),
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "browser_drag" => {
                if !browser_enabled {
                    let result = json!({ "ok": false, "error": "Browser skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "browser", "label": "Browser skill disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                let mut body = json!({ "action": "drag", "source": "agent" });
                if let Some(m) = body.as_object_mut() {
                    if let Some(v) = args.get("from_ref").or_else(|| args.get("fromRef")) { m.insert("fromRef".into(), v.clone()); }
                    if let Some(v) = args.get("to_ref").or_else(|| args.get("toRef")) { m.insert("toRef".into(), v.clone()); }
                    if let Some(v) = args.get("from_x").or_else(|| args.get("fromX")) { m.insert("fromX".into(), v.clone()); }
                    if let Some(v) = args.get("from_y").or_else(|| args.get("fromY")) { m.insert("fromY".into(), v.clone()); }
                    if let Some(v) = args.get("to_x").or_else(|| args.get("toX")) { m.insert("toX".into(), v.clone()); }
                    if let Some(v) = args.get("to_y").or_else(|| args.get("toY")) { m.insert("toY".into(), v.clone()); }
                    if let Some(v) = args.get("normalized") { m.insert("normalized".into(), v.clone()); }
                }
                let result = match self.browser.action_internal(&body).await {
                    Ok(mut st) => {
                        if let Some(obj) = st.as_object_mut() { obj.remove("screenshotDataUrl"); }
                        st
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let step = json!({
                    "id": step_id,
                    "kind": "browser",
                    "label": "Dragged in browser",
                    "detail": "",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "browser_wait" => {
                if !browser_enabled {
                    let result = json!({ "ok": false, "error": "Browser skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "browser", "label": "Browser skill disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                let ms = args.get("ms").and_then(|v| v.as_u64()).unwrap_or(1000).clamp(50, 10_000);
                let sel = args.get("selector").and_then(|v| v.as_str()).unwrap_or("");
                let body = json!({ "action": "wait", "source": "agent", "ms": ms, "selector": sel });
                let result = match self.browser.action_internal(&body).await {
                    Ok(mut st) => {
                        if let Some(obj) = st.as_object_mut() { obj.remove("screenshotDataUrl"); }
                        st
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                };
                let step = json!({
                    "id": step_id,
                    "kind": "browser",
                    "label": if sel.is_empty() { format!("Waited {ms}ms") } else { format!("Waited for {sel}") },
                    "detail": "",
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            "browser_click" => {
                if !browser_enabled {
                    let result = json!({ "ok": false, "error": "Browser skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "browser", "label": "Browser skill disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                let mut body = args.clone();
                if let Some(m) = body.as_object_mut() {
                    m.insert("action".into(), json!("click"));
                    m.insert("source".into(), json!("agent"));
                }
                let result = match self.browser.action_internal(&body).await {
                    Ok(mut st) => {
                        if let Some(obj) = st.as_object_mut() {
                            obj.remove("screenshotDataUrl");
                        }
                        st
                    }
                    Err(e) => json!({ "ok": false, "target": "internal", "error": e }),
                };
                let attached_9230 = self.browser.is_attached_to_inapp_webview();
                let dur = format!("{}ms", started.elapsed().as_millis());
                let label_hint = args
                    .get("text")
                    .or_else(|| args.get("ref"))
                    .or_else(|| args.get("selector"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("element");
                let mut step = json!({
                    "id": step_id,
                    "kind": "browser",
                    "label": format!("Clicked '{label_hint}'"),
                    "detail": result.get("currentUrl").and_then(|v| v.as_str()).unwrap_or(""),
                    "duration": dur,
                    "headless": false,
                    "openPanel": true
                });
                let cursor_lbl = {
                    let t = crate::desktop_overlay::current_thought();
                    if t.is_empty() {
                        format!("Clicking '{label_hint}'")
                    } else {
                        format!("Clicking '{label_hint}' · {t}")
                    }
                };
                if !attached_9230 {
                    step["cursor"] = json!({
                        "x": args.get("x"),
                        "y": args.get("y"),
                        "selector": args.get("selector"),
                        "text": args.get("text"),
                        "label": cursor_lbl,
                        "clicking": true,
                        "performClick": true
                    });
                } else if let (Some(cx), Some(cy)) = (result.get("clickedX"), result.get("clickedY")) {
                    step["cursor"] = json!({
                        "x": cx,
                        "y": cy,
                        "label": cursor_lbl,
                        "clicking": true,
                        "performClick": false
                    });
                }
                (result, step)
            }
            "browser_type" => {
                if !browser_enabled {
                    let result = json!({ "ok": false, "error": "Browser skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "browser", "label": "Browser skill disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                let text = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
                let body = json!({
                    "action": "type",
                    "source": "agent",
                    "text": text,
                    "ref": args.get("ref").and_then(|v| v.as_str()).unwrap_or(""),
                    "selector": args.get("selector").and_then(|v| v.as_str()).unwrap_or(""),
                    "clear": args.get("clear").and_then(|v| v.as_bool()).unwrap_or(false),
                    "pressEnter": args.get("press_enter").and_then(|v| v.as_bool()).unwrap_or(false)
                });
                let result = match self.browser.action_internal(&body).await {
                    Ok(mut st) => {
                        if let Some(obj) = st.as_object_mut() {
                            obj.remove("screenshotDataUrl");
                        }
                        st
                    }
                    Err(e) => json!({ "ok": false, "target": "internal", "error": e }),
                };
                let dur = format!("{}ms", started.elapsed().as_millis());
                let mut step = json!({
                    "id": step_id,
                    "kind": "browser",
                    "label": "Typed into browser",
                    "detail": "",
                    "duration": dur,
                    "headless": false,
                    "openPanel": true
                });
                if self.browser.is_attached_to_inapp_webview() {
                    if let (Some(cx), Some(cy)) = (result.get("clickedX"), result.get("clickedY")) {
                        let t = crate::desktop_overlay::current_thought();
                        let type_lbl = if t.is_empty() {
                            "Typing into browser".to_string()
                        } else {
                            format!("Typing · {t}")
                        };
                        step["cursor"] = json!({
                            "x": cx,
                            "y": cy,
                            "label": type_lbl,
                            "clicking": false,
                            "performClick": false
                        });
                    }
                }
                (result, step)
            }
            "browser_close" => {
                if !browser_enabled {
                    let result = json!({ "ok": false, "error": "Browser skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "browser", "label": "Browser skill disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                let all_tabs = args.get("all_tabs").and_then(|v| v.as_bool()).unwrap_or(true);
                let result = if all_tabs {
                    self.browser.close().await
                } else {
                    json!({ "ok": true, "closed": true, "allTabs": false })
                };
                let dur = format!("{}ms", started.elapsed().as_millis());
                let step = json!({
                    "id": step_id,
                    "kind": "browser",
                    "label": if all_tabs { "Closed browser" } else { "Closed browser tab" },
                    "detail": "",
                    "duration": dur,
                    "closeBrowser": true,
                    "allTabs": all_tabs
                });
                (result, step)
            }
            _ => unreachable!(),
        }
    }
}
