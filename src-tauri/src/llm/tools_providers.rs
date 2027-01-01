use super::tool_coding::coding_and_pty_tools;
use super::tools_defs::{
    core_meta_and_session_tools, planning_and_schedule_tools,
    skill_and_mcp_tools, skill_memory_ma_tools, sub_agent_tools,
};
use super::tools_policy::{
    apply_memory_episodic_policy, is_agent_chat_tool_allowed, is_assistant_tool_allowed,
    is_ma_agent_tool_allowed, is_memory_tool, is_primary_tool,
};
use serde_json::{json, Value};

fn schema_to_gemini(val: &Value) -> Value {
    match val {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                if k == "type" {
                    if let Some(s) = v.as_str() {
                        out.insert(k.clone(), json!(s.to_ascii_uppercase()));
                        continue;
                    }
                }
                out.insert(k.clone(), schema_to_gemini(v));
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(schema_to_gemini).collect()),
        other => other.clone(),
    }
}

fn gemini_schema(val: &Value) -> Value {
    let sanitized = super::context_hygiene::sanitize_tool_schema(val, "gemini");
    schema_to_gemini(&sanitized)
}


pub(super) fn gemini_tools_spec(
    browser_enabled: bool,
    computer_enabled: bool,
    include_sub_agents: bool,
    is_assistant: bool,
    allow_memory_tools: bool,
    allow_episodic: bool,
    include_nested: bool,
) -> Value {
    let mut decls = vec![
        json!({
            "name": "list_files",
            "description": "List files and directories inside the active workspace or a specified directory path.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "path": { "type": "STRING", "description": "Optional relative or absolute directory path. Defaults to the active workspace." }
                }
            }
        }),
        json!({
            "name": "glob_files",
            "description": "Recursively find files matching a glob pattern (e.g. '*.rs', '**/*.tsx', 'src/**/*.ts') inside the workspace or a directory. Skips .git, node_modules, target, dist, and build.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "pattern": { "type": "STRING", "description": "Glob pattern to match relative path or filename (e.g. '**/*.rs', '*.json')." },
                    "path": { "type": "STRING", "description": "Optional root directory (defaults to active workspace)." },
                    "max_results": { "type": "INTEGER", "description": "Maximum matches to return (default 100, max 200)." }
                },
                "required": ["pattern"]
            }
        }),
        json!({
            "name": "read_file",
            "description": "Read the text contents of a file from disk with line numbers.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "path": { "type": "STRING", "description": "Relative (to workspace) or absolute file path." },
                    "start_line": { "type": "INTEGER", "description": "Optional 1-based start line." },
                    "end_line": { "type": "INTEGER", "description": "Optional 1-based end line." }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "write_file",
            "description": "Create or overwrite a file with UTF-8 text content.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "path": { "type": "STRING", "description": "Relative (to workspace) or absolute file path." },
                    "content": { "type": "STRING", "description": "Full text content to write." }
                },
                "required": ["path", "content"]
            }
        }),
        json!({
            "name": "edit_file",
            "description": "Surgically patch an existing file by replacing an exact target snippet with replacement text. Prefer this over write_file for editing existing files. Fails if target is missing or ambiguous unless replace_all=true.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "path": { "type": "STRING", "description": "Relative (to workspace) or absolute file path." },
                    "target": { "type": "STRING", "description": "Exact existing text to replace (include surrounding lines if needed to be unique)." },
                    "replacement": { "type": "STRING", "description": "Replacement text (empty string to delete target)." },
                    "replace_all": { "type": "BOOLEAN", "description": "Replace every occurrence instead of requiring a unique match (default: false)." }
                },
                "required": ["path", "target", "replacement"]
            }
        }),
        json!({
            "name": "delete_file",
            "description": "Delete a single file or empty directory within permitted paths (blocked in Sandbox and Plan modes).",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "path": { "type": "STRING", "description": "Relative (to workspace) or absolute path to delete." }
                },
                "required": ["path"]
            }
        }),
        json!({
            "name": "grep_search",
            "description": "Recursively search for a literal string or regex pattern across files in the workspace (or a specific file/directory). Skips .git, node_modules, target, dist, and binary files.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "query": { "type": "STRING", "description": "Literal text or regex pattern to search for." },
                    "path": { "type": "STRING", "description": "Optional relative or absolute directory/file path. Defaults to active workspace." },
                    "regex": { "type": "BOOLEAN", "description": "Treat query as a regular expression (default: false)." },
                    "case_insensitive": { "type": "BOOLEAN", "description": "Case-insensitive search (default: false)." },
                    "glob": { "type": "STRING", "description": "Optional filename glob filter (e.g. '*.rs', '*.ts*')." },
                    "max_results": { "type": "INTEGER", "description": "Maximum matching lines to return (default: 50, max: 200)." }
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "run_powershell",
            "description": "Execute a Windows PowerShell command in the workspace and return stdout, stderr, and exit code.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "command": { "type": "STRING", "description": "PowerShell command to execute." },
                    "cwd": { "type": "STRING", "description": "Optional working directory. Defaults to active workspace." }
                },
                "required": ["command"]
            }
        }),
        json!({
            "name": "create_document",
            "description": "Generate a downloadable file (pdf, docx, xlsx, csv) in Zeto's artifacts folder. For animated motion graphics, output a fenced ```orkas block directly; for editable Canvas drafts, output ```canvas:Title only when requested.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "format": { "type": "STRING", "description": "One of: pdf, docx, xlsx, csv" },
                    "title": { "type": "STRING", "description": "Document title." },
                    "content": { "type": "STRING", "description": "Body content or structured rows." }
                },
                "required": ["format", "title", "content"]
            }
        }),
        json!({
            "name": "render_preview",
            "description": "Opt-in self-check: render an inline HTML, SVG, or widget snippet at chat width via headless Chromium and return a PNG screenshot (for vision inspection) plus any console/JS errors. Use only for complex custom visuals when layout precision matters.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "code": { "type": "STRING", "description": "HTML, SVG, or widget snippet to preview." },
                    "kind": { "type": "STRING", "description": "Optional: html, svg, or widget." },
                    "width": { "type": "INTEGER", "description": "Optional viewport width in px (default 720)." },
                    "height": { "type": "INTEGER", "description": "Optional viewport height in px (default 460)." },
                    "theme": { "type": "STRING", "description": "Optional: dark or light (default dark)." }
                },
                "required": ["code"]
            }
        }),
    ];
    if browser_enabled {
        decls.push(json!({
            "name": "browser_navigate",
            "description": "Open a URL in Zeto's built-in in-app browser (with persistent login profile & full DOM control). Check whether you can reuse the existing open tab first; only set new_tab=true when preserving the current page or the user explicitly asks for a new tab.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "url": { "type": "STRING", "description": "Full http:// or https:// URL." },
                    "new_tab": { "type": "BOOLEAN", "description": "Set true to open in a new browser tab instead of replacing the current tab." }
                },
                "required": ["url"]
            }
        }));
        decls.push(json!({
            "name": "browser_read",
            "description": "Read the live rendered page text and interactive elements (buttons, links, emails, inputs with CSS selectors and x/y coordinates) from the internal or external browser.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "target": { "type": "STRING", "description": "'internal' (default) or 'external'." },
                    "window_title": { "type": "STRING", "description": "Optional external browser window title filter." }
                }
            }
        }));
        decls.push(json!({
            "name": "browser_snapshot",
            "description": "Capture a compact accessibility-tree (AXTree) snapshot of the active in-app browser tab with stable element refs (e.g. e1, e2) for fast, accurate interaction.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "max_refs": { "type": "INTEGER", "description": "Maximum interactive refs to return (10-200, default: 100)." }
                }
            }
        }));
        decls.push(json!({
            "name": "browser_network",
            "description": "Read captured network requests (method, URL, status, failures) and console logs from the active in-app browser tab.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "limit": { "type": "INTEGER", "description": "Maximum recent entries per list (default: 40)." }
                }
            }
        }));
        decls.push(json!({
            "name": "browser_click",
            "description": "Click an element in the internal or external browser by AXTree ref (e.g. 'e1' from browser_snapshot), CSS selector, visible text, or (x, y) coordinates.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "ref": { "type": "STRING", "description": "AXTree element ref from browser_snapshot (e.g. 'e1')." },
                    "target": { "type": "STRING", "description": "'internal' (default) or 'external'." },
                    "selector": { "type": "STRING", "description": "CSS selector (internal browser)." },
                    "text": { "type": "STRING", "description": "Visible text/label to click." },
                    "x": { "type": "INTEGER", "description": "X coordinate." },
                    "y": { "type": "INTEGER", "description": "Y coordinate." }
                }
            }
        }));
        decls.push(json!({
            "name": "browser_type",
            "description": "Type text into an input field in the internal or external browser (by AXTree ref or CSS selector).",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "ref": { "type": "STRING", "description": "AXTree element ref from browser_snapshot (e.g. 'e3')." },
                    "target": { "type": "STRING", "description": "'internal' (default) or 'external'." },
                    "text": { "type": "STRING", "description": "Text to type." },
                    "selector": { "type": "STRING", "description": "Optional CSS selector to focus first." },
                    "clear": { "type": "BOOLEAN", "description": "Clear existing input value before typing." },
                    "press_enter": { "type": "BOOLEAN", "description": "Press Enter after typing." }
                },
                "required": ["text"]
            }
        }));
        decls.push(json!({
            "name": "browser_select",
            "description": "Select an option value in a <select> dropdown in the built-in browser by AXTree ref or CSS selector.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "ref": { "type": "STRING", "description": "AXTree ref from browser_snapshot (e.g. 'e4')." },
                    "selector": { "type": "STRING", "description": "CSS selector for the <select> element." },
                    "value": { "type": "STRING", "description": "Option value to select." }
                },
                "required": ["value"]
            }
        }));
        decls.push(json!({
            "name": "browser_drag",
            "description": "Drag from a source element/coordinates to a target element/coordinates in the built-in browser.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "from_ref": { "type": "STRING", "description": "Source AXTree ref from browser_snapshot." },
                    "to_ref": { "type": "STRING", "description": "Destination AXTree ref from browser_snapshot." },
                    "from_x": { "type": "NUMBER", "description": "Source X coordinate." },
                    "from_y": { "type": "NUMBER", "description": "Source Y coordinate." },
                    "to_x": { "type": "NUMBER", "description": "Destination X coordinate." },
                    "to_y": { "type": "NUMBER", "description": "Destination Y coordinate." },
                    "normalized": { "type": "BOOLEAN", "description": "Set true if coordinates are normalized 0-1000." }
                }
            }
        }));
        decls.push(json!({
            "name": "browser_wait",
            "description": "Wait for a duration (ms) or until a CSS selector appears in the built-in browser.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "ms": { "type": "INTEGER", "description": "Wait duration / timeout in milliseconds (50-10000, default: 1000)." },
                    "selector": { "type": "STRING", "description": "Optional CSS selector to poll until present." }
                }
            }
        }));
        decls.push(json!({
            "name": "browser_fetch",
            "description": "Fetch and read a live web page natively. Set render_js=true for JavaScript-rendered apps.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "url": { "type": "STRING", "description": "Full http:// or https:// URL to fetch." },
                    "render_js": { "type": "BOOLEAN", "description": "Use native headless Chromium/Edge to render JavaScript before extracting text." }
                },
                "required": ["url"]
            }
        }));
        decls.push(json!({
            "name": "browser_screenshot",
            "description": "Capture a screenshot of the currently open active browser tab (no reload), or pass optional `url` to capture a specific URL.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "url": { "type": "STRING", "description": "Optional full http:// or https:// URL. Omit to capture the already-open active tab." }
                }
            }
        }));
        decls.push(json!({
            "name": "browser_close",
            "description": "Close the built-in in-app browser tab (or all browser tabs).",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "all_tabs": { "type": "BOOLEAN", "description": "Set true to close all open browser tabs (default: true). Set false to close only the active browser tab." }
                }
            }
        }));
    }
    decls.push(json!({
        "name": "web_search",
        "description": "Fast built-in web search using the PC's internet connection. Queries multiple public sources in parallel, strips HTML/tracking noise, deduplicates, ranks by relevance, and returns clean results ready to cite. Set fetch_top=true to also extract clean text excerpts from the top 2 results.",
        "parameters": {
            "type": "OBJECT",
            "properties": {
                "query": { "type": "STRING", "description": "Search query keywords." },
                "limit": { "type": "INTEGER", "description": "Max ranked results (1-15, default 8)." },
                "fetch_top": { "type": "BOOLEAN", "description": "If true, fetch and clean text excerpts from the top 2 ranked pages." }
            },
            "required": ["query"]
        }
    }));
    for (tname, desc, params) in skill_and_mcp_tools(true) {
        decls.push(json!({
            "name": tname,
            "description": desc,
            "parameters": gemini_schema(&params)
        }));
    }
    if computer_enabled || browser_enabled {
        decls.push(json!({
            "name": "read_screen_elements",
            "description": "Read visible UI elements, text labels, links, emails, buttons, and clickable (x,y) coordinates from the active desktop or browser window using Windows UI Automation.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "window_title": { "type": "STRING", "description": "Optional partial window title (e.g. 'Gmail', 'Edge', 'Chrome'). Defaults to the currently focused window." }
                }
            }
        }));
    }
    if computer_enabled {
        decls.push(json!({
            "name": "list_windows",
            "description": "List currently open Windows desktop application windows.",
            "parameters": { "type": "OBJECT", "properties": {} }
        }));
        decls.push(json!({
            "name": "capture_desktop_screenshot",
            "description": "Capture a PNG screenshot of the Windows desktop screen.",
            "parameters": { "type": "OBJECT", "properties": {} }
        }));
        decls.push(json!({
            "name": "computer_action",
            "description": "Perform a native Windows desktop UI action: click, double_click, right_click (at x,y), type, hotkey, or focus_window.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "action": { "type": "STRING", "description": "click | double_click | right_click | type | hotkey | focus_window" },
                    "x": { "type": "INTEGER", "description": "Screen X coordinate for mouse clicks." },
                    "y": { "type": "INTEGER", "description": "Screen Y coordinate for mouse clicks." },
                    "text": { "type": "STRING", "description": "Text or SendKeys hotkey string for type/hotkey." },
                    "window_title": { "type": "STRING", "description": "Window title for focus_window." }
                },
                "required": ["action"]
            }
        }));
    }
    for (tname, desc, mut params) in planning_and_schedule_tools() {
        if !allow_memory_tools && is_memory_tool(tname) {
            continue;
        }
        let desc = apply_memory_episodic_policy(tname, desc, &mut params, allow_episodic);
        decls.push(json!({
            "name": tname,
            "description": desc,
            "parameters": gemini_schema(&params)
        }));
    }
    if is_assistant {
        for (tname, desc, params) in skill_memory_ma_tools() {
            decls.push(json!({
                "name": tname,
                "description": desc,
                "parameters": gemini_schema(&params)
            }));
        }
    }
    if include_sub_agents {
        for (tname, desc, params) in sub_agent_tools(true, is_assistant) {
            decls.push(json!({
                "name": tname,
                "description": desc,
                "parameters": gemini_schema(&params)
            }));
        }
    }
    for (tname, desc, params) in core_meta_and_session_tools() {
        decls.push(json!({
            "name": tname,
            "description": desc,
            "parameters": gemini_schema(&params)
        }));
    }
    for (tname, desc, params) in coding_and_pty_tools() {
        decls.push(json!({
            "name": tname,
            "description": desc,
            "parameters": gemini_schema(&params)
        }));
    }
    if is_assistant {
        decls.retain(|d| {
            d.get("name")
                .and_then(|v| v.as_str())
                .map(is_assistant_tool_allowed)
                .unwrap_or(false)
        });
    } else if !allow_memory_tools {
        decls.retain(|d| {
            d.get("name")
                .and_then(|v| v.as_str())
                .map(is_agent_chat_tool_allowed)
                .unwrap_or(false)
        });
    }
    if !include_nested {
        decls.retain(|d| {
            d.get("name")
                .and_then(|v| v.as_str())
                .map(|n| is_primary_tool(n, is_assistant, allow_memory_tools))
                .unwrap_or(false)
        });
    }
    decls.sort_by(|a, b| {
        let na = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let nb = b.get("name").and_then(|v| v.as_str()).unwrap_or("");
        na.cmp(nb)
    });
    json!([{ "functionDeclarations": decls }])
}

pub(super) fn openai_tools_spec(
    browser_enabled: bool,
    computer_enabled: bool,
    include_sub_agents: bool,
    is_assistant: bool,
    allow_memory_tools: bool,
    allow_episodic: bool,
    include_nested: bool,
) -> Value {
    let mut tools = vec![
        json!({ "type": "function", "function": { "name": "list_files", "description": "List files and directories inside the active workspace or a specified directory path.", "parameters": { "type": "object", "properties": { "path": { "type": "string" } } } } }),
        json!({ "type": "function", "function": { "name": "glob_files", "description": "Recursively find files matching a glob pattern (e.g. '*.rs', '**/*.tsx'). Skips .git, node_modules, target, dist, and build.", "parameters": { "type": "object", "properties": { "pattern": { "type": "string" }, "path": { "type": "string" }, "max_results": { "type": "integer" } }, "required": ["pattern"] } } }),
        json!({ "type": "function", "function": { "name": "read_file", "description": "Read the text contents of a file from disk with line numbers.", "parameters": { "type": "object", "properties": { "path": { "type": "string" }, "start_line": { "type": "integer" }, "end_line": { "type": "integer" } }, "required": ["path"] } } }),
        json!({ "type": "function", "function": { "name": "write_file", "description": "Create or overwrite a file with UTF-8 text content.", "parameters": { "type": "object", "properties": { "path": { "type": "string" }, "content": { "type": "string" } }, "required": ["path", "content"] } } }),
        json!({ "type": "function", "function": { "name": "edit_file", "description": "Surgically patch an existing file by replacing an exact target snippet with replacement text. Prefer over write_file for edits.", "parameters": { "type": "object", "properties": { "path": { "type": "string" }, "target": { "type": "string" }, "replacement": { "type": "string" }, "replace_all": { "type": "boolean" } }, "required": ["path", "target", "replacement"] } } }),
        json!({ "type": "function", "function": { "name": "delete_file", "description": "Delete a single file or empty directory within permitted paths (blocked in Sandbox and Plan modes).", "parameters": { "type": "object", "properties": { "path": { "type": "string", "description": "Relative (to workspace) or absolute file path to delete." } }, "required": ["path"] } } }),
        json!({ "type": "function", "function": { "name": "grep_search", "description": "Recursively search for literal text or regex across workspace files (skips .git, node_modules, target, dist, binaries).", "parameters": { "type": "object", "properties": { "query": { "type": "string" }, "path": { "type": "string" }, "regex": { "type": "boolean" }, "case_insensitive": { "type": "boolean" }, "glob": { "type": "string" }, "max_results": { "type": "integer" } }, "required": ["query"] } } }),
        json!({ "type": "function", "function": { "name": "run_powershell", "description": "Execute a Windows PowerShell command in the workspace and return stdout, stderr, and exit code.", "parameters": { "type": "object", "properties": { "command": { "type": "string" }, "cwd": { "type": "string" } }, "required": ["command"] } } }),
        json!({ "type": "function", "function": { "name": "create_document", "description": "Generate a downloadable file (pdf, docx, xlsx, csv). For animated motion graphics, output a fenced ```orkas block directly; for editable Canvas drafts, output ```canvas:Title only when requested.", "parameters": { "type": "object", "properties": { "format": { "type": "string", "description": "One of: pdf, docx, xlsx, csv." }, "title": { "type": "string", "description": "Document title." }, "content": { "type": "string", "description": "Body content or structured rows." } }, "required": ["format", "title", "content"] } } }),
        json!({ "type": "function", "function": { "name": "render_preview", "description": "Opt-in self-check: render an inline HTML, SVG, or widget snippet at chat width via headless Chromium and return a PNG screenshot plus any console/JS errors. Use only for complex custom visuals when layout precision matters.", "parameters": { "type": "object", "properties": { "code": { "type": "string", "description": "HTML, SVG, or widget snippet to preview." }, "kind": { "type": "string", "description": "Optional: html, svg, or widget." }, "width": { "type": "integer", "description": "Optional viewport width in px (default 720)." }, "height": { "type": "integer", "description": "Optional viewport height in px (default 460)." }, "theme": { "type": "string", "description": "Optional: dark or light (default dark)." } }, "required": ["code"] } } }),
    ];
    if browser_enabled {
        tools.push(json!({ "type": "function", "function": { "name": "browser_navigate", "description": "Open a URL in Zeto's built-in in-app browser. Check whether you can reuse the existing open tab first; only set new_tab=true when preserving the current page or asked for a new tab.", "parameters": { "type": "object", "properties": { "url": { "type": "string" }, "new_tab": { "type": "boolean" } }, "required": ["url"] } } }));
        tools.push(json!({ "type": "function", "function": { "name": "browser_read", "description": "Read live rendered page text and interactive elements from the built-in browser.", "parameters": { "type": "object", "properties": {} } } }));
        tools.push(json!({ "type": "function", "function": { "name": "browser_snapshot", "description": "Capture a compact AXTree snapshot of the active browser tab with stable refs (e.g. e1, e2) for fast, accurate interaction.", "parameters": { "type": "object", "properties": { "max_refs": { "type": "integer" } } } } }));
        tools.push(json!({ "type": "function", "function": { "name": "browser_network", "description": "Read captured network requests and console logs from the active browser tab.", "parameters": { "type": "object", "properties": { "limit": { "type": "integer" } } } } }));
        tools.push(json!({ "type": "function", "function": { "name": "browser_click", "description": "Click an element in the built-in browser by AXTree ref (e.g. 'e1'), CSS selector, visible text, or (x,y).", "parameters": { "type": "object", "properties": { "ref": { "type": "string", "description": "AXTree element ref from browser_snapshot (e.g. 'e1')." }, "selector": { "type": "string", "description": "Optional CSS selector to click." }, "text": { "type": "string", "description": "Visible text/label to click." }, "x": { "type": "integer", "description": "Viewport X coordinate." }, "y": { "type": "integer", "description": "Viewport Y coordinate." } } } } }));
        tools.push(json!({ "type": "function", "function": { "name": "browser_type", "description": "Type text into the built-in browser (by AXTree ref or CSS selector).", "parameters": { "type": "object", "properties": { "ref": { "type": "string", "description": "AXTree element ref from browser_snapshot (e.g. 'e3')." }, "text": { "type": "string", "description": "Text to type." }, "selector": { "type": "string", "description": "Optional CSS selector to focus first." }, "clear": { "type": "boolean", "description": "Clear existing input value before typing." }, "press_enter": { "type": "boolean", "description": "Press Enter after typing." } }, "required": ["text"] } } }));
        tools.push(json!({ "type": "function", "function": { "name": "browser_select", "description": "Select an option value in a <select> dropdown by AXTree ref or CSS selector.", "parameters": { "type": "object", "properties": { "ref": { "type": "string" }, "selector": { "type": "string" }, "value": { "type": "string" } }, "required": ["value"] } } }));
        tools.push(json!({ "type": "function", "function": { "name": "browser_drag", "description": "Drag between AXTree refs (from_ref/to_ref) or coordinates (from_x/from_y/to_x/to_y) in the built-in browser.", "parameters": { "type": "object", "properties": { "from_ref": { "type": "string" }, "to_ref": { "type": "string" }, "from_x": { "type": "number" }, "from_y": { "type": "number" }, "to_x": { "type": "number" }, "to_y": { "type": "number" }, "normalized": { "type": "boolean" } } } } }));
        tools.push(json!({ "type": "function", "function": { "name": "browser_wait", "description": "Wait for ms (50-10000) or until a CSS selector appears in the built-in browser.", "parameters": { "type": "object", "properties": { "ms": { "type": "integer" }, "selector": { "type": "string" } } } } }));
        tools.push(json!({ "type": "function", "function": { "name": "browser_fetch", "description": "Fetch and read a live web page natively. Set render_js=true for JS-rendered pages.", "parameters": { "type": "object", "properties": { "url": { "type": "string" }, "render_js": { "type": "boolean" } }, "required": ["url"] } } }));
        tools.push(json!({ "type": "function", "function": { "name": "browser_screenshot", "description": "Capture a screenshot of the active browser tab (no reload), or pass optional `url` to capture a specific URL.", "parameters": { "type": "object", "properties": { "url": { "type": "string" } } } } }));
        tools.push(json!({ "type": "function", "function": { "name": "browser_close", "description": "Close the built-in in-app browser (all tabs by default, or set all_tabs=false to close only the active tab).", "parameters": { "type": "object", "properties": { "all_tabs": { "type": "boolean" } } } } }));
    }
    tools.push(json!({ "type": "function", "function": { "name": "web_search", "description": "Fast built-in web search using the PC's internet. Cleans HTML/tracking noise, deduplicates, and ranks results. Set fetch_top=true to also extract clean text excerpts from the top 2 pages.", "parameters": { "type": "object", "properties": { "query": { "type": "string" }, "limit": { "type": "integer" }, "fetch_top": { "type": "boolean" } }, "required": ["query"] } } }));
    for (tname, desc, params) in skill_and_mcp_tools(true) {
        tools.push(json!({ "type": "function", "function": { "name": tname, "description": desc, "parameters": params } }));
    }
    if computer_enabled || browser_enabled {
        tools.push(json!({ "type": "function", "function": { "name": "read_screen_elements", "description": "Read visible UI elements, text labels, links, emails, buttons, and clickable (x,y) coordinates from a desktop or browser window.", "parameters": { "type": "object", "properties": { "window_title": { "type": "string" } } } } }));
    }
    if computer_enabled {
        tools.push(json!({ "type": "function", "function": { "name": "list_windows", "description": "List currently open Windows desktop application windows.", "parameters": { "type": "object", "properties": {} } } }));
        tools.push(json!({ "type": "function", "function": { "name": "capture_desktop_screenshot", "description": "Capture a PNG screenshot of the Windows desktop screen.", "parameters": { "type": "object", "properties": {} } } }));
        tools.push(json!({ "type": "function", "function": { "name": "computer_action", "description": "Perform a native Windows desktop UI action: click, double_click, right_click, type, hotkey, or focus_window.", "parameters": { "type": "object", "properties": { "action": { "type": "string", "description": "click | double_click | right_click | type | hotkey | focus_window" }, "x": { "type": "integer", "description": "Screen X coordinate for mouse clicks." }, "y": { "type": "integer", "description": "Screen Y coordinate for mouse clicks." }, "text": { "type": "string", "description": "Text or SendKeys hotkey string for type/hotkey." }, "window_title": { "type": "string", "description": "Window title for focus_window." } }, "required": ["action"] } } }));
    }
    for (tname, desc, mut params) in planning_and_schedule_tools() {
        if !allow_memory_tools && is_memory_tool(tname) {
            continue;
        }
        let desc = apply_memory_episodic_policy(tname, desc, &mut params, allow_episodic);
        tools.push(json!({ "type": "function", "function": { "name": tname, "description": desc, "parameters": params } }));
    }
    if is_assistant {
        for (tname, desc, params) in skill_memory_ma_tools() {
            tools.push(json!({ "type": "function", "function": { "name": tname, "description": desc, "parameters": params } }));
        }
    }
    if include_sub_agents {
        for (tname, desc, params) in sub_agent_tools(true, is_assistant) {
            tools.push(json!({ "type": "function", "function": { "name": tname, "description": desc, "parameters": params } }));
        }
    }
    for (tname, desc, params) in core_meta_and_session_tools() {
        tools.push(json!({ "type": "function", "function": { "name": tname, "description": desc, "parameters": params } }));
    }
    for (tname, desc, params) in coding_and_pty_tools() {
        tools.push(json!({ "type": "function", "function": { "name": tname, "description": desc, "parameters": params } }));
    }
    if is_assistant {
        tools.retain(|t| {
            t.pointer("/function/name")
                .and_then(|v| v.as_str())
                .map(is_assistant_tool_allowed)
                .unwrap_or(false)
        });
    } else if !allow_memory_tools {
        tools.retain(|t| {
            t.pointer("/function/name")
                .and_then(|v| v.as_str())
                .map(is_agent_chat_tool_allowed)
                .unwrap_or(false)
        });
    }
    if !include_nested {
        tools.retain(|t| {
            t.pointer("/function/name")
                .and_then(|v| v.as_str())
                .map(|n| is_primary_tool(n, is_assistant, allow_memory_tools))
                .unwrap_or(false)
        });
    }
    tools.sort_by(|a, b| {
        let na = a.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("");
        let nb = b.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("");
        na.cmp(nb)
    });
    json!(tools)
}

pub(super) fn anthropic_tools_spec(
    browser_enabled: bool,
    computer_enabled: bool,
    include_sub_agents: bool,
    is_assistant: bool,
    allow_memory_tools: bool,
    allow_episodic: bool,
    include_nested: bool,
) -> Value {
    let mut tools = vec![
        json!({ "name": "list_files", "description": "List files and directories inside the active workspace or a specified directory path.", "input_schema": { "type": "object", "properties": { "path": { "type": "string" } } } }),
        json!({ "name": "glob_files", "description": "Recursively find files matching a glob pattern (e.g. '*.rs', '**/*.tsx'). Skips .git, node_modules, target, dist, and build.", "input_schema": { "type": "object", "properties": { "pattern": { "type": "string" }, "path": { "type": "string" }, "max_results": { "type": "integer" } }, "required": ["pattern"] } }),
        json!({ "name": "read_file", "description": "Read the text contents of a file from disk with line numbers.", "input_schema": { "type": "object", "properties": { "path": { "type": "string" }, "start_line": { "type": "integer" }, "end_line": { "type": "integer" } }, "required": ["path"] } }),
        json!({ "name": "write_file", "description": "Create or overwrite a file with UTF-8 text content.", "input_schema": { "type": "object", "properties": { "path": { "type": "string" }, "content": { "type": "string" } }, "required": ["path", "content"] } }),
        json!({ "name": "edit_file", "description": "Surgically patch an existing file by replacing an exact target snippet with replacement text. Prefer over write_file for edits.", "input_schema": { "type": "object", "properties": { "path": { "type": "string" }, "target": { "type": "string" }, "replacement": { "type": "string" }, "replace_all": { "type": "boolean" } }, "required": ["path", "target", "replacement"] } }),
        json!({ "name": "delete_file", "description": "Delete a single file or empty directory within permitted paths (blocked in Sandbox and Plan modes).", "input_schema": { "type": "object", "properties": { "path": { "type": "string", "description": "Relative (to workspace) or absolute file path to delete." } }, "required": ["path"] } }),
        json!({ "name": "grep_search", "description": "Recursively search for literal text or regex across workspace files (skips .git, node_modules, target, dist, binaries).", "input_schema": { "type": "object", "properties": { "query": { "type": "string" }, "path": { "type": "string" }, "regex": { "type": "boolean" }, "case_insensitive": { "type": "boolean" }, "glob": { "type": "string" }, "max_results": { "type": "integer" } }, "required": ["query"] } }),
        json!({ "name": "run_powershell", "description": "Execute a Windows PowerShell command in the workspace and return stdout, stderr, and exit code.", "input_schema": { "type": "object", "properties": { "command": { "type": "string" }, "cwd": { "type": "string" } }, "required": ["command"] } }),
        json!({ "name": "create_document", "description": "Generate a downloadable file (pdf, docx, xlsx, csv). For animated motion graphics, output a fenced ```orkas block directly; for editable Canvas drafts, output ```canvas:Title only when requested.", "input_schema": { "type": "object", "properties": { "format": { "type": "string", "description": "One of: pdf, docx, xlsx, csv" }, "title": { "type": "string" }, "content": { "type": "string" } }, "required": ["format", "title", "content"] } }),
        json!({ "name": "render_preview", "description": "Opt-in self-check: render an inline HTML, SVG, or widget snippet at chat width via headless Chromium and return a PNG screenshot plus any console/JS errors. Use only for complex custom visuals when layout precision matters.", "input_schema": { "type": "object", "properties": { "code": { "type": "string" }, "kind": { "type": "string" }, "width": { "type": "integer" }, "height": { "type": "integer" }, "theme": { "type": "string" } }, "required": ["code"] } }),
    ];
    if browser_enabled {
        tools.push(json!({ "name": "browser_navigate", "description": "Open a URL in Zeto's built-in in-app browser. Check whether you can reuse the existing open tab first; only set new_tab=true when preserving the current page or asked for a new tab.", "input_schema": { "type": "object", "properties": { "url": { "type": "string" }, "new_tab": { "type": "boolean" } }, "required": ["url"] } }));
        tools.push(json!({ "name": "browser_read", "description": "Read live rendered page text and interactive elements from the built-in browser.", "input_schema": { "type": "object", "properties": {} } }));
        tools.push(json!({ "name": "browser_snapshot", "description": "Capture a compact AXTree snapshot of the active browser tab with stable refs (e.g. e1, e2) for fast, accurate interaction.", "input_schema": { "type": "object", "properties": { "max_refs": { "type": "integer" } } } }));
        tools.push(json!({ "name": "browser_network", "description": "Read captured network requests and console logs from the active browser tab.", "input_schema": { "type": "object", "properties": { "limit": { "type": "integer" } } } }));
        tools.push(json!({ "name": "browser_click", "description": "Click an element in the built-in browser by AXTree ref (e.g. 'e1'), CSS selector, visible text, or (x,y).", "input_schema": { "type": "object", "properties": { "ref": { "type": "string" }, "selector": { "type": "string" }, "text": { "type": "string" }, "x": { "type": "integer" }, "y": { "type": "integer" } } } }));
        tools.push(json!({ "name": "browser_type", "description": "Type text into the built-in browser (by AXTree ref or CSS selector).", "input_schema": { "type": "object", "properties": { "ref": { "type": "string" }, "text": { "type": "string" }, "selector": { "type": "string" }, "clear": { "type": "boolean" }, "press_enter": { "type": "boolean" } }, "required": ["text"] } }));
        tools.push(json!({ "name": "browser_select", "description": "Select an option value in a <select> dropdown by AXTree ref or CSS selector.", "input_schema": { "type": "object", "properties": { "ref": { "type": "string" }, "selector": { "type": "string" }, "value": { "type": "string" } }, "required": ["value"] } }));
        tools.push(json!({ "name": "browser_drag", "description": "Drag between AXTree refs (from_ref/to_ref) or coordinates (from_x/from_y/to_x/to_y) in the built-in browser.", "input_schema": { "type": "object", "properties": { "from_ref": { "type": "string" }, "to_ref": { "type": "string" }, "from_x": { "type": "number" }, "from_y": { "type": "number" }, "to_x": { "type": "number" }, "to_y": { "type": "number" }, "normalized": { "type": "boolean" } } } }));
        tools.push(json!({ "name": "browser_wait", "description": "Wait for ms (50-10000) or until a CSS selector appears in the built-in browser.", "input_schema": { "type": "object", "properties": { "ms": { "type": "integer" }, "selector": { "type": "string" } } } }));
        tools.push(json!({ "name": "browser_fetch", "description": "Fetch and read a live web page natively. Set render_js=true for JS-rendered pages.", "input_schema": { "type": "object", "properties": { "url": { "type": "string" }, "render_js": { "type": "boolean" } }, "required": ["url"] } }));
        tools.push(json!({ "name": "browser_screenshot", "description": "Capture a screenshot of the active browser tab (no reload), or pass optional `url` to capture a specific URL.", "input_schema": { "type": "object", "properties": { "url": { "type": "string" } } } }));
        tools.push(json!({ "name": "browser_close", "description": "Close the built-in in-app browser (all tabs by default, or set all_tabs=false to close only the active tab).", "input_schema": { "type": "object", "properties": { "all_tabs": { "type": "boolean" } } } }));
    }
    tools.push(json!({ "name": "web_search", "description": "Fast built-in web search using the PC's internet. Cleans HTML/tracking noise, deduplicates, and ranks results. Set fetch_top=true to also extract clean text excerpts from the top 2 pages.", "input_schema": { "type": "object", "properties": { "query": { "type": "string" }, "limit": { "type": "integer" }, "fetch_top": { "type": "boolean" } }, "required": ["query"] } }));
    for (tname, desc, params) in skill_and_mcp_tools(true) {
        tools.push(json!({ "name": tname, "description": desc, "input_schema": params }));
    }
    if computer_enabled || browser_enabled {
        tools.push(json!({ "name": "read_screen_elements", "description": "Read visible UI elements, text labels, links, emails, buttons, and clickable (x,y) coordinates from a desktop or browser window.", "input_schema": { "type": "object", "properties": { "window_title": { "type": "string" } } } }));
    }
    if computer_enabled {
        tools.push(json!({ "name": "list_windows", "description": "List currently open Windows desktop application windows.", "input_schema": { "type": "object", "properties": {} } }));
        tools.push(json!({ "name": "capture_desktop_screenshot", "description": "Capture a PNG screenshot of the Windows desktop screen.", "input_schema": { "type": "object", "properties": {} } }));
        tools.push(json!({ "name": "computer_action", "description": "Perform a native Windows desktop UI action: click, double_click, right_click, type, hotkey, or focus_window.", "input_schema": { "type": "object", "properties": { "action": { "type": "string" }, "x": { "type": "integer" }, "y": { "type": "integer" }, "text": { "type": "string" }, "window_title": { "type": "string" } }, "required": ["action"] } }));
    }
    for (tname, desc, mut params) in planning_and_schedule_tools() {
        if !allow_memory_tools && is_memory_tool(tname) {
            continue;
        }
        let desc = apply_memory_episodic_policy(tname, desc, &mut params, allow_episodic);
        tools.push(json!({ "name": tname, "description": desc, "input_schema": params }));
    }
    if is_assistant {
        for (tname, desc, params) in skill_memory_ma_tools() {
            tools.push(json!({ "name": tname, "description": desc, "input_schema": params }));
        }
    }
    if include_sub_agents {
        for (tname, desc, params) in sub_agent_tools(true, is_assistant) {
            tools.push(json!({ "name": tname, "description": desc, "input_schema": params }));
        }
    }
    for (tname, desc, params) in core_meta_and_session_tools() {
        tools.push(json!({ "name": tname, "description": desc, "input_schema": params }));
    }
    for (tname, desc, params) in coding_and_pty_tools() {
        tools.push(json!({ "name": tname, "description": desc, "input_schema": params }));
    }
    if is_assistant {
        tools.retain(|t| {
            t.get("name")
                .and_then(|v| v.as_str())
                .map(is_assistant_tool_allowed)
                .unwrap_or(false)
        });
    } else if !allow_memory_tools {
        tools.retain(|t| {
            t.get("name")
                .and_then(|v| v.as_str())
                .map(is_agent_chat_tool_allowed)
                .unwrap_or(false)
        });
    }
    if !include_nested {
        tools.retain(|t| {
            t.get("name")
                .and_then(|v| v.as_str())
                .map(|n| is_primary_tool(n, is_assistant, allow_memory_tools))
                .unwrap_or(false)
        });
    }
    tools.sort_by(|a, b| {
        let na = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let nb = b.get("name").and_then(|v| v.as_str()).unwrap_or("");
        na.cmp(nb)
    });
    json!(tools)
}

pub(super) fn sub_agent_base_tools(
    allow_tools: bool,
    can_write: bool,
    is_ma_agent: bool,
    browser_enabled: bool,
) -> Vec<(&'static str, &'static str, Value)> {
    let mut list: Vec<(&'static str, &'static str, Value)> = Vec::new();
    if allow_tools {
        list.push((
            "list_files",
            "List files and directories inside the active workspace or a specified directory path.",
            json!({ "type": "object", "properties": { "path": { "type": "string" } } }),
        ));
        list.push((
            "glob_files",
            "Recursively find files matching a glob pattern (e.g. '*.rs', '**/*.tsx').",
            json!({ "type": "object", "properties": { "pattern": { "type": "string" }, "path": { "type": "string" }, "max_results": { "type": "integer" } }, "required": ["pattern"] }),
        ));
        list.push((
            "read_file",
            "Read the text contents of a file from disk with line numbers.",
            json!({ "type": "object", "properties": { "path": { "type": "string" }, "start_line": { "type": "integer" }, "end_line": { "type": "integer" } }, "required": ["path"] }),
        ));
        list.push((
            "grep_search",
            "Recursively search for literal text or regex across workspace files.",
            json!({ "type": "object", "properties": { "query": { "type": "string" }, "path": { "type": "string" }, "regex": { "type": "boolean" }, "case_insensitive": { "type": "boolean" }, "glob": { "type": "string" }, "max_results": { "type": "integer" } }, "required": ["query"] }),
        ));
        if can_write {
            list.push((
                "write_file",
                "Create or overwrite a file with UTF-8 text content.",
                json!({ "type": "object", "properties": { "path": { "type": "string" }, "content": { "type": "string" } }, "required": ["path", "content"] }),
            ));
            list.push((
                "edit_file",
                "Surgically patch an existing file by replacing an exact target snippet with replacement text.",
                json!({ "type": "object", "properties": { "path": { "type": "string" }, "target": { "type": "string" }, "replacement": { "type": "string" }, "replace_all": { "type": "boolean" } }, "required": ["path", "target", "replacement"] }),
            ));
            list.push((
                "delete_file",
                "Delete a single file or empty directory within permitted paths.",
                json!({ "type": "object", "properties": { "path": { "type": "string" } }, "required": ["path"] }),
            ));
        }
        list.push((
            "run_powershell",
            "Execute a Windows PowerShell command in the workspace and return stdout, stderr, and exit code.",
            json!({ "type": "object", "properties": { "command": { "type": "string" }, "cwd": { "type": "string" } }, "required": ["command"] }),
        ));
        if is_ma_agent {
            list.push((
                "create_document",
                "Generate a downloadable file (pdf, docx, xlsx, csv).",
                json!({ "type": "object", "properties": { "format": { "type": "string", "description": "One of: pdf, docx, xlsx, csv" }, "title": { "type": "string" }, "content": { "type": "string" } }, "required": ["format", "title", "content"] }),
            ));
            if browser_enabled {
                list.extend([
                    (
                        "browser_navigate",
                        "Open a URL in Zeto's built-in in-app browser. Reuse the existing open tab first; only set new_tab=true when preserving the current page or asked for a new tab.",
                        json!({ "type": "object", "properties": { "url": { "type": "string" }, "new_tab": { "type": "boolean" } }, "required": ["url"] }),
                    ),
                    (
                        "browser_read",
                        "Read live rendered page text and interactive elements from the built-in browser.",
                        json!({ "type": "object", "properties": {} }),
                    ),
                    (
                        "browser_snapshot",
                        "Capture a compact AXTree snapshot of the active browser tab with stable refs (e.g. e1, e2).",
                        json!({ "type": "object", "properties": { "max_refs": { "type": "integer" } } }),
                    ),
                    (
                        "browser_network",
                        "Read captured network requests and console logs from the active browser tab.",
                        json!({ "type": "object", "properties": { "limit": { "type": "integer" } } }),
                    ),
                    (
                        "browser_click",
                        "Click an element in the built-in browser by AXTree ref (e.g. 'e1'), CSS selector, visible text, or (x,y).",
                        json!({ "type": "object", "properties": { "ref": { "type": "string" }, "selector": { "type": "string" }, "text": { "type": "string" }, "x": { "type": "integer" }, "y": { "type": "integer" } } }),
                    ),
                    (
                        "browser_type",
                        "Type text into the built-in browser (by AXTree ref or CSS selector).",
                        json!({ "type": "object", "properties": { "ref": { "type": "string" }, "text": { "type": "string" }, "selector": { "type": "string" }, "clear": { "type": "boolean" }, "press_enter": { "type": "boolean" } }, "required": ["text"] }),
                    ),
                    (
                        "browser_select",
                        "Select an option value in a <select> dropdown by AXTree ref or CSS selector.",
                        json!({ "type": "object", "properties": { "ref": { "type": "string" }, "selector": { "type": "string" }, "value": { "type": "string" } }, "required": ["value"] }),
                    ),
                    (
                        "browser_drag",
                        "Drag between AXTree refs (from_ref/to_ref) or coordinates in the built-in browser.",
                        json!({ "type": "object", "properties": { "from_ref": { "type": "string" }, "to_ref": { "type": "string" }, "from_x": { "type": "number" }, "from_y": { "type": "number" }, "to_x": { "type": "number" }, "to_y": { "type": "number" }, "normalized": { "type": "boolean" } } }),
                    ),
                    (
                        "browser_wait",
                        "Wait for ms (50-10000) or until a CSS selector appears in the built-in browser.",
                        json!({ "type": "object", "properties": { "ms": { "type": "integer" }, "selector": { "type": "string" } } }),
                    ),
                    (
                        "browser_fetch",
                        "Fetch and read a live web page natively. Set render_js=true for JS-rendered pages.",
                        json!({ "type": "object", "properties": { "url": { "type": "string" }, "render_js": { "type": "boolean" } }, "required": ["url"] }),
                    ),
                    (
                        "browser_screenshot",
                        "Capture a screenshot of the active tab or a URL in the built-in browser.",
                        json!({ "type": "object", "properties": { "url": { "type": "string" } } }),
                    ),
                    (
                        "browser_close",
                        "Close the built-in in-app browser (all tabs by default, or set all_tabs=false to close only the active tab).",
                        json!({ "type": "object", "properties": { "all_tabs": { "type": "boolean" } } }),
                    ),
                ]);
            }
        }
    }
    list.push((
        "web_search",
        "Fast built-in web search using the PC's internet. Cleans HTML/tracking noise, deduplicates, and ranks results. Set fetch_top=true to also extract clean text excerpts from the top 2 pages.",
        json!({ "type": "object", "properties": { "query": { "type": "string" }, "limit": { "type": "integer" }, "fetch_top": { "type": "boolean" } }, "required": ["query"] }),
    ));
    list.extend(skill_and_mcp_tools(false));
    list.extend([
        (
            "org_get_finance",
            "Inspect My Org Revenue, Profit/Loss, category spend breakdown, and Accountant ledger.",
            json!({ "type": "object", "properties": {} }),
        ),
        (
            "org_record_finance",
            "Accountant tool: record a revenue or spend entry (including custom categories or employee salary spend) into the WGO Revenue & Spend graph.",
            json!({
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["revenue", "spend"] },
                    "category": { "type": "string" },
                    "amountUsd": { "type": "number" },
                    "description": { "type": "string" },
                    "employeeId": { "type": "string" },
                    "date": { "type": "string" }
                },
                "required": ["kind", "category", "amountUsd"]
            }),
        ),
    ]);
    if is_ma_agent {
        for (tname, desc, params) in planning_and_schedule_tools() {
            if is_ma_agent_tool_allowed(tname, allow_tools, can_write, browser_enabled) {
                list.push((tname, desc, params));
            }
        }
        list.push((
            "ask_agent",
            "Send a non-interrupting mid-task message or question to the Main Assistant (to: 'main').",
            json!({
                "type": "object",
                "properties": {
                    "to": { "type": "string", "description": "Use 'main' for the Main Assistant." },
                    "message": { "type": "string", "description": "Message or question for the Main Assistant." }
                },
                "required": ["to", "message"]
            }),
        ));
    } else {
        list.extend(sub_agent_tools(false, false));
    }
    list
}

pub(super) fn sub_agent_gemini_tools_spec(
    allow_tools: bool,
    can_write: bool,
    is_ma_agent: bool,
    browser_enabled: bool,
) -> Value {
    let mut decls: Vec<Value> = sub_agent_base_tools(allow_tools, can_write, is_ma_agent, browser_enabled)
        .into_iter()
        .map(|(n, d, p)| json!({ "name": n, "description": d, "parameters": gemini_schema(&p) }))
        .collect();
    decls.sort_by(|a, b| {
        let na = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let nb = b.get("name").and_then(|v| v.as_str()).unwrap_or("");
        na.cmp(nb)
    });
    json!([{ "functionDeclarations": decls }])
}

pub(super) fn sub_agent_openai_tools_spec(
    allow_tools: bool,
    can_write: bool,
    is_ma_agent: bool,
    browser_enabled: bool,
) -> Value {
    let tools: Vec<Value> = sub_agent_base_tools(allow_tools, can_write, is_ma_agent, browser_enabled)
        .into_iter()
        .map(|(n, d, p)| json!({ "type": "function", "function": { "name": n, "description": d, "parameters": p } }))
        .collect();
    json!(tools)
}

pub(super) fn sub_agent_anthropic_tools_spec(
    allow_tools: bool,
    can_write: bool,
    is_ma_agent: bool,
    browser_enabled: bool,
) -> Value {
    let tools: Vec<Value> = sub_agent_base_tools(allow_tools, can_write, is_ma_agent, browser_enabled)
        .into_iter()
        .map(|(n, d, p)| json!({ "name": n, "description": d, "input_schema": p }))
        .collect();
    json!(tools)
}
