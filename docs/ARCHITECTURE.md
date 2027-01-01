# Zeto Architecture

Zeto (by ZetBros) is a local-first, cross-platform desktop AI agent harness built with a pure Rust backend, Tauri 2 native desktop shell, an embedded Axum HTTP/SSE server, an embedded `redb` key-value database, and a React 19 + TypeScript + Vite 6 frontend.

## Design Principles

- **Pure Rust Runtime:** Core orchestration, storage, credentials, diffing, workflows, browser automation (CDP), MCP pooling, messaging connectors, backups, and diagnostics run in Rust without requiring Node.js, Python, Docker, Redis, or external databases at runtime.
- **Local-First & Zero-Collision Networking:** The desktop shell launches an embedded Axum server bound strictly to `127.0.0.1:0` (OS-assigned ephemeral port) so Zeto never collides with existing local services.
- **Defense in Depth:** Every non-public API request requires a per-session cryptographic Bearer token, strict CORS allowlisting, workspace-scoped permission enforcement, and encrypted secret storage.
- **Cross-Platform Parity:** Platform-specific security, shell execution, TLS, and webview engines are abstracted behind clean Rust `#[cfg(...)]` boundaries targeting Windows, macOS, and Linux.

---

## System Topology

```mermaid
flowchart TD
    subgraph Desktop["Tauri 2 Desktop Shell (Single-Instance)"]
        UI["React 19 + Vite 6 Frontend"]
        IPC["Tauri IPC Commands (window, updater, in-app browser)"]
        ChildWV["Child Webviews (In-App Browser, CDP :9230)"]
        Popup["Independent Popup Chat Windows"]
    end

    subgraph Runtime["Embedded Rust Core (Tokio Multi-Thread)"]
        Axum["Axum 0.8 Server (127.0.0.1:0 + Bearer Auth)"]
        CORS["Origin Allowlist & 24 MB Body Limit"]
        LLM["LLM Orchestrator & Tool Loop"]
        Perm["Permission Gate (Sandbox / Standard / Full)"]
        WF["Workflow Engine & Cron / Event Scheduler"]
        MCP["MCP Pool (HTTP/SSE & stdio JSON-RPC)"]
        Vault["Shadow Vault (SHA-256 + zlib + Myers Diff)"]
        Guard["Skill Guard & Emergency Pause Gate"]
        BrowserSvc["Browser Service (CDP) & Desktop Controls"]
        Conn["Messaging Connectors & Mobile Companion"]
        Org["My Org & WGO Governance / Finance"]
        TTS["Local TTS Engine & Voice Call Sessions"]
        Crash["Panic Hook & Crash Reporter"]
    end

    subgraph Storage["Local Data Directory (<data_dir>)"]
        Redb["zeto.redb (12 Embedded Tables)"]
        Blobs["snapshots/blobs/<xx>/<sha256>.z"]
        Cache["tool_cache/ & artifacts/ & bug-reports/"]
        Mem["memory/ & skills/"]
    end

    subgraph OS["OS Platform Layers"]
        Creds["DPAPI / macOS Keychain / Linux Secret Service"]
        Shell["pwsh / powershell.exe or POSIX Shell"]
        WVEngine["WebView2 / WKWebView / WebKitGTK"]
    end

    UI <-->|"HTTP + SSE (Bearer Token)"| Axum
    UI <-->|"invoke()"| IPC
    IPC --> ChildWV
    IPC --> Popup
    Axum --- CORS
    Axum --> LLM
    Axum --> WF
    Axum --> Vault
    Axum --> Org
    Axum --> Conn
    Axum --> TTS
    Axum --> Crash
    LLM --> Perm
    LLM --> MCP
    LLM --> Guard
    LLM --> BrowserSvc
    LLM --> Vault
    WF --> MCP
    WF --> BrowserSvc
    Runtime --> Redb
    Vault --> Blobs
    Runtime --> Cache
    Runtime --> Mem
    Runtime --> Creds
    Perm --> Shell
    Desktop --> WVEngine
```

---

## Core Components

### 1. Tauri 2 Desktop Shell (`src-tauri/src/lib.rs`)

- **Single-Instance Guard:** Registered before opening `zeto.redb` or binding a port. A second launch focuses the existing `main` window and exits cleanly to prevent database locks.
- **Frameless Window Chrome:** Custom title bar controls (`window_minimize`, `window_toggle_maximize`, `window_is_maximized`, `window_close`) with desktop minimum size `1080×680` (default `1440×900`).
- **Independent Popup Chat Windows:** `open_agent_popup_window` opens detached top-level windows (`index.html?popupChat=<id>`) using `WebviewUrl::App` so minimizing the main window keeps popups active.
- **Embedded Child Webviews:** `inapp_browser_sync`, `inapp_browser_navigate`, `inapp_browser_nav`, `inapp_browser_close`, `inapp_browser_hide_all`, and `inapp_browser_url` manage per-tab native browser views positioned inside the Right Workbench. When the agent operates a page, `inapp_browser_set_agent_lock` renders a non-interactive lock border and animated pointer overlay via `inapp_browser_move_cursor`.
- **Headless / Web-Only Mode:** Passing `--web-only` or setting `ZETO_WEB_ONLY=1` runs the embedded Axum API without creating a desktop window (defaulting to port `4201` or `ZET_OPERATOR_PORT`).
- **Signed Updater Commands:** `updater_get_status`, `updater_check`, `updater_download_and_install`, and `updater_restart` integrate with `tauri-plugin-updater` and `tauri-plugin-process`, enforcing HTTPS endpoints (allowing loopback only for local testing) and emitting `zeto:updater-progress` events.

### 2. Embedded Axum Server & Local API Security (`src-tauri/src/server.rs`)

- **Dynamic Ephemeral Port:** Binds to `127.0.0.1:0` by default (overridable via `ZET_OPERATOR_PORT`). Once bound, the port and session token are stored in `ApiRuntimeState` and handed to the frontend via the `get_api_connection_info` Tauri IPC command.
- **Per-Session Bearer Token:** On startup, `generate_session_token()` creates 32 bytes from the OS CSPRNG, base64url-encoded (no padding). Middleware `require_api_auth` validates `Authorization: Bearer <token>` using constant-time byte comparison (`constant_time_str_eq`).
- **Scoped Query Tokens:** Allowed only on `GET` requests to `/api/events`, `/api/browser/stream`, and non-scriptable `/api/docs/*` downloads (explicitly rejecting `.html`, `.htm`, and `.svg`).
- **Public Endpoints:** Limited strictly to `/api/health`, `/api/oauth/callback`, `/api/webhooks/*`, `/api/connectors/*/webhook`, and `/api/mobile/*` (each webhook/mobile endpoint performs its own HMAC/token authentication).
- **CORS & Request Limits:** Allows only Tauri origins (`http://tauri.localhost`, `https://tauri.localhost`, `tauri://localhost`) plus `127.0.0.1:4200` / `localhost:4200` in debug builds. Body payloads are capped at `24 MB` via `DefaultBodyLimit`.
- **Background Loops:** Startup spawns the schedule ticker, app event listener, Learn Mode ticker, enabled messaging connectors, and pending crash-report uploader.
- **SSE Event Bus:** A `tokio::sync::broadcast` channel (capacity `128`) powers `/api/events` for live UI updates across chats, workflows, system pause state, Org/WGO changes, and backups.

### 3. Embedded Database (`src-tauri/src/db.rs`)

Zeto persists structured state inside `<data_dir>/zeto.redb` using pure-Rust `redb` (version 2). `<data_dir>` resolves to the `ZETO_DATA_DIR` environment variable if set, or the OS application data directory (`<os_data_dir>/Zeto/data`).

| Table | Purpose |
| --- | --- |
| `groupies` | Project workspaces (Groupies), paths, agent instructions, shared memories, source files |
| `chats` | Standalone, Groupie, and Org/agent conversation threads and messages |
| `api_providers` | Model provider configurations, endpoints, encrypted keys, discovered model lists |
| `oauth_connections` | Optional OAuth connection state |
| `automations` | Scheduled tasks and triggers |
| `goals` | Long-running autonomous goal records |
| `plans` | Draft/approved execution plans and step lists |
| `tasks` | Actionable task items and statuses |
| `plugins` | Installed plugins and MCP server definitions |
| `ps_tabs` | Persistent shell tab metadata and output history |
| `kv_state` | Assistant profile, UI settings, routing, account profile, workflows, credentials, Shadow Vault manifests, Org/WGO governance & finance, emergency pause flag, crash-report config |
| `account_nicknames` | Uniqueness registry for optional local account handles |

On first open, `seed_if_empty()` initializes a default Groupie (`My Workspace`), head assistant profile, six provider slots (Anthropic Claude API, OpenAI API, Google Gemini API, DeepSeek API, Local/Ollama, xAI Grok API), one shell tab, UI defaults, routing defaults, and `migrate_plaintext_secrets()` upgrades any legacy plaintext secrets into encrypted envelopes.

File-backed subdirectories inside `<data_dir>` include:

- `snapshots/blobs/<xx>/<sha256>.z` — Shadow Vault zlib-compressed content-addressed blobs
- `artifacts/` — Generated documents and exported files
- `tool_cache/` — Offloaded oversized tool outputs (> 24 KB, pruned to 120 files / 64 MB / 7 days)
- `memory/` & `skills/` — Persistent skill-memory index and custom skill files
- `bug-reports/` — Sanitized local crash report JSON files (up to 50 retained)
- `runs/` — Shell run metadata

### 4. Frontend Stack (`src/`)

- **React 19.1 + TypeScript 5.8 + Vite 6.3** compiled into `dist/` and served directly by Tauri.
- **Content Security Policy:** `default-src 'self' ipc: http://ipc.localhost; script-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'` — allowing `connect-src` and `frame-src` only to Tauri IPC and `127.0.0.1:*`.
- **UI Architecture:**
  - `LeftSidebar` — Primary navigation (Assistant, Automations, Hub, Messenger, My Org, WGO, Groupies, pinned & standalone chats).
  - `CenterWorkspace` — Streaming chat renderer (with KaTeX math, inline generative widgets, thought summaries, compaction cards, approvals), Voice/Call stage, Automation Studio, Hub, Messenger, My Org, and WGO views.
  - `RightWorkbench` — Per-thread tabbed deck (Diff, Files, Shell, Browser, Canvas, Sub-agent inspector, Work item inspector, Vault History).
  - `SettingsModal` — Account, Skills, Model API Keys, Notifications, Archived, and Updates & Diagnostics.

---

## Cross-Platform Layers

| Subsystem | Windows | macOS | Linux |
| --- | --- | --- | --- |
| **Credential Encryption** | Native OS DPAPI (`crypt32` `CryptProtectData` / `CryptUnprotectData`, entropy `zeto.credential.vault.v1`, envelope `dpapi:v1:...`), zero external crates | AES-256-GCM (`aesgcm:v1:...`) with 32-byte master key in macOS Keychain (`/usr/bin/security`, service `com.zetbros.zeto`, account `vault-master-key-v1`) | AES-256-GCM (`aesgcm:v1:...`) with 32-byte master key in Secret Service (`secret-tool`, service `com.zetbros.zeto`, account `vault-master-key-v1`) |
| **Key Fallback** | User-bound DPAPI | `<data_dir>/.vault.key` with `0600` permissions | `<data_dir>/.vault.key` with `0600` permissions |
| **Shell Execution** | Persistent `pwsh.exe` or `powershell.exe` (`CREATE_NO_WINDOW`), commands executed via UTF-8 Base64 `ScriptBlock` to avoid quoting hangs | Persistent POSIX shell (`$SHELL`, `/bin/zsh`, `/bin/bash`, `/bin/sh`) | Persistent POSIX shell (`$SHELL`, `/bin/zsh`, `/bin/bash`, `/bin/sh`) |
| **Process Termination** | `taskkill /PID <pid> /T /F` | `pkill -TERM -P <pid>` + `kill -TERM <pid>` | `pkill -TERM -P <pid>` + `kill -TERM <pid>` |
| **Webview Engine** | WebView2 (dedicated profile dir + `--remote-debugging-port=9230` for in-app child tabs) | WKWebView (WebKit, minimum macOS 12.0) | WebKitGTK (WebKit) |
| **HTTP TLS Backend** | `native-tls` | `native-tls` | `rustls-tls` |
| **Packaging Targets** | NSIS (`currentUser` install mode) + updater artifacts | macOS app bundle (`.app` / `.dmg`) + updater artifacts | `.deb` + AppImage (`bundleMediaFramework: false`) |
| **Desktop Screen Control** | Window listing, UI Automation element inspection, screenshots, mouse/keyboard actions | Screenshots & supported actions | Screenshots & supported actions (UI Automation element tree is Windows-specific) |

---

## Permission Enforcement (`src-tauri/src/permissions.rs`)

Every file operation, shell command, browser interaction, desktop action, automation mutation, and skill/MCP operation passes through `PermissionLevel`:

| Level | File Access | Shell | Browser | Desktop Computer Use | Workflows / Skills / MCP |
| --- | --- | --- | --- | --- | --- |
| **Sandbox** | Read-only strictly inside workspace | Read-only command allowlist; blocks redirects, subshells, script execution, and out-of-workspace paths | Read-only (`navigate`, `read`, `snapshot`, `network`, `wait`, `fetch`, `screenshot`, `close`) | Disabled | Read-only / planning OK; creating, editing, running, or deleting blocked |
| **Standard** | Read & write strictly inside workspace | Workspace-scoped; blocks destructive OS/system commands and external mutations | Full interaction | Read-only (`list_windows`, `read_screen_elements`, `capture_desktop_screenshot`); `computer_action` blocked | Full access |
| **Full** | Unrestricted | Unrestricted | Full interaction | Full mouse/keyboard/window control | Full access |

Path containment (`is_within_workspace`) normalizes lexical components, strips Windows verbatim prefixes, and canonicalizes the deepest existing ancestor so symlinks, junctions, and `..` traversals cannot escape the active workspace.

---

## Diagnostics & Backup Boundaries

- **Crash Reporting (`src-tauri/src/crash_report.rs`):** A Rust panic hook and frontend error reporters save up to `50` local JSON reports under `<data_dir>/bug-reports/`. Before saving or uploading, all known vault secrets, inline secret patterns, URL query tokens, and user home directory paths are redacted to `~`. Uploads require explicit HTTPS endpoints (or loopback for local testing).
- **Portable Backups (`src-tauri/src/backup.rs`):** ZIP export writes `manifest.json`, structured tables (`chats`, `groupies`, `goals`, `plans`, `tasks`, `automations`, `workflows`, `hooks`, `assistant`), plus `memory/` and `skills/` while explicitly excluding API keys, OAuth tokens, and credential vaults. Imports enforce safe relative paths, per-entry (`16 MB`) and total (`128 MB`) limits, scan imported skills through Skill Guard, and force imported lifecycle hooks to `enabled: false`.
