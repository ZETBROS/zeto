# Zeto Features

This reference summarizes every major capability shipped in Zeto (by ZetBros), organized by subsystem.

---

## 1. Chat & Streaming

- **Multi-Provider Streaming:** Real-time Server-Sent Events (SSE) streaming against Anthropic Claude API, OpenAI API, Google Gemini API, DeepSeek API, xAI Grok API, and Local / OpenAI-compatible endpoints (such as Ollama).
- **Interleaved Thinking / Thoughts:** Live streaming status updates surface thinking phases alongside tool execution traces, capturing `thoughtSummary`, `thinkingDurationMs`, and `thinkingTokens` without polluting the final reply text.
- **Inline Context Compaction:** Long conversations compact cleanly inside the thread (with configurable `compactSizeTokens` thresholds, defaulting to `200,000` tokens for the assistant, plus manual compact endpoint `/api/chats/{id}/compact` and **Compact** execution mode).
- **Two-Layer Memory:** Core pinned preferences and profile facts inject directly into prompt context, while detailed and episodic memories are deferred and retrieved on demand to keep context windows lean.
- **Execution Modes:** `Task` (auto-tracks multi-step todos), `Plan` (draft-only planning card with approval before execution), `Goal` (autonomous loop with verification), and `Compact` (concise summarization).
- **Side Questions & Thread Control:** Enqueue lightweight side questions (`btw`) during active runs, answer interactive structured question cards (`UserQuestionCard`), fork conversations, search across all session transcripts, and pop out agent chats into standalone desktop windows.
- **Large Tool Output Offloading:** Tool responses over `24 KB` are automatically persisted to `<data_dir>/tool_cache/` with head/tail previews so the agent can inspect targeted slices without flooding context (pruned at 120 files, 64 MB total, 7-day age limit). Web search results use a 5-minute, 64-entry LRU cache.
- **Sub-Agent Delegation & Approvals:** Spawn background or interactive sub-agents with dedicated permission ceilings, inspect their messages and compact completion summaries in the workbench, and approve/deny sensitive commands or spawn requests inline.
- **Tool-Round Limits:** A turn may run up to `60` model rounds (`30` for sub-agents, `8` on voice calls). The last round gets no tools so you always receive a closing answer, and a step tells you when the limit ended the work. Override with the `maxToolRounds` and `maxSubAgentToolRounds` UI settings (`PATCH /api/settings`, clamped to `4`–`200`).
- **Runaway Guard:** The same tool calls returning the same results 3 rounds in a row nudge the model; at 5 rounds tool use is closed for the turn. Wait and status-polling calls are exempt.
- **Automatic Retries:** Rate limits and transient provider errors (408, 429, 500, 502, 503, 504, 529, connection and timeout failures) are retried up to 4 tries with exponential backoff, honouring `Retry-After` (at most 60 s of waiting in total, 5 s on voice calls). Auth, other 4xx, context-limit, and exhausted-quota errors fail at once. Retries run before the fallback model, and Stop or Emergency Pause cancels the wait.
- **Failure & Overflow Recovery:** A turn that fails after doing work saves the partial reply and tool steps with the error. A context overflow in a later round trims older tool output and retries once. Errors sent inside a successful reply are retried only if nothing had been output.
- **Claude Output Limits:** Up to `64,000` tokens on streamed turns and `16,000` on non-streamed calls for models that support it (`4,096` for voice calls and unrecognised model names). A tool call cut off by the limit is not run, and a cut-off answer says so.
- **Project Instructions:** `ZETO.md` and `AGENTS.md` at the workspace root are loaded into the prompt; nested ones are added when the agent's tools touch their folder. Where they disagree `ZETO.md` wins, and a size cap cuts `AGENTS.md` first. Capped at 32 KB per file and 64 KB per turn, confined to the workspace (links pointing outside are ignored), and ranked below your messages and Zeto's own rules.

---

## 2. Visual Workflows & Automations

Build, trigger, monitor, and debug node-based automations in **Automation Studio**:

- **Triggers:**
  - `trigger_manual` — Run on demand from the UI or API.
  - `trigger_schedule` — Cron-based schedules with preview (`next_schedule_runs`) and catch-up evaluation.
  - `trigger_webhook` — Signed HTTP GET/POST endpoints (`/api/webhooks/{id}`) verified with constant-time HMAC-SHA256 checks.
  - `trigger_app_event` — Internal application lifecycle event triggers.
- **Action & Logic Nodes:**
  - **AI & Agents:** `ai_agent`, `run_agent`
  - **Connectivity & Tools:** `http_request`, `mcp_tool`, `browser_action` (`navigate`, `snapshot`, `read_dom`, `click`, `type`, `close`)
  - **Code & Shell:** `powershell` (cross-platform shell), `code` (`node`, `python` / `py`, `sh` / `bash`)
  - **Files & Workspace:** `file_read`, `file_write`, `create_task`, `notify`
  - **Flow Control:** `if_condition`, `switch`, `for_each`, `merge`, `set_transform`, `delay`
- **Encrypted Workflow Credentials:** Store API tokens and headers securely via the OS-backed credential vault (referenced safely by ID — raw secrets are never exposed in public views or backup exports).
- **Execution Control & History:** Live run tracking, instant stop/cancellation (`AtomicBool` + `Notify`), execution cap (`MAX_NODE_STEPS = 64` per run), and retained execution log (up to `60` runs).
- **Lifecycle Hooks:** Configurable automation hooks persisted in `redb` (imported backups keep hooks disabled until manually reviewed and enabled).

---

## 3. Shadow Vault (Non-Git Version Control)

Automatic, zero-Git safety net for any local workspace folder without a `.git` repository:

- Pure-Rust SHA-256 content-addressed storage with fast zlib compression under `<data_dir>/snapshots/blobs/`.
- Automatic snapshots on turns and shell commands, plus manual named checkpoints.
- Myers `O((N+M)D)` unified diff with inline word-level highlighting and binary change detection.
- Two-step **dry-run preview** and automatic **"Before rollback"** / **"Before revert"** safety checkpoints before mutating any file.
- Full checkpoint rollback or **per-file revert** with strict workspace containment and read-only attribute handling.
- Full architecture & limits documented in [SHADOW-VAULT.md](./SHADOW-VAULT.md).

---

## 4. My Org & WGO (Governance & Finance)

Operate a structured multi-agent organization directly inside Zeto:

- **Org Chart (`My Org`):** Visual hierarchy rooted at a CEO node with configurable departments, managers, specialist agents, model assignments, and reporting lines.
- **Chain-of-Command Messaging:** Direct human chat is routed cleanly through the CEO thread; non-CEO org roles execute under CEO oversight.
- **WGO Dashboard (`What's Going On`):** Auto-refreshing operational pulse (4-second polling) showing:
  - Active working agents and current task previews
  - Recent org conversations and running background work
  - **Governance Proposals:** Formal approval queue covering `agent_addition`, `agent_deletion`, `agent_change`, `payment`, `rules_change`, `promo`, and `marketing`, with one-click Approve / Reject decisions.
  - **CEO Strategic Pillars:** Tracks governance focus across Law / Legal, Competitors, Marketing, Progress, Revenue, and Profit.
- **Finance & Revenue Tracking:**
  - Weekly, monthly, and total token counts and estimated API spend computed per employee from configurable per-model pricing (`my_org_model_pricing_v1`) plus manual expense/revenue entries.
  - Built-in categories (`API / Compute`, `Payroll / Salaries`, `Marketing`, `Promo`, `Software / Tools`, `Operations`, `Legal`, `Client Revenue`, `Product Revenue`, `Other`) plus custom categories (up to 60).
  - Supports up to 500 ledger entries with live charts and summary breakdowns.

---

## 5. Voice & Call Mode

- **Voice Typing:** Dictate messages straight into chat inputs across the workspace.
- **Interactive Call Mode:** Dedicated full-stage call experience for the Head Assistant:
  - Ephemeral call session seeded with recent chat history (up to 40 prior messages) so voice conversations stay context-aware.
  - Real-time streamed responses with live captioning and barge-in/stop controls.
  - Mute toggle and optional live transcript drawer.
- **Local Text-to-Speech (TTS):** On-device neural voice synthesis with selectable voice catalog (default: `juniper`), one-click status check and installer endpoints (`/api/assistant/tts/status`, `/api/assistant/tts/install`, `/api/assistant/tts/speak`).

---

## 6. MCP Pool, Plugins, Skills & Skill Guard

- **MCP Server Pool (`src-tauri/src/mcp_pool.rs`):**
  - Persistent pooled connections implementing MCP protocol `2024-11-05` over both **Streamable HTTP / SSE** (with `Mcp-Session-Id` tracking and custom headers) and **stdio JSON-RPC** subprocesses (with configurable `cwd`, `env`, and stderr capture).
  - Add, edit, import, connect, disconnect, call tools directly, inspect pool status (`/api/mcp/pool`), or reset active sessions (`/api/mcp/pool/reset`).
- **Plugins Hub:** Install, enable/disable, configure, and remove plugins alongside MCP servers inside the **Hub** view.
- **Skills & Skill Memory:** Create, manage, and store reusable skill instructions under `<data_dir>/skills/`. **Learn Mode** tracks recurring workflows in the background and stages reviewable skill/memory proposals for explicit user approval.
- **Skill Guard (`src-tauri/src/skill_guard.rs`):**
  - Static security scanner run via `/api/skills/scan` and automatically enforced during backup ZIP imports.
  - Redaction-based **hardcoded secret** detection (flags API keys, tokens, credentials).
  - Regex rules flagging:
    - `destructive_rm` (high) — recursive root/home/drive deletion commands
    - `encoded_exec` (high) — encoded PowerShell, `Invoke-Expression`, `curl | sh/bash/powershell`
    - `prompt_injection` (high) — attempts to override system instructions or exfiltrate secrets
    - `disk_format` (high) — disk formatting or OS shutdown commands
    - `sensitive_files` (medium) — references to `.env`, `auth.json`, `id_rsa`, `zeto.redb`, or `credentials.json`
  - Returns `safe`, `riskLevel` (`low` / `medium` / `high`), and matched rule findings.

---

## 7. Browser & Computer Use

### In-App Browser & CDP Automation
- **Embedded Native Tabs:** Per-tab Tauri child webviews docked inside the Right Workbench with persistent local profile storage and remote debugging port `9230` on Windows.
- **CDP Browser Service (`src-tauri/src/browser.rs`):** Launches or discovers installed Chromium-based browsers (internal port `9229`, external attach port `9222`), streams live frames, captures network and console ring buffers (up to `200` entries each), and exposes accessibility tree (`ax_refs`) snapshots for reliable DOM interaction (`navigate`, `click`, `type`, `select`, `drag`, `wait`, `fetch`, `screenshot`, `close`).
- **Visual Agent Lock:** When an agent operates an embedded tab, a translucent cyan lock border blocks accidental user interference and an animated pointer glides to click targets with ripple feedback until the user reclaims control.

### Desktop Computer Use
- `list_windows` — Enumerate open desktop windows.
- `read_screen_elements` — Inspect UI Automation element trees (currently implemented on Windows; screenshots are recommended on macOS/Linux).
- `capture_desktop_screenshot` — Capture desktop state for multimodal inspection.
- `computer_action` — Execute mouse clicks (`click`, `double_click`, `right_click`), typing, hotkeys, and window focus changes. Strictly restricted to **Full access** permission level.

---

## 8. Free Messaging Connectors & Mobile Companion

Bridge external messaging channels directly into your local Zeto instance with encrypted credentials and **Allowed Senders** allowlisting. Every included connector is free to connect — no paid API fees or credit cards required (see [CONNECTORS.md](./CONNECTORS.md) for AI-readable setup steps):

| Channel | Transport | Verification / Security |
| --- | --- | --- |
| **Telegram** | Long-poll (Bot API) | No port forwarding required; bot token + sender allowlist |
| **Discord** | Bot + Relay Webhook | `X-Zeto-Connector-Secret` shared secret verification |
| **Slack** | Events API Webhook | `X-Slack-Signature` (`v0=`) timestamped HMAC-SHA256 check |
| **LINE** | Reply API Webhook | `X-Line-Signature` HMAC-SHA256 check; free `replyToken` replies only (no Push quota used) |
| **Matrix** | Client-Server Polling | Homeserver access token (unencrypted rooms; skips old backlog) |
| **Zulip** | Event Queue Long-Poll | Bot email + API key; no public endpoint needed |
| **Mattermost** | Outgoing Webhook | Outgoing webhook verification token + bot token |
| **Signal** | Local REST Bridge | Connects to local `signal-cli-rest-api` + sender allowlist |
| **Mobile App (Android / iOS)** | Device Pair | One-time `zeto_mob_...` encrypted pairing token over LAN or free Tailscale |

---

## 9. Backup & Restore

Export and import portable workspace archives via `/api/system/backup` and `/api/system/backup/import`:

- **Format:** `zeto-backup-v1` deflated ZIP archive (`zeto-backup.zip`).
- **Included:** `manifest.json`, `data/chats.json`, `data/groupies.json`, `data/goals.json`, `data/plans.json`, `data/tasks.json`, `data/automations.json`, `data/workflows.json`, `data/hooks.json`, `data/assistant.json`, plus `.md`, `.json`, and `.txt` files under `memory/` and `skills/` (files ≤ 4 MB on export).
- **Excluded by Design:** All API keys, OAuth tokens, and encrypted credential vault records (`excludesSecrets: true`).
- **Import Safety Guards:**
  - Rejects path-traversal or absolute archive paths.
  - Enforces `16 MB` per-entry and `128 MB` total uncompressed size caps.
  - Restricts restored files under `memory/` and `skills/` to `.md`, `.json`, and `.txt`.
  - Scans every imported skill file through **Skill Guard** and blocks unsafe (`high`-risk) entries.
  - Forces all imported lifecycle hooks to `enabled: false` so archives can never silently activate shell commands.

---

## 10. Emergency Pause

Global kill switch persisted inside `redb` (`emergency_paused`) and synchronized via an atomic flag (`AtomicBool`, `SeqCst`) plus SSE broadcasts (`system_pause_changed`):

- **`POST /api/system/pause`:** Immediately halts global autonomous activity and persists the paused state across restarts.
- **`POST /api/system/resume`:** Lifts the pause and resumes normal scheduling and execution.
- **`GET /api/system/pause`:** Reports current pause status (`{ ok: true, paused: boolean }`).
