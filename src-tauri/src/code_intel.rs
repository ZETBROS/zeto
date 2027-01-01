use regex::Regex;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    "__pycache__",
    ".venv",
    "venv",
];

const CODE_EXTS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "java", "kt", "cs", "c", "h", "cpp",
    "hpp", "cc",
];

#[derive(Debug, Clone)]
struct SymbolHit {
    name: String,
    kind: &'static str,
    file: String,
    line: usize,
    signature: String,
    exported: bool,
}

fn is_code_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| CODE_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn collect_code_files(root: &Path, out: &mut Vec<PathBuf>, max_files: usize) {
    if out.len() >= max_files {
        return;
    }
    if root.is_file() {
        if is_code_file(root) {
            out.push(root.to_path_buf());
        }
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) {
                dirs.push(p);
            }
        } else if is_code_file(&p) {
            out.push(p);
            if out.len() >= max_files {
                return;
            }
        }
    }
    dirs.sort();
    for d in dirs {
        collect_code_files(&d, out, max_files);
        if out.len() >= max_files {
            return;
        }
    }
}

fn rel_display(base: &Path, file: &Path) -> String {
    file.strip_prefix(base)
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/")
}

fn extract_symbols_in_file(base: &Path, path: &Path) -> Vec<SymbolHit> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let rel = rel_display(base, path);

    static RS_RE: OnceLock<Regex> = OnceLock::new();
    static TS_RE: OnceLock<Regex> = OnceLock::new();
    static PY_RE: OnceLock<Regex> = OnceLock::new();
    static GO_RE: OnceLock<Regex> = OnceLock::new();
    static C_RE: OnceLock<Regex> = OnceLock::new();

    let mut hits = Vec::new();
    match ext.as_str() {
        "rs" => {
            let re = RS_RE.get_or_init(|| {
                Regex::new(
                    r"^\s*(pub(?:\([^)]*\))?\s+)?(?:async\s+|unsafe\s+|const\s+)?(fn|struct|enum|trait|type|const|static|mod)\s+([A-Za-z_][A-Za-z0-9_]*)",
                )
                .unwrap()
            });
            for (idx, line) in text.lines().enumerate() {
                if let Some(c) = re.captures(line) {
                    let exported = c.get(1).is_some();
                    let kw = c.get(2).map(|m| m.as_str()).unwrap_or("symbol");
                    let name = c.get(3).map(|m| m.as_str()).unwrap_or("").to_string();
                    let kind = match kw {
                        "fn" => "function",
                        "struct" => "struct",
                        "enum" => "enum",
                        "trait" => "trait",
                        "type" => "type",
                        "const" | "static" => "const",
                        "mod" => "module",
                        _ => "symbol",
                    };
                    hits.push(SymbolHit {
                        name,
                        kind,
                        file: rel.clone(),
                        line: idx + 1,
                        signature: line.trim().chars().take(160).collect(),
                        exported,
                    });
                }
            }
        }
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => {
            let re = TS_RE.get_or_init(|| {
                Regex::new(
                    r"^\s*(export\s+(?:default\s+)?)?(?:declare\s+)?(?:async\s+)?(function|class|interface|type|enum|const)\s+([A-Za-z_$][A-Za-z0-9_$]*)",
                )
                .unwrap()
            });
            for (idx, line) in text.lines().enumerate() {
                if let Some(c) = re.captures(line) {
                    let exported = c.get(1).is_some();
                    let kw = c.get(2).map(|m| m.as_str()).unwrap_or("symbol");
                    let name = c.get(3).map(|m| m.as_str()).unwrap_or("").to_string();
                    let kind = match kw {
                        "function" => "function",
                        "class" => "class",
                        "interface" => "interface",
                        "type" => "type",
                        "enum" => "enum",
                        "const" => "const",
                        _ => "symbol",
                    };
                    hits.push(SymbolHit {
                        name,
                        kind,
                        file: rel.clone(),
                        line: idx + 1,
                        signature: line.trim().chars().take(160).collect(),
                        exported,
                    });
                }
            }
        }
        "py" => {
            let re = PY_RE.get_or_init(|| {
                Regex::new(r"^\s*(?:async\s+)?(def|class)\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap()
            });
            for (idx, line) in text.lines().enumerate() {
                if let Some(c) = re.captures(line) {
                    let kw = c.get(1).map(|m| m.as_str()).unwrap_or("symbol");
                    let name = c.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
                    let kind = if kw == "def" { "function" } else { "class" };
                    let exported = !name.starts_with('_');
                    hits.push(SymbolHit {
                        name,
                        kind,
                        file: rel.clone(),
                        line: idx + 1,
                        signature: line.trim().chars().take(160).collect(),
                        exported,
                    });
                }
            }
        }
        "go" => {
            let re = GO_RE.get_or_init(|| {
                Regex::new(r"^\s*(func|type|const|var)\s+(?:\([^)]*\)\s+)?([A-Za-z_][A-Za-z0-9_]*)")
                    .unwrap()
            });
            for (idx, line) in text.lines().enumerate() {
                if let Some(c) = re.captures(line) {
                    let kw = c.get(1).map(|m| m.as_str()).unwrap_or("symbol");
                    let name = c.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
                    let exported = name.chars().next().map(|ch| ch.is_uppercase()).unwrap_or(false);
                    let kind = match kw {
                        "func" => "function",
                        "type" => "type",
                        _ => "const",
                    };
                    hits.push(SymbolHit {
                        name,
                        kind,
                        file: rel.clone(),
                        line: idx + 1,
                        signature: line.trim().chars().take(160).collect(),
                        exported,
                    });
                }
            }
        }
        _ => {
            let re = C_RE.get_or_init(|| {
                Regex::new(
                    r"^\s*(?:public|private|protected|static|internal|export|virtual|override|\s)*(class|struct|interface|enum)\s+([A-Za-z_][A-Za-z0-9_]*)",
                )
                .unwrap()
            });
            for (idx, line) in text.lines().enumerate() {
                if let Some(c) = re.captures(line) {
                    let kw = c.get(1).map(|m| m.as_str()).unwrap_or("symbol");
                    let name = c.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
                    let kind = match kw {
                        "class" => "class",
                        "struct" => "struct",
                        "interface" => "interface",
                        "enum" => "enum",
                        _ => "symbol",
                    };
                    hits.push(SymbolHit {
                        name,
                        kind,
                        file: rel.clone(),
                        line: idx + 1,
                        signature: line.trim().chars().take(160).collect(),
                        exported: line.contains("public"),
                    });
                }
            }
        }
    }
    hits
}

pub fn find_symbols(
    workspace: &Path,
    target_path: Option<&Path>,
    query: Option<&str>,
    kind_filter: Option<&str>,
    max_results: usize,
) -> Value {
    let root = target_path.unwrap_or(workspace);
    let mut files = Vec::new();
    collect_code_files(root, &mut files, 1500);
    let q_low = query.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());
    let k_low = kind_filter.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());
    let cap = max_results.clamp(1, 200);

    let mut symbols: Vec<Value> = Vec::new();
    let mut total_matched = 0usize;
    for f in files {
        for sym in extract_symbols_in_file(workspace, &f) {
            if let Some(ref kf) = k_low {
                if sym.kind != kf.as_str() {
                    continue;
                }
            }
            if let Some(ref qf) = q_low {
                if !sym.name.to_ascii_lowercase().contains(qf) {
                    continue;
                }
            }
            total_matched += 1;
            if symbols.len() < cap {
                symbols.push(json!({
                    "name": sym.name,
                    "kind": sym.kind,
                    "file": sym.file,
                    "line": sym.line,
                    "exported": sym.exported,
                    "signature": sym.signature,
                }));
            }
        }
    }
    json!({
        "ok": true,
        "total": total_matched,
        "returned": symbols.len(),
        "symbols": symbols,
    })
}

pub fn goto_definition(
    workspace: &Path,
    symbol: &str,
    target_path: Option<&Path>,
    context_file: Option<&str>,
    max_results: usize,
) -> Value {
    let sym_name = symbol.trim();
    if sym_name.is_empty() {
        return json!({ "ok": false, "error": "symbol is required." });
    }
    let root = target_path.unwrap_or(workspace);
    let mut files = Vec::new();
    collect_code_files(root, &mut files, 1500);
    let ctx_norm = context_file
        .map(|s| s.trim().replace('\\', "/").to_ascii_lowercase())
        .unwrap_or_default();

    let mut ranked: Vec<(i32, SymbolHit, String)> = Vec::new();
    for f in files {
        let defs: Vec<SymbolHit> = extract_symbols_in_file(workspace, &f)
            .into_iter()
            .filter(|s| s.name == sym_name)
            .collect();
        if defs.is_empty() {
            continue;
        }
        let content = std::fs::read_to_string(&f).unwrap_or_default();
        let all_lines: Vec<&str> = content.lines().collect();
        for d in defs {
            let mut score = 10i32;
            if !ctx_norm.is_empty() && d.file.to_ascii_lowercase() == ctx_norm {
                score += 20;
            }
            if d.exported {
                score += 5;
            }
            if matches!(d.kind, "function" | "struct" | "enum" | "trait" | "class" | "interface") {
                score += 3;
            }
            let s_idx = d.line.saturating_sub(2);
            let e_idx = (d.line + 2).min(all_lines.len());
            let snippet = all_lines[s_idx..e_idx]
                .iter()
                .enumerate()
                .map(|(off, l)| format!("{}: {}", s_idx + off + 1, l))
                .collect::<Vec<_>>()
                .join("\n");
            ranked.push((score, d, snippet));
        }
    }
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.file.cmp(&b.1.file)).then_with(|| a.1.line.cmp(&b.1.line)));
    let cap = max_results.clamp(1, 20);
    let total = ranked.len();
    let definitions: Vec<Value> = ranked
        .into_iter()
        .take(cap)
        .map(|(_, d, snippet)| {
            json!({
                "name": d.name,
                "kind": d.kind,
                "file": d.file,
                "line": d.line,
                "exported": d.exported,
                "signature": d.signature,
                "snippet": snippet,
            })
        })
        .collect();
    json!({
        "ok": true,
        "symbol": sym_name,
        "total": total,
        "definitions": definitions,
    })
}

pub fn find_references(
    workspace: &Path,
    symbol: &str,
    target_path: Option<&Path>,
    max_results: usize,
) -> Value {
    let sym_name = symbol.trim();
    if sym_name.is_empty() {
        return json!({ "ok": false, "error": "symbol is required." });
    }
    let root = target_path.unwrap_or(workspace);
    let mut files = Vec::new();
    collect_code_files(root, &mut files, 1500);
    let pattern = format!(r"\b{}\b", regex::escape(sym_name));
    let Ok(re) = Regex::new(&pattern) else {
        return json!({ "ok": false, "error": "Invalid symbol name." });
    };
    let cap = max_results.clamp(1, 200);
    let mut refs: Vec<Value> = Vec::new();
    let mut total = 0usize;

    for f in files {
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        let def_lines: std::collections::HashSet<usize> = extract_symbols_in_file(workspace, &f)
            .into_iter()
            .filter(|s| s.name == sym_name)
            .map(|s| s.line)
            .collect();
        let rel = rel_display(workspace, &f);
        for (idx, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || trimmed.starts_with('#') || trimmed.starts_with('*') {
                continue;
            }
            if re.is_match(line) {
                total += 1;
                if refs.len() < cap {
                    refs.push(json!({
                        "file": rel,
                        "line": idx + 1,
                        "role": if def_lines.contains(&(idx + 1)) { "definition" } else { "reference" },
                        "preview": line.trim().chars().take(160).collect::<String>(),
                    }));
                }
            }
        }
    }

    json!({
        "ok": true,
        "symbol": sym_name,
        "total": total,
        "returned": refs.len(),
        "references": refs,
    })
}

// ── Lightweight LSP stdio JSON-RPC diagnostics client ───────────────────────

pub(crate) fn encode_lsp_message(payload: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(payload).unwrap_or_default();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(&body);
    out
}

pub(crate) fn read_lsp_message<R: BufRead>(reader: &mut R) -> Option<Value> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut header = String::new();
        let n = reader.read_line(&mut header).ok()?;
        if n == 0 {
            return None;
        }
        let h = header.trim();
        if h.is_empty() {
            break;
        }
        if let Some(val) = h.to_ascii_lowercase().strip_prefix("content-length:") {
            content_length = val.trim().parse::<usize>().ok();
        }
    }
    let len = content_length?;
    if len > 16 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}

fn lsp_server_for_file(file: &Path) -> Option<(&'static str, &'static [&'static str], &'static str)> {
    let ext = file.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "rs" => Some(("rust-analyzer", &[], "rust")),
        "ts" | "tsx" | "js" | "jsx" => Some(("typescript-language-server", &["--stdio"], "typescript")),
        "py" => Some(("pyright-langserver", &["--stdio"], "python")),
        "go" => Some(("gopls", &[], "go")),
        _ => None,
    }
}

fn file_path_to_uri(path: &Path) -> String {
    let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let s = canon.to_string_lossy().replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s);
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

pub fn lsp_diagnostics(workspace: &Path, file_path: &Path, timeout_ms: u64) -> Value {
    let Some((bin, args, lang_id)) = lsp_server_for_file(file_path) else {
        return json!({
            "ok": false,
            "error": "No LSP mapping for this file extension (supports .rs, .ts/.tsx/.js/.jsx, .py, .go)."
        });
    };
    let Ok(text) = std::fs::read_to_string(file_path) else {
        return json!({ "ok": false, "error": format!("Cannot read file: {}", file_path.display()) });
    };

    let mut cmd = Command::new(bin);
    cmd.args(args)
        .current_dir(workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return json!({
                "ok": false,
                "lspAvailable": false,
                "server": bin,
                "error": format!("Language server '{bin}' not available on PATH: {e}"),
            });
        }
    };

    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill();
        return json!({ "ok": false, "error": "Failed to open LSP stdin." });
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        return json!({ "ok": false, "error": "Failed to open LSP stdout." });
    };

    let root_uri = file_path_to_uri(workspace);
    let doc_uri = file_path_to_uri(file_path);
    let init_msg = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "processId": std::process::id(),
            "rootUri": root_uri,
            "capabilities": {
                "textDocument": {
                    "publishDiagnostics": {}
                }
            }
        }
    });
    let _ = stdin.write_all(&encode_lsp_message(&init_msg));
    let _ = stdin.flush();

    let (tx, rx) = std::sync::mpsc::channel::<Value>();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        while let Some(msg) = read_lsp_message(&mut reader) {
            if tx.send(msg).is_err() {
                break;
            }
        }
    });

    let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(500, 15_000));
    let mut initialized = false;
    let mut diagnostics: Vec<Value> = Vec::new();
    let mut got_diags = false;

    while Instant::now() < deadline {
        let rem = deadline.saturating_duration_since(Instant::now()).min(Duration::from_millis(250));
        match rx.recv_timeout(rem) {
            Ok(msg) => {
                if !initialized && msg.get("id") == Some(&json!(1)) {
                    initialized = true;
                    let _ = stdin.write_all(&encode_lsp_message(&json!({
                        "jsonrpc": "2.0",
                        "method": "initialized",
                        "params": {}
                    })));
                    let _ = stdin.write_all(&encode_lsp_message(&json!({
                        "jsonrpc": "2.0",
                        "method": "textDocument/didOpen",
                        "params": {
                            "textDocument": {
                                "uri": doc_uri,
                                "languageId": lang_id,
                                "version": 1,
                                "text": text,
                            }
                        }
                    })));
                    let _ = stdin.flush();
                } else if msg.get("method").and_then(|v| v.as_str()) == Some("textDocument/publishDiagnostics") {
                    if let Some(arr) = msg.pointer("/params/diagnostics").and_then(|v| v.as_array()) {
                        for d in arr {
                            let sev = match d.get("severity").and_then(|v| v.as_u64()).unwrap_or(1) {
                                1 => "error",
                                2 => "warning",
                                3 => "info",
                                _ => "hint",
                            };
                            diagnostics.push(json!({
                                "severity": sev,
                                "line": d.pointer("/range/start/line").and_then(|v| v.as_u64()).unwrap_or(0) + 1,
                                "col": d.pointer("/range/start/character").and_then(|v| v.as_u64()).unwrap_or(0) + 1,
                                "code": d.get("code").cloned().unwrap_or(Value::Null),
                                "source": d.get("source").cloned().unwrap_or(Value::Null),
                                "message": d.get("message").and_then(|v| v.as_str()).unwrap_or(""),
                            }));
                        }
                        got_diags = true;
                        break;
                    }
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    let _ = stdin.write_all(&encode_lsp_message(&json!({ "jsonrpc": "2.0", "id": 2, "method": "shutdown" })));
    let _ = stdin.write_all(&encode_lsp_message(&json!({ "jsonrpc": "2.0", "method": "exit" })));
    let _ = stdin.flush();
    let _ = child.kill();
    let _ = child.wait();

    json!({
        "ok": true,
        "lspAvailable": true,
        "server": bin,
        "file": rel_display(workspace, file_path),
        "timedOut": !got_diags,
        "count": diagnostics.len(),
        "diagnostics": diagnostics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn extracts_symbols_defs_and_refs_across_languages() {
        let ws = std::env::temp_dir().join(format!("zeto-intel-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(
            ws.join("lib.rs"),
            "pub struct Config {}\npub fn build_app(cfg: Config) {\n    // build_app comment\n    println!(\"ok\");\n}\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("main.ts"),
            "export interface UserItem { id: string }\nexport function renderUser(u: UserItem) { return u.id; }\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("helper.py"),
            "class Worker:\n    def run_job(self):\n        pass\n",
        )
        .unwrap();

        let syms = find_symbols(&ws, None, None, None, 50);
        assert!(syms["total"].as_u64().unwrap() >= 5);

        let def = goto_definition(&ws, "build_app", None, Some("lib.rs"), 5);
        assert_eq!(def["definitions"][0]["file"], json!("lib.rs"));
        assert_eq!(def["definitions"][0]["line"], json!(2));

        let refs = find_references(&ws, "build_app", None, 20);
        // Comment line skipped, definition line included.
        assert_eq!(refs["total"], json!(1));
        assert_eq!(refs["references"][0]["role"], json!("definition"));

        let _ = std::fs::remove_dir_all(ws);
    }

    #[test]
    fn lsp_content_length_framing_roundtrip() {
        let msg = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" });
        let bytes = encode_lsp_message(&msg);
        let mut cursor = Cursor::new(bytes);
        let decoded = read_lsp_message(&mut cursor).unwrap();
        assert_eq!(decoded, msg);
    }
}
