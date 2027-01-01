use super::cdp::{cdp_call, cdp_eval};
use super::{AxRefEntry, BrowserService, VIEWPORT_HEIGHT, VIEWPORT_WIDTH};
use serde_json::{json, Value};
use std::time::Duration;

impl BrowserService {
    fn lookup_ax_ref(&self, tab_id: Option<&str>, selector_or_ref: &str) -> Option<AxRefEntry> {
        let key = selector_or_ref
            .trim()
            .strip_prefix("ref=")
            .unwrap_or_else(|| selector_or_ref.trim());
        if !key.starts_with('e') || key.len() < 2 || !key[1..].chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tid) = tab_id.filter(|s| !s.is_empty()) {
            if let Some(ts) = g.tabs.get(tid) {
                return ts.ax_refs.get(key).cloned();
            }
        }
        g.default_ax_refs.get(key).cloned()
    }

    async fn resolve_ax_ref_center(
        &self,
        ws_url: &str,
        backend_node_id: i64,
    ) -> Result<(f64, f64, String), String> {
        let resolved = cdp_call(
            ws_url,
            "DOM.resolveNode",
            json!({ "backendNodeId": backend_node_id }),
        )
        .await?;
        let object_id = resolved
            .pointer("/object/objectId")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Could not resolve AX ref node in DOM".to_string())?
            .to_string();
        let rect_res = cdp_call(
            ws_url,
            "Runtime.callFunctionOn",
            json!({
                "objectId": object_id,
                "functionDeclaration": "function(){ this.scrollIntoView({block:'center',inline:'center'}); const r = this.getBoundingClientRect(); return JSON.stringify({x: r.left + r.width/2, y: r.top + r.height/2}); }",
                "returnByValue": true
            }),
        )
        .await?;
        let rect_str = rect_res
            .pointer("/result/value")
            .and_then(|v| v.as_str())
            .unwrap_or("{}");
        let rect: Value = serde_json::from_str(rect_str).unwrap_or_else(|_| json!({}));
        let x = rect.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let y = rect.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
        Ok((x, y, object_id))
    }

    pub async fn action_internal(&self, body: &Value) -> Result<Value, String> {
        let source = body.get("source").and_then(|v| v.as_str()).unwrap_or("user");
        if source.eq_ignore_ascii_case("agent") {
            let allowed = self.inner.lock().unwrap_or_else(|e| e.into_inner()).agent_control;
            if !allowed {
                return Err(
                    "Browser is paused under human takeover. Click 'Resume Agent' to allow agent actions."
                        .to_string(),
                );
            }
        }

        let req_tab_id = body.get("tabId").and_then(|v| v.as_str());
        let (resolved_tid, ws_url) = self.ensure_tab_ws_url(req_tab_id).await?;
        self.spawn_tab_monitor(resolved_tid.as_deref(), ws_url.clone());

        let action = body.get("action").and_then(|v| v.as_str()).unwrap_or("");
        let mut fast_interactive = false;
        let mut clicked_pt: Option<(f64, f64)> = None;

        if action == "clearLogs" {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(tid) = resolved_tid.as_deref() {
                if let Some(ts) = g.tabs.get_mut(tid) {
                    ts.network_logs.clear();
                    ts.console_logs.clear();
                }
            } else {
                g.default_network_logs.clear();
                g.default_console_logs.clear();
            }
            return Ok(self.state_json_for_tab(resolved_tid.as_deref()));
        }

        // Temporarily drop the user-input lock shield so CDP agent clicks/typing hit the real DOM element underneath
        let bypass_lock = matches!(action, "click" | "pointer" | "type" | "hover" | "drag" | "scroll" | "select");
        if bypass_lock {
            let _ = cdp_eval(
                &ws_url,
                "var _zl=document.getElementById('__zeto_agent_lock');if(_zl)_zl.style.pointerEvents='none';",
            )
            .await;
        }
        let restore_lock_js =
            "var _zl=document.getElementById('__zeto_agent_lock');if(_zl)_zl.style.pointerEvents='all';";

        let action_res: Result<(), String> = async {
        match action {
            "pointer" => {
                fast_interactive = true;
                let phase = body.get("phase").and_then(|v| v.as_str()).unwrap_or("move");
                let normalized = body
                    .get("normalized")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let (x, y) = resolve_coords(
                    body.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    body.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    normalized,
                );
                let button = body.get("button").and_then(|v| v.as_str()).unwrap_or("left");
                let click_count = body
                    .get("clickCount")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(1);
                match phase {
                    "down" => {
                        let _ = cdp_call(
                            &ws_url,
                            "Input.dispatchMouseEvent",
                            json!({ "type": "mousePressed", "x": x, "y": y, "button": button, "clickCount": click_count }),
                        )
                        .await;
                    }
                    "up" => {
                        let _ = cdp_call(
                            &ws_url,
                            "Input.dispatchMouseEvent",
                            json!({ "type": "mouseReleased", "x": x, "y": y, "button": button, "clickCount": click_count }),
                        )
                        .await;
                    }
                    "wheel" => {
                        let dx = body
                            .get("dx")
                            .or_else(|| body.get("deltaX"))
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0);
                        let dy = body
                            .get("dy")
                            .or_else(|| body.get("deltaY"))
                            .and_then(|v| v.as_f64())
                            .unwrap_or(120.0);
                        let _ = cdp_call(
                            &ws_url,
                            "Input.dispatchMouseEvent",
                            json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": dx, "deltaY": dy }),
                        )
                        .await;
                    }
                    _ => {
                        let _ = cdp_call(
                            &ws_url,
                            "Input.dispatchMouseEvent",
                            json!({ "type": "mouseMoved", "x": x, "y": y }),
                        )
                        .await;
                    }
                }
            }
            "key" | "press" => {
                fast_interactive = true;
                let key = body.get("key").and_then(|v| v.as_str()).unwrap_or("");
                let code = body.get("code").and_then(|v| v.as_str()).unwrap_or("");
                let modifiers = body.get("modifiers").and_then(|v| v.as_i64()).unwrap_or(0);
                if !key.is_empty() {
                    let vk = key_to_vk(key);
                    let text_val = if key.chars().count() == 1 && modifiers == 0 {
                        Some(key.to_string())
                    } else if key == "Enter" {
                        Some("\r".to_string())
                    } else {
                        None
                    };
                    let mut down = json!({
                        "type": if text_val.is_some() { "keyDown" } else { "rawKeyDown" },
                        "key": key,
                        "windowsVirtualKeyCode": vk,
                        "nativeVirtualKeyCode": vk,
                        "modifiers": modifiers
                    });
                    if !code.is_empty() {
                        down["code"] = json!(code);
                    }
                    if let Some(t) = &text_val {
                        down["text"] = json!(t);
                        down["unmodifiedText"] = json!(t);
                    }
                    let mut up = json!({
                        "type": "keyUp",
                        "key": key,
                        "windowsVirtualKeyCode": vk,
                        "nativeVirtualKeyCode": vk,
                        "modifiers": modifiers
                    });
                    if !code.is_empty() {
                        up["code"] = json!(code);
                    }
                    let _ = cdp_call(&ws_url, "Input.dispatchKeyEvent", down).await;
                    let _ = cdp_call(&ws_url, "Input.dispatchKeyEvent", up).await;
                }
            }
            "click" => {
                let button = body.get("button").and_then(|v| v.as_str()).unwrap_or("left");
                let click_count = body
                    .get("clickCount")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(1);
                let normalized = body
                    .get("normalized")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if let (Some(rx), Some(ry)) = (
                    body.get("x").and_then(|v| v.as_f64()),
                    body.get("y").and_then(|v| v.as_f64()),
                ) {
                    let (x, y) = resolve_coords(rx, ry, normalized);
                    clicked_pt = Some((x, y));
                    let _ = cdp_call(
                        &ws_url,
                        "Input.dispatchMouseEvent",
                        json!({ "type": "mouseMoved", "x": x, "y": y }),
                    )
                    .await;
                    let _ = cdp_call(
                        &ws_url,
                        "Input.dispatchMouseEvent",
                        json!({ "type": "mousePressed", "x": x, "y": y, "button": button, "clickCount": click_count }),
                    )
                    .await;
                    let _ = cdp_call(
                        &ws_url,
                        "Input.dispatchMouseEvent",
                        json!({ "type": "mouseReleased", "x": x, "y": y, "button": button, "clickCount": click_count }),
                    )
                    .await;
                    if source != "agent" {
                        fast_interactive = true;
                    }
                } else {
                    let sel = body
                        .get("ref")
                        .or_else(|| body.get("selector"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if let Some(ax_entry) = self.lookup_ax_ref(resolved_tid.as_deref(), sel) {
                        let (x, y, _) = match self
                            .resolve_ax_ref_center(&ws_url, ax_entry.backend_dom_node_id)
                            .await
                        {
                            Ok(v) => v,
                            Err(e) => {
                                let _ = cdp_eval(
                                    &ws_url,
                                    "var _zl=document.getElementById('__zeto_agent_lock');if(_zl)_zl.style.pointerEvents='all';",
                                )
                                .await;
                                return Err(e);
                            }
                        };
                        clicked_pt = Some((x, y));
                        let _ = cdp_call(
                            &ws_url,
                            "Input.dispatchMouseEvent",
                            json!({ "type": "mouseMoved", "x": x, "y": y }),
                        )
                        .await;
                        let _ = cdp_call(
                            &ws_url,
                            "Input.dispatchMouseEvent",
                            json!({ "type": "mousePressed", "x": x, "y": y, "button": button, "clickCount": click_count }),
                        )
                        .await;
                        let _ = cdp_call(
                            &ws_url,
                            "Input.dispatchMouseEvent",
                            json!({ "type": "mouseReleased", "x": x, "y": y, "button": button, "clickCount": click_count }),
                        )
                        .await;
                    } else {
                        let txt = body.get("text").and_then(|v| v.as_str()).unwrap_or("");
                        let js = format!(
                            r#"(function(){{
                              let el = null;
                              const sel = {sel_j};
                              const txt = {txt_j}.trim().replace(/\s+/g, ' ').toLowerCase();
                              if (sel) {{
                                try {{ el = document.querySelector(sel); }} catch (e) {{}}
                              }}
                              const findBest = (qs) => {{
                                const all = document.querySelectorAll(qs);
                                let exact = null, exactArea = Infinity, partial = null, partialArea = Infinity;
                                for (const c of all) {{
                                  const rc = c.getBoundingClientRect();
                                  if (rc.width < 2 || rc.height < 2) continue;
                                  const cs = window.getComputedStyle(c);
                                  if (cs.visibility === 'hidden' || cs.display === 'none' || parseFloat(cs.opacity || '1') === 0) continue;
                                  const t = (c.innerText || c.textContent || c.getAttribute('aria-label') || c.getAttribute('placeholder') || '').trim().replace(/\s+/g, ' ').toLowerCase();
                                  if (!t) continue;
                                  const area = rc.width * rc.height;
                                  if (t === txt && area < exactArea) {{ exact = c; exactArea = area; }}
                                  else if (t.includes(txt) && area < partialArea) {{ partial = c; partialArea = area; }}
                                }}
                                return exact || partial;
                              }};
                              if (!el && txt) {{
                                el = findBest('a,button,input,textarea,select,[role="button"],[role="link"],[role="tab"],[role="menuitem"],summary')
                                  || findBest('li,tr,[role="row"],[onclick],[tabindex]');
                              }}
                              if (!el) return JSON.stringify({{ status: 'NOT_FOUND' }});
                              let r = el.getBoundingClientRect();
                              if (r.top < 0 || r.bottom > window.innerHeight || r.left < 0 || r.right > window.innerWidth) {{
                                el.scrollIntoView({{ block: 'center', inline: 'center', behavior: 'instant' }});
                                r = el.getBoundingClientRect();
                              }}
                              const cx = Math.round(r.left + r.width / 2);
                              const cy = Math.round(r.top + r.height / 2);
                              const topEl = document.elementFromPoint(cx, cy);
                              const occluded = !(topEl && (topEl === el || el.contains(topEl) || topEl.contains(el)));
                              if (occluded) {{
                                if (el.focus) try {{ el.focus({{ preventScroll: true }}); }} catch (e) {{}}
                                if (typeof el.click === 'function') el.click();
                                else el.dispatchEvent(new MouseEvent('click', {{ bubbles: true, cancelable: true, clientX: cx, clientY: cy, view: window }}));
                                return JSON.stringify({{ status: 'CLICKED_JS', x: cx, y: cy }});
                              }}
                              return JSON.stringify({{ status: 'READY', x: cx, y: cy }});
                            }})()"#,
                            sel_j = serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".into()),
                            txt_j = serde_json::to_string(txt).unwrap_or_else(|_| "\"\"".into()),
                        );
                        let raw = match cdp_eval(&ws_url, &js).await {
                            Ok(v) => v,
                            Err(e) => {
                                let _ = cdp_eval(
                                    &ws_url,
                                    "var _zl=document.getElementById('__zeto_agent_lock');if(_zl)_zl.style.pointerEvents='all';",
                                )
                                .await;
                                return Err(e);
                            }
                        };
                        let parsed = serde_json::from_str::<Value>(&raw).unwrap_or_default();
                        let status = parsed.get("status").and_then(|v| v.as_str()).unwrap_or("NOT_FOUND");
                        if status == "NOT_FOUND" {
                            let _ = cdp_eval(
                                &ws_url,
                                "var _zl=document.getElementById('__zeto_agent_lock');if(_zl)_zl.style.pointerEvents='all';",
                            )
                            .await;
                            return Err(
                                "Could not find matching element to click in browser.".to_string()
                            );
                        }
                        if let (Some(cx), Some(cy)) = (
                            parsed.get("x").and_then(|v| v.as_f64()),
                            parsed.get("y").and_then(|v| v.as_f64()),
                        ) {
                            clicked_pt = Some((cx, cy));
                            if status == "READY" {
                                let _ = cdp_call(
                                    &ws_url,
                                    "Input.dispatchMouseEvent",
                                    json!({ "type": "mouseMoved", "x": cx, "y": cy }),
                                )
                                .await;
                                let _ = cdp_call(
                                    &ws_url,
                                    "Input.dispatchMouseEvent",
                                    json!({ "type": "mousePressed", "x": cx, "y": cy, "button": button, "clickCount": click_count }),
                                )
                                .await;
                                let _ = cdp_call(
                                    &ws_url,
                                    "Input.dispatchMouseEvent",
                                    json!({ "type": "mouseReleased", "x": cx, "y": cy, "button": button, "clickCount": click_count }),
                                )
                                .await;
                            }
                        }
                    }
                }
                if !fast_interactive {
                    tokio::time::sleep(Duration::from_millis(450)).await;
                }
            }
            "type" => {
                let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("");
                let sel = body
                    .get("ref")
                    .or_else(|| body.get("selector"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let clear = body.get("clear").and_then(|v| v.as_bool()).unwrap_or(false);
                if !sel.is_empty() {
                    if let Some(ax_entry) = self.lookup_ax_ref(resolved_tid.as_deref(), sel) {
                        if let Ok((x, y, object_id)) = self
                            .resolve_ax_ref_center(&ws_url, ax_entry.backend_dom_node_id)
                            .await
                        {
                            clicked_pt = Some((x, y));
                            let _ = cdp_call(
                                &ws_url,
                                "Input.dispatchMouseEvent",
                                json!({ "type": "mouseMoved", "x": x, "y": y }),
                            )
                            .await;
                            let _ = cdp_call(
                                &ws_url,
                                "Input.dispatchMouseEvent",
                                json!({ "type": "mousePressed", "x": x, "y": y, "button": "left", "clickCount": 1 }),
                            )
                            .await;
                            let _ = cdp_call(
                                &ws_url,
                                "Input.dispatchMouseEvent",
                                json!({ "type": "mouseReleased", "x": x, "y": y, "button": "left", "clickCount": 1 }),
                            )
                            .await;
                            let _ = cdp_call(
                                &ws_url,
                                "Runtime.callFunctionOn",
                                json!({
                                    "objectId": object_id,
                                    "functionDeclaration": "function(){ window.__zetoTypeTarget = this; this.focus(); }"
                                }),
                            )
                            .await;
                        }
                    } else {
                        let js = format!(
                            r#"(function(){{
                              const sel = {sel_j}.trim();
                              let el = null;
                              if (sel) {{
                                try {{ el = document.querySelector(sel); }} catch (e) {{}}
                              }}
                              if (!el && sel) {{
                                const q = sel.toLowerCase();
                                const fields = document.querySelectorAll('textarea,input:not([type="hidden"]):not([type="checkbox"]):not([type="radio"]):not([type="submit"]):not([type="button"]),[contenteditable="true"],[role="textbox"]');
                                for (const f of fields) {{
                                  const r = f.getBoundingClientRect();
                                  if (r.width < 2 || r.height < 2) continue;
                                  const lbl = (f.id && document.querySelector('label[for="'+CSS.escape(f.id)+'"]')?.innerText) || '';
                                  const hay = [f.getAttribute('placeholder'), f.getAttribute('aria-label'), f.getAttribute('name'), lbl].filter(Boolean).join(' ').toLowerCase();
                                  if (hay.includes(q)) {{ el = f; break; }}
                                }}
                              }}
                              if (!el) return JSON.stringify({{ found: false }});
                              let r = el.getBoundingClientRect();
                              if (r.top < 0 || r.bottom > window.innerHeight) {{
                                el.scrollIntoView({{ block: 'center', behavior: 'instant' }});
                                r = el.getBoundingClientRect();
                              }}
                              window.__zetoTypeTarget = el;
                              el.focus();
                              return JSON.stringify({{ found: true, x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) }});
                            }})()"#,
                            sel_j = serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".into()),
                        );
                        if let Ok(raw) = cdp_eval(&ws_url, &js).await {
                            if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                                if let (Some(cx), Some(cy)) = (
                                    v.get("x").and_then(|n| n.as_f64()),
                                    v.get("y").and_then(|n| n.as_f64()),
                                ) {
                                    clicked_pt = Some((cx, cy));
                                    let _ = cdp_call(
                                        &ws_url,
                                        "Input.dispatchMouseEvent",
                                        json!({ "type": "mouseMoved", "x": cx, "y": cy }),
                                    )
                                    .await;
                                    let _ = cdp_call(
                                        &ws_url,
                                        "Input.dispatchMouseEvent",
                                        json!({ "type": "mousePressed", "x": cx, "y": cy, "button": "left", "clickCount": 1 }),
                                    )
                                    .await;
                                    let _ = cdp_call(
                                        &ws_url,
                                        "Input.dispatchMouseEvent",
                                        json!({ "type": "mouseReleased", "x": cx, "y": cy, "button": "left", "clickCount": 1 }),
                                    )
                                    .await;
                                }
                            }
                        }
                    }
                } else {
                    let _ = cdp_eval(
                        &ws_url,
                        "(function(){ const a = document.activeElement; if (a && (a.tagName==='INPUT'||a.tagName==='TEXTAREA'||a.isContentEditable||a.getAttribute('role')==='textbox')) { window.__zetoTypeTarget = a; } })()",
                    )
                    .await;
                }

                let read_val_js = "(function(){ const el = window.__zetoTypeTarget || document.activeElement; if (!el) return ''; if (el.tagName==='INPUT'||el.tagName==='TEXTAREA') return el.value||''; if (el.isContentEditable||el.getAttribute('role')==='textbox') return el.innerText||''; return ''; })()";
                if clear {
                    let clear_js = r#"(function(){
                      const el = window.__zetoTypeTarget || document.activeElement;
                      if (!el) return;
                      el.focus();
                      if (el.tagName === 'TEXTAREA' || el.tagName === 'INPUT') {
                        const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
                        const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
                        if (setter) setter.call(el, ''); else el.value = '';
                        el.dispatchEvent(new Event('input', { bubbles: true }));
                      } else if (el.isContentEditable || el.getAttribute('role') === 'textbox') {
                        el.textContent = '';
                        el.dispatchEvent(new Event('input', { bubbles: true }));
                      }
                    })()"#;
                    let _ = cdp_eval(&ws_url, clear_js).await;
                }
                let before_val = cdp_eval(&ws_url, read_val_js).await.unwrap_or_default();
                let _ = cdp_call(&ws_url, "Input.insertText", json!({ "text": text })).await;
                tokio::time::sleep(Duration::from_millis(60)).await;
                let after_val = cdp_eval(&ws_url, read_val_js).await.unwrap_or_default();

                if !text.is_empty() && after_val == before_val {
                    let fallback_js = format!(
                        r#"(function(){{
                          const txt = {txt_j};
                          let el = window.__zetoTypeTarget || document.activeElement;
                          if (!el || !(el.tagName==='INPUT'||el.tagName==='TEXTAREA'||el.isContentEditable||el.getAttribute('role')==='textbox')) {{
                            el = document.querySelector('textarea:not([disabled]), [contenteditable="true"], [role="textbox"], input[type="text"]:not([disabled]), input[type="search"]:not([disabled]), input[type="email"]:not([disabled])');
                          }}
                          if (!el) return 'NO_INPUT';
                          el.focus();
                          if (el.tagName === 'TEXTAREA' || el.tagName === 'INPUT') {{
                            const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
                            const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
                            const nextVal = (el.value || '') + txt;
                            if (setter) setter.call(el, nextVal); else el.value = nextVal;
                            el.dispatchEvent(new InputEvent('input', {{ bubbles: true, inputType: 'insertText', data: txt }}));
                            el.dispatchEvent(new Event('change', {{ bubbles: true }}));
                            return 'OK';
                          }}
                          if (el.isContentEditable || el.getAttribute('role') === 'textbox') {{
                            const ok = document.execCommand && document.execCommand('insertText', false, txt);
                            if (!ok) {{
                              el.textContent = (el.textContent || '') + txt;
                              el.dispatchEvent(new InputEvent('input', {{ bubbles: true, inputType: 'insertText', data: txt }}));
                            }}
                            return 'OK';
                          }}
                          return 'NO_INPUT';
                        }})()"#,
                        txt_j = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into()),
                    );
                    let fb = cdp_eval(&ws_url, &fallback_js).await.unwrap_or_default();
                    if fb == "NO_INPUT" {
                        let _ = cdp_eval(
                            &ws_url,
                            "var _zl=document.getElementById('__zeto_agent_lock');if(_zl)_zl.style.pointerEvents='all';",
                        )
                        .await;
                        return Err("Could not find a focused or matching editable input field to type into.".to_string());
                    }
                }

                let _ = cdp_eval(&ws_url, "window.__zetoTypeTarget = null;").await;
                let press_enter = body
                    .get("pressEnter")
                    .or_else(|| body.get("submit"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if press_enter {
                    let _ = cdp_call(
                        &ws_url,
                        "Input.dispatchKeyEvent",
                        json!({ "type": "keyDown", "key": "Enter", "windowsVirtualKeyCode": 13, "text": "\r" }),
                    )
                    .await;
                    let _ = cdp_call(
                        &ws_url,
                        "Input.dispatchKeyEvent",
                        json!({ "type": "keyUp", "key": "Enter", "windowsVirtualKeyCode": 13 }),
                    )
                    .await;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            "select" => {
                let sel = body
                    .get("ref")
                    .or_else(|| body.get("selector"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let value = body.get("value").and_then(|v| v.as_str()).unwrap_or("");
                if let Some(ax_entry) = self.lookup_ax_ref(resolved_tid.as_deref(), sel) {
                    let (_, _, object_id) = self
                        .resolve_ax_ref_center(&ws_url, ax_entry.backend_dom_node_id)
                        .await?;
                    let _ = cdp_call(
                        &ws_url,
                        "Runtime.callFunctionOn",
                        json!({
                            "objectId": object_id,
                            "arguments": [{ "value": value }],
                            "functionDeclaration": "function(v){ this.value = v; this.dispatchEvent(new Event('input',{bubbles:true})); this.dispatchEvent(new Event('change',{bubbles:true})); }"
                        }),
                    )
                    .await;
                } else if !sel.is_empty() {
                    let js = format!(
                        "(function(){{ const el = document.querySelector({sel_j}); if (!el) return 'NOT_FOUND'; el.value = {val_j}; el.dispatchEvent(new Event('input',{{bubbles:true}})); el.dispatchEvent(new Event('change',{{bubbles:true}})); return 'OK'; }})()",
                        sel_j = serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".into()),
                        val_j = serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into()),
                    );
                    let res = cdp_eval(&ws_url, &js).await?;
                    if res == "NOT_FOUND" {
                        return Err(format!("Select element not found: {sel}"));
                    }
                }
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            "drag" => {
                let normalized = body
                    .get("normalized")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let from = if let (Some(fx), Some(fy)) = (
                    body.get("fromX").and_then(|v| v.as_f64()),
                    body.get("fromY").and_then(|v| v.as_f64()),
                ) {
                    resolve_coords(fx, fy, normalized)
                } else if let Some(fs) = body
                    .get("fromRef")
                    .or_else(|| body.get("fromSelector"))
                    .and_then(|v| v.as_str())
                {
                    if let Some(ax) = self.lookup_ax_ref(resolved_tid.as_deref(), fs) {
                        let (x, y, _) = self
                            .resolve_ax_ref_center(&ws_url, ax.backend_dom_node_id)
                            .await?;
                        (x, y)
                    } else {
                        return Err(format!("Unsupported drag source: {fs}"));
                    }
                } else {
                    return Err("drag requires fromX/fromY or fromRef".to_string());
                };
                let to = if let (Some(tx), Some(ty)) = (
                    body.get("toX").and_then(|v| v.as_f64()),
                    body.get("toY").and_then(|v| v.as_f64()),
                ) {
                    resolve_coords(tx, ty, normalized)
                } else if let Some(ts) = body
                    .get("toRef")
                    .or_else(|| body.get("toSelector"))
                    .and_then(|v| v.as_str())
                {
                    if let Some(ax) = self.lookup_ax_ref(resolved_tid.as_deref(), ts) {
                        let (x, y, _) = self
                            .resolve_ax_ref_center(&ws_url, ax.backend_dom_node_id)
                            .await?;
                        (x, y)
                    } else {
                        return Err(format!("Unsupported drag target: {ts}"));
                    }
                } else {
                    return Err("drag requires toX/toY or toRef".to_string());
                };
                let _ = cdp_call(
                    &ws_url,
                    "Input.dispatchMouseEvent",
                    json!({ "type": "mouseMoved", "x": from.0, "y": from.1 }),
                )
                .await;
                let _ = cdp_call(
                    &ws_url,
                    "Input.dispatchMouseEvent",
                    json!({ "type": "mousePressed", "x": from.0, "y": from.1, "button": "left", "clickCount": 1 }),
                )
                .await;
                for step in 1..=6 {
                    let t = (step as f64) / 6.0;
                    let mx = from.0 + (to.0 - from.0) * t;
                    let my = from.1 + (to.1 - from.1) * t;
                    let _ = cdp_call(
                        &ws_url,
                        "Input.dispatchMouseEvent",
                        json!({ "type": "mouseMoved", "x": mx, "y": my, "buttons": 1 }),
                    )
                    .await;
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                let _ = cdp_call(
                    &ws_url,
                    "Input.dispatchMouseEvent",
                    json!({ "type": "mouseReleased", "x": to.0, "y": to.1, "button": "left", "clickCount": 1 }),
                )
                .await;
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            "wait" => {
                let ms = body
                    .get("ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(500)
                    .clamp(50, 10_000);
                if let Some(sel) = body
                    .get("selector")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    let deadline = tokio::time::Instant::now() + Duration::from_millis(ms);
                    let js = format!(
                        "Boolean(document.querySelector({})) ? 'FOUND' : 'WAIT'",
                        serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".into())
                    );
                    while tokio::time::Instant::now() < deadline {
                        if let Ok(r) = cdp_eval(&ws_url, &js).await {
                            if r == "FOUND" {
                                break;
                            }
                        }
                        tokio::time::sleep(Duration::from_millis(150)).await;
                    }
                } else {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                }
            }
            "scroll" => {
                let dx = body
                    .get("dx")
                    .or_else(|| body.get("deltaX"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                let dy = body
                    .get("dy")
                    .or_else(|| body.get("deltaY"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(500);
                let _ = cdp_eval(&ws_url, &format!("window.scrollBy({dx}, {dy})")).await;
                if source != "agent" {
                    fast_interactive = true;
                } else {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
            }
            "back" => {
                let _ = cdp_eval(&ws_url, "history.back()").await;
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            "forward" => {
                let _ = cdp_eval(&ws_url, "history.forward()").await;
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            "reload" => {
                let _ = cdp_call(&ws_url, "Page.reload", json!({})).await;
                tokio::time::sleep(Duration::from_millis(750)).await;
            }
            "screenshot" => {}
            _ => {}
        }
        Ok(())
        }
        .await;

        if bypass_lock {
            let _ = cdp_eval(&ws_url, restore_lock_js).await;
        }
        action_res?;

        let scroll_info = cdp_eval(
            &ws_url,
            "JSON.stringify({scrollY:Math.round(window.scrollY||0),href:location.href})",
        )
        .await
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok());

        let is_streaming = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(tid) = resolved_tid.as_deref() {
                g.tabs.get(tid).map(|t| t.streaming).unwrap_or(false)
            } else {
                g.streaming
            }
        };

        if fast_interactive && is_streaming {
            return Ok(self.state_json_for_tab(resolved_tid.as_deref()));
        }

        let saved = self
            .refresh_tab_snapshot(resolved_tid.as_deref(), &ws_url)
            .await?;
        let mut st = self.state_json_for_tab(resolved_tid.as_deref());
        if let Some(obj) = st.as_object_mut() {
            if let Some(fp) = saved {
                obj.insert("filePath".into(), json!(fp));
            }
            if let Some((cx, cy)) = clicked_pt {
                obj.insert("clickedX".into(), json!(cx.round()));
                obj.insert("clickedY".into(), json!(cy.round()));
            }
            if let Some(si) = scroll_info {
                if let Some(sy) = si.get("scrollY") {
                    obj.insert("scrollY".into(), sy.clone());
                }
                if let Some(hr) = si.get("href").and_then(|v| v.as_str()) {
                    obj.insert("currentUrl".into(), json!(hr));
                }
            }
        }
        Ok(st)
    }
}

pub(super) fn resolve_coords(x: f64, y: f64, normalized: bool) -> (f64, f64) {
    if normalized {
        (
            (x.clamp(0.0, 1.0) * VIEWPORT_WIDTH).round(),
            (y.clamp(0.0, 1.0) * VIEWPORT_HEIGHT).round(),
        )
    } else {
        (x, y)
    }
}

pub(super) fn key_to_vk(key: &str) -> i64 {
    match key {
        "Backspace" => 8,
        "Tab" => 9,
        "Enter" => 13,
        "Shift" => 16,
        "Control" => 17,
        "Alt" => 18,
        "Escape" => 27,
        " " | "Space" => 32,
        "PageUp" => 33,
        "PageDown" => 34,
        "End" => 35,
        "Home" => 36,
        "ArrowLeft" => 37,
        "ArrowUp" => 38,
        "ArrowRight" => 39,
        "ArrowDown" => 40,
        "Delete" => 46,
        k if k.len() == 1 => {
            let b = k.as_bytes()[0].to_ascii_uppercase();
            b as i64
        }
        _ => 0,
    }
}
