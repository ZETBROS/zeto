<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/zetbros-logo-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="assets/zetbros-logo-light.png">
  <img alt="Zeto by ZetBros" src="assets/zetbros-logo-light.png" width="380">
</picture>

### **Zeto — Local-First AI Operator, Assistant & Organization**

**Built in Pure Rust. Runs locally. Owns your workspace safely.**

<p>
  <a href="https://github.com/ZETBROS/zeto/releases/latest"><img alt="Latest Release" src="https://img.shields.io/github/v/release/ZETBROS/zeto?style=flat-square&color=0891b2&label=release"></a>
  <a href="https://github.com/ZETBROS/zeto/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/ZETBROS/zeto/total?style=flat-square&color=2563eb&label=downloads"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-334155?style=flat-square">
  <img alt="Pure Rust + Tauri v2" src="https://img.shields.io/badge/core-Pure%20Rust%20%2B%20Tauri%20v2-0f766e?style=flat-square">
  <a href="LICENSE"><img alt="License MIT" src="https://img.shields.io/badge/license-MIT-1d4ed8?style=flat-square"></a>
  <img alt="Binaries Only" src="https://img.shields.io/badge/repo-releases%20only-475569?style=flat-square">
</p>

<p>
  <a href="#quick-install">Quick Install</a> &nbsp;·&nbsp;
  <a href="#downloads">Downloads</a> &nbsp;·&nbsp;
  <a href="#why-zeto">Why Zeto</a> &nbsp;·&nbsp;
  <a href="#architecture">Architecture</a> &nbsp;·&nbsp;
  <a href="#zeto-cli">CLI</a> &nbsp;·&nbsp;
  <a href="#verify-downloads">Verify</a> &nbsp;·&nbsp;
  <a href="SECURITY.md">Security</a> &nbsp;·&nbsp;
  <a href="CHANGELOG.md">Changelog</a>
</p>

</div>

> **Official distribution repository.** This repo hosts **release installers, install wrappers, documentation, and signed auto-update manifests only** — no application source code is stored here.
> Visit [zetbros.com](https://zetbros.com) or manage your linked cloud account at [zeto.zetbros.com](https://zeto.zetbros.com).

---

## Quick Install

Install the latest Zeto desktop release with automatic `SHA256SUMS` verification:

**Windows (x64 · PowerShell)**
```powershell
irm https://raw.githubusercontent.com/ZETBROS/zeto/main/install.ps1 | iex
```

**macOS (Apple Silicon & Intel) & Linux (x64)**
```bash
curl -fsSL https://raw.githubusercontent.com/ZETBROS/zeto/main/install.sh | sh
```

<details>
<summary>Wrapper options (pinned version, silent install, Linux format, dry-run)</summary>

**Windows (`install.ps1`)**
```powershell
.\install.ps1 -Version "v0.1.2" -Silent
.\install.ps1 -DryRun
```

**macOS / Linux (`install.sh`)**
```bash
sh install.sh --version v0.1.2 --format appimage   # deb | rpm | appimage
sh install.sh --dry-run
```
</details>

---

## Downloads

Grab signed installers and checksums directly from **[Releases](https://github.com/ZETBROS/zeto/releases/latest)**:

| Platform | Package | Status |
| :--- | :--- | :--- |
| **Windows (x64)** | `Zeto_<version>_x64-setup.exe` + `.sig` | Live |
| **Windows CLI (x64)** | `zeto-cli-windows-x64.exe` (~372 KB) | Live (`v0.1.2+`) |
| **macOS (Apple Silicon / arm64)** | `Zeto_<version>_aarch64.dmg` | CI configured |
| **macOS (Intel / x64)** | `Zeto_<version>_x64.dmg` | CI configured |
| **Linux (x64)** | `.AppImage`, `.deb`, `.rpm` | CI configured |

> Every release also includes `SHA256SUMS` and `latest.json` for verified auto-updates.

---

## Why Zeto?

Most AI wrappers are heavy Electron shells tied to one cloud vendor. **Zeto** is a **~9.5 MB Pure Rust desktop operator** built to live on your machine — combining a personal assistant, built-in web search, browser & PC automation, a structured AI organization, and local-first safety into one app.

| Specialty | What You Get |
| :--- | :--- |
| **Personal Assistant & Voice** | Continuous sliding-context assistant (`200k` tokens default), live thinking stream, `Task` / `Plan` / `Goal` / `Compact` modes, side questions (`btw`), voice typing, and interactive **Call Mode** with local neural TTS & barge-in captions. |
| **Built-in Web Search** | Integrated web search right inside the runtime with a 5-minute LRU cache — no brittle external search plugins needed for everyday lookups. |
| **In-App Browser & PC Control** | Docked native browser tabs with CDP accessibility-tree automation, plus desktop **Computer Use** gated by permissions. Always transparent with a **blue edge glow**, `"Zeto is controlling your PC / browser"` banner, animated pointer arrow, and short live thinking caption (hidden cleanly during screenshots). |
| **My Org, WGO & Workboard** | Run a real hierarchy inside Zeto: **CEO → Departments → Managers → Employees / Workers**. Track live status and approvals in **WGO** (*What's Going On*), manage deliverables on the **Workboard**, enforce a read-only **Rule Book**, isolate folders strictly down the hierarchy, and monitor budgets & spend. |
| **Local-First & Zero-Git Shadow Vault** | Data lives in an embedded Rust **`redb`** database — no Docker, Redis, Postgres, or external vector DBs. **Shadow Vault** adds SHA-256 content-addressed snapshots, Myers word-level diffs, dry-run previews, and safe two-step rollback on **any** folder, even without `.git`. |
| **Pure Rust + Tauri v2 Core** | Native speed, tiny installer (~9.5 MB), low idle memory, single-instance locking, and constant-time per-launch loopback Bearer authentication (`127.0.0.1`). |
| **Visual Workflows & Automations** | Node-based **Automation Studio** with cron schedules, HMAC-SHA256 webhooks, app-event triggers, HTTP/MCP/browser/shell/code nodes, branching & loops, instant cancellation, and a global **Emergency Pause** kill switch. |
| **MCP Pool, Plugins & Skill Guard** | Pooled MCP (`2024-11-05`) connections over Streamable HTTP/SSE and stdio JSON-RPC, hierarchical plugin/MCP delegation down your org tree, **13 Core Skills + 21 Domain Skills**, Learn Mode, and static **Skill Guard** scanning for secrets, prompt injection, and destructive commands. |
| **Bring Any Model — or Local** | Connect **Local** servers (Ollama, llama.cpp), **BYO official APIs** (OpenAI, Anthropic, Google Gemini, DeepSeek, Qwen, Moonshot, Mistral, Muse), or optional **ZetBros Cloud** credits via RFC 8252 loopback PKCE. Dynamic `models.dev` catalog matches exact model reasoning levels, with split **ZetBros** (tokens + cost/credits) vs **API / Local** (tokens only) usage graphs. |
| **Free Messaging Connectors** | Bridge **Telegram, Discord, Slack, LINE** (Reply API), **Matrix, Zulip, Mattermost, Signal** (`signal-cli-rest-api`), and a paired mobile companion — all with sender allowlists and encrypted secrets. |
| **Encrypted OS Credential Vault** | Windows DPAPI, macOS Keychain (AES-256-GCM), and Linux Secret Service (AES-256-GCM) with fail-closed recovery, `0600` Unix fallback creation, masked API responses, and secret-free `zeto-backup-v1` ZIP exports. |
| **Signed Auto-Updates** | Ed25519 **Minisign** signature verification on every update (`1AEC0780B5675D59`), a minimal bare sidebar update icon when a release is ready, a centered blurred progress modal with auto-restart, and a local `bug-reports` diagnostics folder. |

---

## Architecture

<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/zeto-architecture-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="assets/zeto-architecture-light.svg">
  <img alt="Zeto local-first Pure Rust architecture" src="assets/zeto-architecture-light.svg" width="900">
</picture>

</div>

Every desktop session spins up an isolated loopback runtime (`127.0.0.1`) protected by a fresh 256-bit Bearer token. Credentials stay encrypted in your OS vault, workspace edits are checkpointed in the local Shadow Vault, and optional cloud linking uses RFC 8252 browser PKCE — passwords are never typed into the app.

---

## `zeto-cli`

A standalone, zero-dependency Pure Rust CLI (~372 KB) featuring an animated orbital **`O`** emblem in your terminal:

```text
   ╭●━━━╮
  ┃      ┃     Zeto CLI
  ┃  Z   ┃     Local-first AI Operator
  ┃      ┃
   ╰━━━━╯
```

| Command | Description |
| :--- | :--- |
| `zeto` / `zeto banner` | Play the animated orbital ZetO logo and print available commands |
| `zeto install [--dry-run] [--version <tag>]` | Download, verify `SHA256SUMS`, and install Zeto for your OS |
| `zeto update [--dry-run]` | Check `ZETBROS/zeto` for the latest release and upgrade |
| `zeto doctor` / `zeto status` | Inspect installed binary, `redb` database, `bug-reports` folder & latest version |
| `zeto open` | Launch the installed Zeto desktop application |
| `zeto version` | Print the `zeto-cli` version |

---

## Verify Downloads

Verify installer integrity against `SHA256SUMS` from the same release before running:

**Windows (PowerShell)**
```powershell
Get-FileHash .\Zeto_0.1.2_x64-setup.exe -Algorithm SHA256
Get-Content .\SHA256SUMS
```

**macOS / Linux**
```bash
sha256sum -c SHA256SUMS --ignore-missing
# or on macOS:
shasum -a 256 -c SHA256SUMS --ignore-missing
```

**In-App Updater Public Key ID:** `1AEC0780B5675D59` (Minisign Ed25519 — checked automatically by Zeto on every update download).

> **Note about GitHub's auto-attached `Source code (zip/tar.gz)` links:** GitHub automatically adds those archives to every Release tag. In this repository they contain only the public files listed here (`README.md`, `CHANGELOG.md`, `SECURITY.md`, `LICENSE`, `install.ps1`, `install.sh`, `assets/`, and issue templates) — **no Zeto application source code**.

---

## Security & Support

- **Security vulnerabilities:** Please read [`SECURITY.md`](SECURITY.md) and report privately — never in public issues.
- **Bug reports & feature requests:** Use the structured forms under **[Issues](https://github.com/ZETBROS/zeto/issues/new/choose)**.
- **ZetBros Homepage:** [zetbros.com](https://zetbros.com)
- **ZetBros Cloud Account & Credits:** [zeto.zetbros.com](https://zeto.zetbros.com)

---

## License

Licensed under the **[MIT License](LICENSE)** — see `LICENSE` for full terms and the third-party credentials notice.

<div align="center">
  <br>
  <img alt="ZetBros O" src="assets/zetbros-o.png" width="44">
  <br>
  <sub>Built by <strong>ZetBros</strong> · Local-first AI tools in Pure Rust</sub>
</div>
