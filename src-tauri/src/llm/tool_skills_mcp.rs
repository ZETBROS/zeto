use super::*;

impl LlmService {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn execute_skills_mcp_and_meta_tool(
        &self,
        name: &str,
        args: &Value,
        chat_id: &str,
        _groupie_id: Option<&str>,
        workspace_path: Option<&str>,
        permission_level: &str,
        browser_enabled: bool,
        computer_enabled: bool,
        step_id: &str,
        started: Instant,
    ) -> (Value, Value) {
        match name {
            "list_skills" => {
                let list = skills::list_all_skills_summary(&self.db);
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": "Listed skills",
                    "detail": format!("{} available skill(s)", list.len()),
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (json!({ "ok": true, "skills": list }), step)
            }
            "create_skill_from_file" => {
                let fp = args.get("file_path").or_else(|| args.get("filePath")).or_else(|| args.get("path")).and_then(|v| v.as_str()).unwrap_or("");
                let perm = crate::permissions::PermissionLevel::parse(permission_level);
                if let Err(reason) = crate::permissions::check_read_path(std::path::Path::new(fp), workspace_path, perm) {
                    let step = json!({ "id": step_id, "kind": "tool", "label": "Blocked: create_skill_from_file", "detail": reason.clone(), "duration": format!("{}ms", started.elapsed().as_millis()) });
                    return (json!({ "ok": false, "blocked": true, "error": reason }), step);
                }
                let name = args.get("name").and_then(|v| v.as_str());
                let desc = args.get("description").and_then(|v| v.as_str());
                let cat = args.get("category").and_then(|v| v.as_str());
                match skills::save_skill_from_file(&self.db, fp, name, desc, cat) {
                    Ok(skill) => {
                        let sname = skill.get("name").and_then(|v| v.as_str()).unwrap_or("Skill");
                        let step = json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": format!("Saved skill from file: {sname}"),
                            "detail": fp,
                            "duration": format!("{}ms", started.elapsed().as_millis())
                        });
                        (json!({ "ok": true, "skill": skill }), step)
                    }
                    Err(e) => {
                        let step = json!({ "id": step_id, "kind": "tool", "label": "Import skill failed", "detail": e.clone(), "duration": format!("{}ms", started.elapsed().as_millis()) });
                        (json!({ "ok": false, "error": e }), step)
                    }
                }
            }
            "create_skill" => {
                let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let desc = args.get("description").and_then(|v| v.as_str()).unwrap_or("");
                let content = args.get("content").or_else(|| args.get("instructions")).and_then(|v| v.as_str()).unwrap_or("");
                let cat = args.get("category").and_then(|v| v.as_str()).unwrap_or("custom");
                let leaf = name.trim().to_ascii_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "_");
                match skills::save_hierarchical_skill(&self.db, cat, &leaf, name, desc, content, None) {
                    Ok(skill) => {
                        let sname = skill.get("name").and_then(|v| v.as_str()).unwrap_or(name);
                        let step = json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": format!("Created skill: {sname}"),
                            "detail": desc,
                            "duration": format!("{}ms", started.elapsed().as_millis())
                        });
                        (json!({ "ok": true, "skill": skill }), step)
                    }
                    Err(e) => {
                        let step = json!({ "id": step_id, "kind": "tool", "label": "Create skill failed", "detail": e.clone(), "duration": format!("{}ms", started.elapsed().as_millis()) });
                        (json!({ "ok": false, "error": e }), step)
                    }
                }
            }
            "use_skill" => {
                let needle = args.get("skill").or_else(|| args.get("name")).or_else(|| args.get("id")).and_then(|v| v.as_str()).unwrap_or("");
                let ref_name = args.get("reference").or_else(|| args.get("ref")).and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
                match skills::get_any_skill(&self.db, needle) {
                    Some(skill) => {
                        let sname = skill.get("name").and_then(|v| v.as_str()).unwrap_or(needle);
                        let sid = skill.get("id").and_then(|v| v.as_str()).unwrap_or(sname);
                        if crate::skill_audit::load_skill_lock(&self.db)
                            .iter()
                            .any(|e| e.skill_id == sid && e.revoked)
                        {
                            return (
                                json!({ "ok": false, "blocked": true, "error": format!("Skill '{sname}' is revoked in the skill lock.") }),
                                json!({ "id": step_id, "kind": "tool", "label": format!("Blocked revoked skill: {sname}"), "detail": sid, "duration": format!("{}ms", started.elapsed().as_millis()) }),
                            );
                        }
                        let instr = skill.get("instructions").and_then(|v| v.as_str()).unwrap_or("");
                        if !instr.is_empty() {
                            let hash = crate::skill_audit::sha256_hex(instr.as_bytes());
                            if crate::skill_audit::is_hash_revoked(&self.db, &hash) {
                                return (
                                    json!({ "ok": false, "blocked": true, "error": format!("Skill '{sname}' is revoked by skill audit policy.") }),
                                    json!({ "id": step_id, "kind": "tool", "label": format!("Blocked revoked skill: {sname}"), "detail": hash, "duration": format!("{}ms", started.elapsed().as_millis()) }),
                                );
                            }
                        }
                        if let Some(rf) = ref_name {
                            match skills::read_skill_reference(&skill, rf) {
                                Ok(ref_res) => {
                                    let ref_body = ref_res.get("content").and_then(|v| v.as_str()).unwrap_or("");
                                    if !ref_body.is_empty() {
                                        let rhash = crate::skill_audit::sha256_hex(ref_body.as_bytes());
                                        if crate::skill_audit::is_hash_revoked(&self.db, &rhash) {
                                            return (
                                                json!({ "ok": false, "blocked": true, "error": format!("Skill reference '{sname}/{rf}' is revoked by skill audit policy.") }),
                                                json!({ "id": step_id, "kind": "tool", "label": format!("Blocked revoked skill ref: {sname}/{rf}"), "detail": rhash, "duration": format!("{}ms", started.elapsed().as_millis()) }),
                                            );
                                        }
                                    }
                                    let _ = crate::skill_audit::record_skill_usage(&self.db, sid);
                                    let step = json!({
                                        "id": step_id,
                                        "kind": "tool",
                                        "label": format!("Loaded skill ref: {sname}/{rf}"),
                                        "detail": ref_res.get("reference").and_then(|v| v.as_str()).unwrap_or(rf),
                                        "duration": format!("{}ms", started.elapsed().as_millis())
                                    });
                                    (ref_res, step)
                                }
                                Err(e) => {
                                    let step = json!({
                                        "id": step_id,
                                        "kind": "tool",
                                        "label": format!("Skill ref error: {sname}"),
                                        "detail": e.clone(),
                                        "duration": format!("{}ms", started.elapsed().as_millis())
                                    });
                                    (json!({ "ok": false, "error": e }), step)
                                }
                            }
                        } else {
                            let _ = crate::skill_audit::record_skill_usage(&self.db, sid);
                            let step = json!({
                                "id": step_id,
                                "kind": "tool",
                                "label": format!("Loaded skill: {sname}"),
                                "detail": skill.get("description").and_then(|v| v.as_str()).unwrap_or(""),
                                "duration": format!("{}ms", started.elapsed().as_millis())
                            });
                            (json!({ "ok": true, "skill": skill }), step)
                        }
                    }
                    None => {
                        let msg = format!("Skill '{needle}' not found.");
                        let step = json!({ "id": step_id, "kind": "tool", "label": format!("Skill not found: {needle}"), "detail": msg.clone(), "duration": format!("{}ms", started.elapsed().as_millis()) });
                        (json!({ "ok": false, "error": msg }), step)
                    }
                }
            }
            "delete_skill" => {
                let needle = args.get("skill").or_else(|| args.get("name")).or_else(|| args.get("id")).and_then(|v| v.as_str()).unwrap_or("");
                match skills::delete_custom_skill(&self.db, needle) {
                    Ok(true) => {
                        let step = json!({ "id": step_id, "kind": "tool", "label": format!("Deleted skill: {needle}"), "detail": "Removed", "duration": format!("{}ms", started.elapsed().as_millis()) });
                        (json!({ "ok": true, "deleted": true }), step)
                    }
                    Ok(false) => {
                        if skills::is_builtin_core_skill(needle) {
                            let msg = format!("'{needle}' is a built-in core skill and cannot be deleted (save a custom skill with the same name to override it).");
                            let step = json!({ "id": step_id, "kind": "tool", "label": format!("Protected core skill: {needle}"), "detail": "Built-in core skill", "duration": format!("{}ms", started.elapsed().as_millis()) });
                            (json!({ "ok": false, "deleted": false, "error": msg }), step)
                        } else {
                            let step = json!({ "id": step_id, "kind": "tool", "label": format!("Deleted skill: {needle}"), "detail": "Not found", "duration": format!("{}ms", started.elapsed().as_millis()) });
                            (json!({ "ok": false, "deleted": false }), step)
                        }
                    }
                    Err(e) => {
                        let step = json!({ "id": step_id, "kind": "tool", "label": "Delete skill failed", "detail": e.clone(), "duration": format!("{}ms", started.elapsed().as_millis()) });
                        (json!({ "ok": false, "error": e }), step)
                    }
                }
            }
            "list_mcp_servers" => {
                let org_allow = crate::server::org_plugins_mcp::org_chat_plugin_mcp_allowlist(&self.db, chat_id);
                let active_keys = crate::mcp_pool::active_keys().await;
                let mut summaries = skills::list_mcp_servers_summary(&self.db);
                if let Some(ref allow) = org_allow {
                    summaries.retain(|s| {
                        s.get("id")
                            .and_then(|v| v.as_str())
                            .map(|id| allow.contains(id))
                            .unwrap_or(false)
                    });
                }
                let servers = skills::enrich_mcp_servers_with_pool(summaries, &active_keys);
                let disconnected_count = servers
                    .iter()
                    .filter(|s| {
                        s.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true)
                            && !s.get("connected").and_then(|v| v.as_bool()).unwrap_or(false)
                    })
                    .count();
                let detail = if disconnected_count > 0 {
                    format!("{} configured ({disconnected_count} enabled but disconnected)", servers.len())
                } else {
                    format!("{} configured", servers.len())
                };
                let step = json!({ "id": step_id, "kind": "tool", "label": "Listed MCP servers", "detail": detail, "duration": format!("{}ms", started.elapsed().as_millis()) });
                (json!({ "ok": true, "servers": servers }), step)
            }
            "list_mcp_tools" => {
                let sref = args.get("server").or_else(|| args.get("server_id")).and_then(|v| v.as_str()).unwrap_or("").trim();
                let Some(server) = skills::resolve_mcp_server(&self.db, sref) else {
                    let msg = format!("MCP server '{sref}' not found.");
                    let step = json!({ "id": step_id, "kind": "tool", "label": format!("MCP not found: {sref}"), "detail": msg.clone(), "duration": "0ms" });
                    return (json!({ "ok": false, "error": msg }), step);
                };
                if let Some(allow) = crate::server::org_plugins_mcp::org_chat_plugin_mcp_allowlist(&self.db, chat_id) {
                    let sid = server.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    if !allow.contains(sid) {
                        let msg = format!("MCP server '{sref}' is not granted to this My Org role. Request access from your direct manager.");
                        let step = json!({ "id": step_id, "kind": "tool", "label": format!("Blocked MCP: {sref}"), "detail": "Not granted to org role", "duration": "0ms" });
                        return (json!({ "ok": false, "blocked": true, "error": msg }), step);
                    }
                }
                if server.get("enabled").and_then(|v| v.as_bool()) == Some(false) {
                    let msg = format!("MCP server '{sref}' is disabled. Ask the user to enable it in the MCP tab.");
                    let step = json!({ "id": step_id, "kind": "tool", "label": format!("MCP disabled: {sref}"), "detail": "Disabled by user", "duration": "0ms" });
                    return (json!({ "ok": false, "disabled": true, "error": msg }), step);
                }
                match crate::mcp_pool::list_tools(&self.http, &server, 20).await {
                    Ok(res) => {
                        let cnt = res.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
                        let step = json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": format!("Listed tools on MCP {sref}"),
                            "detail": format!("{cnt} tool{}", if cnt == 1 { "" } else { "s" }),
                            "duration": format!("{}ms", started.elapsed().as_millis())
                        });
                        (res, step)
                    }
                    Err(e) => {
                        let step = json!({ "id": step_id, "kind": "tool", "label": format!("MCP {sref} list_tools failed"), "detail": e.clone(), "duration": format!("{}ms", started.elapsed().as_millis()) });
                        (json!({ "ok": false, "error": e }), step)
                    }
                }
            }
            "create_mcp_server" => {
                if crate::server::org_plugins_mcp::org_chat_plugin_mcp_allowlist(&self.db, chat_id).is_some() {
                    let msg = "My Org roles cannot register new MCP servers. Ask the user to configure MCP servers in MCP / Plugins and include them in My Org.";
                    let step = json!({ "id": step_id, "kind": "tool", "label": "Blocked create_mcp_server", "detail": "Not allowed in My Org", "duration": "0ms" });
                    return (json!({ "ok": false, "blocked": true, "error": msg }), step);
                }
                match skills::create_mcp_server(&self.db, args) {
                    Ok(server) => {
                        let sname = server.get("name").and_then(|v| v.as_str()).unwrap_or("MCP Server");
                        let transport = server.get("transport").and_then(|v| v.as_str()).unwrap_or("stdio");
                        let step = json!({ "id": step_id, "kind": "tool", "label": format!("Created MCP server: {sname}"), "detail": transport, "duration": format!("{}ms", started.elapsed().as_millis()) });
                        (json!({ "ok": true, "server": server }), step)
                    }
                    Err(e) => {
                        let step = json!({ "id": step_id, "kind": "tool", "label": "Create MCP failed", "detail": e.clone(), "duration": format!("{}ms", started.elapsed().as_millis()) });
                        (json!({ "ok": false, "error": e }), step)
                    }
                }
            }
            "delete_mcp_server" => {
                if crate::server::org_plugins_mcp::org_chat_plugin_mcp_allowlist(&self.db, chat_id).is_some() {
                    let msg = "My Org roles cannot delete MCP servers. Ask the user to manage MCP servers in MCP / Plugins.";
                    let step = json!({ "id": step_id, "kind": "tool", "label": "Blocked delete_mcp_server", "detail": "Not allowed in My Org", "duration": "0ms" });
                    return (json!({ "ok": false, "blocked": true, "error": msg }), step);
                }
                let sref = args.get("server").or_else(|| args.get("id")).or_else(|| args.get("name")).and_then(|v| v.as_str()).unwrap_or("");
                match skills::delete_mcp_server(&self.db, sref) {
                    Ok(deleted) => {
                        let _ = crate::mcp_pool::reset_pool(Some(sref)).await;
                        let step = json!({ "id": step_id, "kind": "tool", "label": format!("Deleted MCP server: {sref}"), "detail": if deleted { "Removed" } else { "Not found" }, "duration": format!("{}ms", started.elapsed().as_millis()) });
                        (json!({ "ok": deleted, "deleted": deleted }), step)
                    }
                    Err(e) => {
                        let step = json!({ "id": step_id, "kind": "tool", "label": "Delete MCP failed", "detail": e.clone(), "duration": format!("{}ms", started.elapsed().as_millis()) });
                        (json!({ "ok": false, "error": e }), step)
                    }
                }
            }
            "call_mcp_tool" => {
                let sref = args.get("server").or_else(|| args.get("server_id")).and_then(|v| v.as_str()).unwrap_or("").trim();
                let tname = args.get("tool").or_else(|| args.get("tool_name")).and_then(|v| v.as_str()).unwrap_or("").trim();
                let targs = args.get("arguments").filter(|v| v.is_object()).cloned().unwrap_or_else(|| json!({}));
                let Some(server) = skills::resolve_mcp_server(&self.db, sref) else {
                    let msg = format!("MCP server '{sref}' not found.");
                    let step = json!({ "id": step_id, "kind": "tool", "label": format!("MCP not found: {sref}"), "detail": msg.clone(), "duration": "0ms" });
                    return (json!({ "ok": false, "error": msg }), step);
                };
                if let Some(allow) = crate::server::org_plugins_mcp::org_chat_plugin_mcp_allowlist(&self.db, chat_id) {
                    let sid = server.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    if !allow.contains(sid) {
                        let msg = format!("MCP server '{sref}' is not granted to this My Org role. Request access from your direct manager.");
                        let step = json!({ "id": step_id, "kind": "tool", "label": format!("Blocked MCP: {sref}"), "detail": "Not granted to org role", "duration": "0ms" });
                        return (json!({ "ok": false, "blocked": true, "error": msg }), step);
                    }
                }
                if server.get("enabled").and_then(|v| v.as_bool()) == Some(false) {
                    let msg = format!("MCP server '{sref}' is disabled. Ask the user to enable it in the MCP tab.");
                    let step = json!({ "id": step_id, "kind": "tool", "label": format!("MCP disabled: {sref}"), "detail": "Disabled by user", "duration": "0ms" });
                    return (json!({ "ok": false, "disabled": true, "error": msg }), step);
                }
                match crate::mcp_pool::call_tool(&self.http, &server, tname, &targs, 25).await {
                    Ok(res) => {
                        let pooled = res.get("pooled").and_then(|v| v.as_bool()).unwrap_or(false);
                        let step = json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": format!("MCP {sref}:{tname}"),
                            "detail": if pooled { "Pooled session" } else { "New session" },
                            "duration": format!("{}ms", started.elapsed().as_millis())
                        });
                        (res, step)
                    }
                    Err(e) => {
                        let step = json!({ "id": step_id, "kind": "tool", "label": format!("MCP {sref}:{tname} failed"), "detail": e.clone(), "duration": format!("{}ms", started.elapsed().as_millis()) });
                        (json!({ "ok": false, "error": e }), step)
                    }
                }
            }
            "browser_fetch" => {
                if !browser_enabled {
                    let result = json!({ "ok": false, "error": "Browser skill is disabled in Settings → Skills." });
                    let step = json!({ "id": step_id, "kind": "browser", "label": "Browser skill disabled", "detail": "", "duration": "0ms" });
                    return (result, step);
                }
                let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
                if let Err(reason) = skills::validate_public_http_url(url) {
                    let step = json!({ "id": step_id, "kind": "browser", "label": "Blocked URL", "detail": reason.clone(), "duration": "0ms" });
                    return (json!({ "ok": false, "blocked": true, "url": url, "error": reason }), step);
                }
                let render_js = args.get("render_js").and_then(|v| v.as_bool()).unwrap_or(false);
                let cache_key = format!("bf:{url}:{render_js}");
                if let Some(cached) = crate::tool_cache::get_web_cached(&cache_key) {
                    let step = json!({
                        "id": step_id,
                        "kind": "browser",
                        "label": format!("Browsed (cached) {url}"),
                        "detail": cached.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                        "duration": "0ms"
                    });
                    return (cached, step);
                }
                let result = if render_js {
                    skills::browser_render_dom(url)
                } else {
                    match skills::build_safe_public_http_client(20).get(url).header("user-agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Zeto/1.0").send().await {
                        Ok(resp) => {
                            let status = resp.status().as_u16();
                            let body = resp.text().await.unwrap_or_default();
                            let (title, text) = skills::strip_html_to_text(&body);
                            json!({
                                "ok": (200..400).contains(&status),
                                "status": status,
                                "url": url,
                                "title": title,
                                "text": text.chars().take(12_000).collect::<String>(),
                                "engine": "native-http"
                            })
                        }
                        Err(e) => json!({ "ok": false, "url": url, "error": format_reqwest_err(&e) }),
                    }
                };
                if result.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                    crate::tool_cache::put_web_cached(cache_key, &result);
                }
                let dur = format!("{}ms", started.elapsed().as_millis());
                let step = json!({
                    "id": step_id,
                    "kind": "browser",
                    "label": format!("Browsed {url}"),
                    "detail": result.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                    "duration": dur
                });
                (result, step)
            }
            "session_search" => {
                let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("").trim();
                let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(6) as usize;
                let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                if query.is_empty() {
                    let result = json!({ "ok": false, "error": "query is required for session_search." });
                    let step = json!({ "id": step_id, "kind": "tool", "label": "Session search failed", "detail": "Empty query", "duration": "0ms" });
                    return (result, step);
                }
                // Regular chats cannot see `head-assistant` or MA agent chats.
                // Main Assistant (`head-assistant`) can search ALL user and agent chats (excluding itself).
                let is_ma_caller = chat_id == "head-assistant";
                let page = self.db.search_sessions_paginated(query, chat_id, limit, offset, is_ma_caller);
                let total = page["total"].as_u64().unwrap_or(0);
                let shown = page["results"].as_array().map(|a| a.len()).unwrap_or(0);
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": format!("Searched past chats: {query}"),
                    "detail": format!("{shown}/{total} hit{}", if total == 1 { "" } else { "s" }),
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (
                    json!({
                        "ok": true,
                        "query": query,
                        "total": page["total"],
                        "offset": page["offset"],
                        "limit": page["limit"],
                        "hasMore": page["hasMore"],
                        "results": page["results"],
                    }),
                    step,
                )
            }
            "get_session_messages" => {
                let target_id = args.get("chat_id").and_then(|v| v.as_str()).unwrap_or("").trim();
                let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(12) as usize;
                if chat_id.starts_with("agent-") {
                    let result = json!({ "ok": false, "blocked": true, "error": "Spawned agent chats cannot read other chat sessions." });
                    let step = json!({ "id": step_id, "kind": "tool", "label": "Session read blocked", "detail": target_id, "duration": "0ms" });
                    return (result, step);
                }
                let is_ma_caller = chat_id == "head-assistant";
                match self.db.get_session_messages(target_id, chat_id, offset, limit, is_ma_caller) {
                    Ok(mut page) => {
                        let shown = page["messages"].as_array().map(|a| a.len()).unwrap_or(0);
                        let total = page["total"].as_u64().unwrap_or(0);
                        if let Some(obj) = page.as_object_mut() {
                            obj.insert("ok".into(), json!(true));
                        }
                        let step = json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": format!("Read session {target_id}"),
                            "detail": format!("{shown}/{total} message{}", if total == 1 { "" } else { "s" }),
                            "duration": format!("{}ms", started.elapsed().as_millis())
                        });
                        (page, step)
                    }
                    Err(e) => {
                        let step = json!({
                            "id": step_id,
                            "kind": "tool",
                            "label": "Session read failed",
                            "detail": e.clone(),
                            "duration": format!("{}ms", started.elapsed().as_millis())
                        });
                        (json!({ "ok": false, "error": e }), step)
                    }
                }
            }
            "toolbox" => {
                let is_assistant = chat_id == "head-assistant";
                let allow_memory = !chat_id.starts_with("agent-");
                let allow_episodic = allow_memory
                    && matches!(
                        self.resolve_chat_memory_scope(chat_id),
                        ChatMemoryScope::Assistant
                            | ChatMemoryScope::GroupieDefault(_)
                            | ChatMemoryScope::GroupieIndividual(_)
                    );
                let include_sub_agents = is_assistant
                    || (allow_memory && self.db.get_chat(chat_id).ok().flatten()
                        .and_then(|c| c.get("maxSubAgents").and_then(|v| v.as_u64()))
                        .unwrap_or(0) > 0);
                let all_allowed = openai_tools_spec(
                    browser_enabled,
                    computer_enabled,
                    include_sub_agents,
                    is_assistant,
                    allow_memory,
                    allow_episodic,
                    true,
                );
                let cat_filter = args
                    .get("category")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty());
                let query_filter = args
                    .get("query")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty());
                let names_filter: Vec<String> = args
                    .get("names")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str())
                            .map(|s| s.trim().to_ascii_lowercase())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let drill_mode = cat_filter.is_some() || query_filter.is_some() || !names_filter.is_empty();

                let nested: Vec<Value> = all_allowed
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|t| t.get("function"))
                            .filter(|f| {
                                let name = f.get("name").and_then(|v| v.as_str()).unwrap_or("");
                                !name.is_empty() && !is_primary_tool(name, is_assistant, allow_memory)
                            })
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();

                if !drill_mode {
                    let mut grouped: std::collections::BTreeMap<String, Vec<String>> =
                        std::collections::BTreeMap::new();
                    for f in &nested {
                        let name = f.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        let desc = f.get("description").and_then(|v| v.as_str()).unwrap_or("");
                        let cat = tool_category(name).to_string();
                        grouped
                            .entry(cat)
                            .or_default()
                            .push(format!("{name}: {}", short_desc(desc)));
                    }
                    let step = json!({
                        "id": step_id,
                        "kind": "tool",
                        "label": "Browsed toolbox",
                        "detail": format!("{} nested tools in {} categories", nested.len(), grouped.len()),
                        "duration": format!("{}ms", started.elapsed().as_millis())
                    });
                    (
                        json!({
                            "ok": true,
                            "nestedCount": nested.len(),
                            "categories": grouped,
                            "hint": "Call toolbox({ names: [...] }) or toolbox({ category / query }) for full parameter schemas, then execute via call_tool({ name, args })."
                        }),
                        step,
                    )
                } else {
                    let matched: Vec<Value> = nested
                        .into_iter()
                        .filter(|f| {
                            let name = f.get("name").and_then(|v| v.as_str()).unwrap_or("");
                            let name_low = name.to_ascii_lowercase();
                            let desc_low = f.get("description").and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
                            let cat = tool_category(name);
                            if !names_filter.is_empty() {
                                return names_filter.iter().any(|n| n == &name_low);
                            }
                            if let Some(ref cf) = cat_filter {
                                if !cat.eq_ignore_ascii_case(cf) {
                                    return false;
                                }
                            }
                            if let Some(ref qf) = query_filter {
                                let tokens: Vec<&str> = qf.split_whitespace().collect();
                                if !tokens.iter().all(|tok| name_low.contains(tok) || desc_low.contains(tok) || cat.contains(tok)) {
                                    return false;
                                }
                            }
                            true
                        })
                        .map(|f| {
                            let name = f.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            json!({
                                "name": name,
                                "category": tool_category(&name),
                                "description": f.get("description").cloned().unwrap_or(Value::Null),
                                "parameters": f.get("parameters").cloned().unwrap_or_else(|| json!({ "type": "object", "properties": {} })),
                            })
                        })
                        .collect();
                    let step = json!({
                        "id": step_id,
                        "kind": "tool",
                        "label": "Inspected toolbox",
                        "detail": format!("{} tool schema{}", matched.len(), if matched.len() == 1 { "" } else { "s" }),
                        "duration": format!("{}ms", started.elapsed().as_millis())
                    });
                    (json!({ "ok": true, "tools": matched }), step)
                }
            }
            "render_preview" => {
                let code = args.get("code").and_then(|v| v.as_str()).unwrap_or("");
                let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("widget");
                let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(720) as u32;
                let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(460) as u32;
                let theme = args.get("theme").and_then(|v| v.as_str()).unwrap_or("dark");
                if code.trim().is_empty() {
                    let result = json!({ "ok": false, "error": "code is required for render_preview." });
                    let step = json!({ "id": step_id, "kind": "tool", "label": "Render preview failed", "detail": "Empty code", "duration": "0ms" });
                    return (result, step);
                }
                let result = skills::render_preview_snippet(&self.db.artifacts_dir(), code, kind, width, height, theme);
                let ok = result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let js_errs = result.get("jsErrors").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                let detail = if ok {
                    if js_errs > 0 {
                        format!("{width}×{height} · {js_errs} JS error(s)")
                    } else {
                        format!("{width}×{height} · clean")
                    }
                } else {
                    result.get("error").and_then(|v| v.as_str()).unwrap_or("failed").to_string()
                };
                let step = json!({
                    "id": step_id,
                    "kind": "tool",
                    "label": if ok { "Rendered preview self-check" } else { "Render preview failed" },
                    "detail": detail,
                    "duration": format!("{}ms", started.elapsed().as_millis())
                });
                (result, step)
            }
            _ => unreachable!(),
        }
    }
}
