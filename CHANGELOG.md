# Changelog

All notable releases of **Zeto** by ZetBros are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
