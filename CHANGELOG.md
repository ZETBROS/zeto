# Changelog

All notable changes to **Zeto** (by ZetBros) are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [Unreleased]

### Coming Soon
- **ZetBros Account OAuth & Subscription Credits** — Not yet enabled in `0.1.3`; planned for a future release.

---

## [0.1.3] - Not yet released

### Added
- **Open source:** the full source is published at `github.com/ZETBROS/zeto`, with contribution, security and fork guidance. The code is MIT; the skill folders are Apache-2.0. The install scripts now live at the repository root.
- **Project instructions:** workspace-root `ZETO.md` and `AGENTS.md` are loaded (`ZETO.md` wins conflicts) for main turns and sub-agents, and nested ones when tools touch their folders, with size caps, workspace containment, and the file tools' read rules.
- **Automatic provider retries:** transient errors and rate limits are retried with backoff and `Retry-After`, cancellable by Stop and Emergency Pause, before the fallback model is tried.
- **Runaway guard** for repeated identical tool calls.
- **Context-overflow recovery:** when a later round no longer fits the context window, older tool output is trimmed (the latest rounds stay whole) and the round is retried once.

### Changed
- **One-command install on Windows:** `irm https://raw.githubusercontent.com/ZETBROS/zeto/main/install.ps1 | iex` now installs without a wizard, confirms the installed version and opens Zeto. `-Interactive` shows the installer window instead and `-Silent` installs without opening the app. A silent install or update is refused while Zeto is running, because the installer would force it closed.
- **Releases are not code signed.** While the install scripts pin no publisher, they install once the SHA-256 checksum matches and say that only the checksum was verified; no flag is needed. Paid OS code signing is optional.
- **New chat** now creates the chat right away: it appears in the sidebar as "Untitled chat" before you type anything and stays after a restart. The first message still names it, and shared memories are read as of that message.
- A reply shows what the model said between steps as normal text, with each stretch of thinking and tool calls folded into its own "Worked for …" row.
- Tool rounds per turn raised to 60 (sub-agents 30, voice calls 8), configurable with `maxToolRounds` / `maxSubAgentToolRounds` (4–200). The closing round now says when the limit ended the work.
- Claude output limits raised from 4,096 tokens: models with 64K or more of output (Fable 5, Opus 4.6+, Sonnet 4.6+, Haiku 4.5+) get up to 64,000 on streamed turns and 16,000 on non-streamed calls (sub-agents, workflow steps). Voice calls and unrecognised models stay at 4,096, and a limit the provider rejects is lowered and resent.

### Security
- Installer scripts fail closed: exactly one matching SHA-256 entry is required before anything runs, and a broken signature is always refused. Where a signing pin is set it is enforced, and `-AllowUnsigned` / `--allow-unsigned` opts in to unsigned builds without skipping the checksum.
- Saving a secret after losing keyring access no longer creates a replacement vault key while encrypted records exist.
- The release workflow signs and verifies the standalone CLI and verifies updater signatures against their artifacts.

### Fixed
- macOS installer upgrades keep the existing app until the new one is staged and verified, and restore it if the swap fails.
- `/api/health`, mobile status and MCP client info report the real app version.
- The `irm ... | iex` install command no longer fails on a byte-order mark under Windows PowerShell, no longer leaves its error settings behind in your terminal, and `-DryRun` no longer closes the terminal window.
- Release workflow: the two macOS updater archives no longer collide on one filename.
- Documented install commands point to GitHub instead of unpublished `zetbros.com` routes.
- A chat named "New chat" or "Untitled chat" in any letter case is auto-titled by its first message.
- Stop and Emergency Pause are now checked before every tool round; previously a stopped chat turn kept running on the backend.
- Sub-agent transcripts get the same pruning and repair as main turns.
- A turn that fails part-way keeps its reply, thinking and tool steps, followed by the error and a list of what was already done, instead of saving only an error box.
- Errors sent inside a successful (200) reply are detected: transient ones are retried if nothing had been output yet, and they no longer pass as an empty answer.
- A tool call cut off by the output limit, or with arguments that are not valid JSON, is no longer run with empty arguments; the model is told to split the work. A cut-off answer is marked as such.
- Claude replies that begin with a thinking block no longer show raw JSON.

---

## [0.1.2] - 2026-12-30

### Added
- **Standalone Animated `zeto-cli` (`zeto-cli-windows-x64.exe`):** Zero-dependency pure-Rust CLI (~372 KB) featuring a rotating orbital glowing `O` banner, `banner`, `install`, `update`, `doctor` / `status`, `open`, and `version` commands.
- **Homepage Installer Wrappers (`install.ps1` & `install.sh`):** One-command cross-platform installers pulling directly from `ZETBROS/zeto` releases with automatic `SHA256SUMS` verification.
- **Centered Blurred Update Progress Modal:** Clicking the update indicator now displays a full-window blurred overlay centered around the animated ZetBros `O` mark with download progress, status, and automatic restart on completion.

### Changed
- **Minimal Sidebar Update Icon:** Removed the surrounding border box and status dot next to Settings, displaying a clean bare update icon only when a newer signed version is available.

---

## [0.1.1] - 2026-12-30

### Changed
- **Auto-Updater Release Verification:** Published signed `v0.1.1` installer and manifest (`latest.json`) to verify live end-to-end Minisign-authenticated in-app upgrades from `v0.1.0` to `v0.1.1` on Windows x64.

---

## [0.1.0] - 2026-12-30

First public release of **Zeto** (`com.zetbros.zeto`) — a local-first AI desktop operator built in Pure Rust + Tauri v2.

### Added

#### Core Desktop & Security
- Pure Rust backend with embedded `redb` database (`zeto.redb`), single-instance guard, strict Tauri CSP, and constant-time per-launch loopback Bearer auth (`127.0.0.1`).
- Encrypted OS Credential Vault (Windows DPAPI, macOS Keychain AES-256-GCM, Linux Secret Service AES-256-GCM) with fail-closed recovery and exclusive `0600` Unix fallback creation.
- Minisign Ed25519 signed auto-updater (`1AEC0780B5675D59`) plus dedicated local `bug-reports` folder and privacy-respecting Diagnostics tab.
- Cross-platform release CI configuration covering Windows (`x64`), macOS (`arm64` & `x64`), and Linux (`x64` `.AppImage`, `.deb`, `.rpm`).

#### Personal Assistant, Search & Computer Use
- Sliding-context Personal Assistant (`200k` tokens default), live thoughts streaming, `Task` / `Plan` / `Goal` / `Compact` execution modes, side questions (`btw`), and interactive Voice Call Mode with local neural TTS and live captions.
- Built-in web search with 5-minute LRU cache, embedded in-app browser tabs with CDP automation, and visible cyan edge-glow visual lock with animated pointer arrow & short thinking caption.
- Native click-through full-screen blue-edge PC computer-use overlay (`"Zeto is controlling your PC"`) that hides cleanly during screenshots.

#### Organization, Workflows & Ecosystem
- **My Org, WGO & Workboard:** Hierarchical AI organization (CEO → Departments → Managers → Employees/Workers), live approval queue, Workboard task board, read-only Rule Book, hierarchical folder isolation, and finance/spend tracking.
- **Shadow Vault:** Zero-Git SHA-256 content-addressed checkpoints with Myers word-level diffs, dry-run previews, and safe two-step rollback.
- **Automation Studio:** Visual node workflows (Cron, HMAC webhooks, app events, HTTP, MCP, browser, shell, code, branching/loops) with global Emergency Pause.
- **MCP Pool, Plugins & Skills:** Pooled MCP (`2024-11-05`) HTTP/SSE + stdio connections with hierarchical org access delegation, 13 Core Skills + 21 Domain Skills, Learn Mode, and static **Skill Guard** scanning.
- **Models & ZetBros Cloud:** Split `ZetBros Models` vs `API & Local Models` tabs, live `models.dev` capability & exact reasoning-level matching, Ollama/llama.cpp support, RFC 8252 loopback PKCE ZetBros account linking, credit guard, and split `ZetBros` vs `API / Local` usage charts.
- **Free Messaging Connectors:** Telegram, Discord, Slack, LINE (Reply API), Matrix, Zulip, Mattermost, Signal (`signal-cli-rest-api`), and paired mobile access.
- **Secret-Free Backups:** Portable `zeto-backup-v1` ZIP export/import excluding secrets with path-traversal and Skill Guard checks.

### Engineering detail

First public-architecture release of **Zeto** (`com.zetbros.zeto`), a local-first cross-platform desktop AI agent harness for Windows, macOS, and Linux.

### Added

#### Core Runtime & Desktop Shell
- **Tauri v2 + Rust backend (`zeto` / `zeto_lib`)** paired with a **React 19 + TypeScript + Vite** frontend.
- **Single-instance guard** (`tauri-plugin-single-instance`) focusing the existing window on duplicate launches before opening `zeto.redb` or binding a port.
- **Embedded loopback HTTP/SSE API (`axum` + `tokio`)** binding an OS-assigned ephemeral port (`127.0.0.1:0`) by default, with `ZET_OPERATOR_PORT` override and headless `--web-only` / `ZETO_WEB_ONLY=1` mode (default port `4201`).
- **Per-launch session authentication:** 256-bit random Bearer token verified in constant time; query-string token usage limited to `GET /api/events`, `GET /api/browser/stream`, and non-scriptable `GET /api/docs/*` (excluding `.html`, `.htm`, and `.svg`).
- **Strict desktop security defaults:** CSP in `tauri.conf.json`, scoped window capabilities (`main`, `agent-popup-*`), 24 MB HTTP body limit, and CORS allowlist restricted to Tauri origins (plus localhost dev origins in debug builds).
- **Embedded `redb` database (`zeto.redb`)** storing Groupies, chats, providers, OAuth connections, automations, goals, plans, tasks, plugins, terminal tabs, nicknames, and key-value state under `ZETO_DATA_DIR` or OS standard data directory (`Zeto/data`).

#### AI Agent Harness & Tooling
- **Head Assistant (`head-assistant`) & Groupie workspaces** with tiered/shared memories, chat forking, compaction, session search, inline interactive questions, approval cards, voice call routes, and background run management.
- **Multi-agent orchestration:** Sub-agent spawning, dispatch, agent-to-agent communication, and isolated loops.
- **Model-agnostic provider routing:** Cloud API providers (via API key or OAuth provider connection) and custom or local loopback servers (such as Ollama), with dynamic model discovery filtered by capability metadata rather than hardcoded model names.
- **Coding, Git & Terminal tools:** Patch application (`apply_patch`), edit diffs, code intelligence, Git operations (status, branches, stage, commit, checkout), filesystem APIs, and persistent PowerShell/PTY tabs.
- **Browser automation & computer use:** Embedded in-app browser webviews with CDP support, DOM/network/snapshot inspection, local browser discovery/launch, window enumeration, and screenshots.
- **Built-in web search, docs & voice:** Web search providers, local document generation/serving, voice typing hook, and TTS status/install/speak endpoints.
- **Visual workflows, automations & hooks:** Scheduled and webhook-triggered workflows, app-event listeners, schedule previews, execution history, and emergency pause/resume controls.
- **Org Governance & WGO (What's Going On):** Goals, plans, tasks, Learn Mode reflection reviews, finance/cost tracking, and governance approval proposals.

#### Security, Safety & Resilience
- **Encrypted Credential Vault:** Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`) and cross-platform AES-256-GCM backed by macOS Keychain or Linux Secret Service (with a `0600` `.vault.key` fallback). Automatic migration of plaintext secrets on startup and masked secret output in API responses.
- **Permission levels:** `Sandbox`, `Standard`, and `Full` enforcement with lexical path normalization.
- **Skill Guard (`skill_guard.rs`):** Regex and secret-redaction scanner flagging hardcoded secrets, destructive recursive deletes, encoded script execution, sensitive file references, prompt injection patterns, and disk format/shutdown commands.
- **Shadow Vault (`shadow_vault.rs`):** Content-addressed SHA-256 workspace checkpoints (up to 40 per workspace), Myers text diffs, binary diffs, and single-file or full-checkpoint restore.
- **Portable secret-free backup (`zeto-backup-v1`):** ZIP export/import excluding API keys, OAuth tokens, and credential vaults, with path-traversal validation and archive size caps (16 MB per entry, 128 MB total).

#### Skills & MCP Ecosystem
- **13 built-in Layer 1 Core Skills** bundled directly into `src-tauri/src/skills/builtin_core.rs` (`./skills/README.md`).
- **21 local Layer 2 Domain Skills** and **18 reference playbooks** organized under `./local-skills/` for on-demand import (`./local-skills/README.md`).
- **MCP server pooling:** Register, update, import, connect/disconnect, invoke tools, and reset pooled MCP servers.

#### Messaging Connectors & Mobile Companion
- Connector runtime supporting allowlisted senders (`allowedUsers`), popup setup modals, and secret-field masking across free connectors: Telegram, Discord, Slack, LINE (free `replyToken` Reply API), Matrix, Zulip, Mattermost, Signal, and authenticated mobile companion endpoints (`/api/mobile/status`, `/api/mobile/command`). Paid connectors (WhatsApp Business Cloud API, Microsoft Teams, Google Chat) were removed.

#### Updates, Diagnostics & CI/CD
- **Auto-updater integration (`tauri-plugin-updater` + `updater.rs`):** HTTPS-only endpoint validation and Minisign public key verification; reports unconfigured cleanly when `ZETO_UPDATER_PUBKEY` is absent.
- **Crash reporting (`crash_report.rs`):** Local ring buffer (max 50 reports) in `redb` with HTTPS-only optional forwarding (`autoSend` defaults off when `ZETO_CRASH_REPORT_ENDPOINT` is not baked).
- **CI workflow (`.github/workflows/ci.yml`):** Automated frontend typecheck/build, `<= 500 kB` JS chunk check, and `cargo test --lib` on Ubuntu 22.04, macOS, and Windows.
- **Release workflow (`.github/workflows/release.yml`):** Draft GitHub Release builder for Windows (`x86_64`), macOS (`aarch64` & `x86_64`), and Linux (`x86_64`) with `SHA256SUMS` generation and optional signing hooks.

### Notes
- `0.1.0` uses user-supplied API keys, OAuth provider connections, or local loopback model servers. ZetBros Account OAuth and subscription credits are **Coming soon**.
- See [FEATURES.md](./docs/FEATURES.md), [ARCHITECTURE.md](./docs/ARCHITECTURE.md), and [TROUBLESHOOTING.md](./docs/TROUBLESHOOTING.md) for complete documentation.
