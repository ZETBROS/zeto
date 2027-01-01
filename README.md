<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="public/brand/zetbros-logo-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="public/brand/zetbros-logo-light.png">
  <img alt="Zeto by ZetBros" src="public/brand/zetbros-logo-light.png" width="380">
</picture>

# Zeto: a local-first AI operator

**Rust core, React UI. Runs on your machine. Open source.**

<p>
  <a href="https://github.com/ZETBROS/zeto/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/ZETBROS/zeto?style=flat-square&color=0891b2&label=release"></a>
  <a href="https://github.com/ZETBROS/zeto/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/ZETBROS/zeto/total?style=flat-square&color=2563eb&label=downloads"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-334155?style=flat-square">
  <img alt="Rust and Tauri v2" src="https://img.shields.io/badge/core-Rust%20%2B%20Tauri%20v2-0f766e?style=flat-square">
  <a href="LICENSE"><img alt="License MIT" src="https://img.shields.io/badge/license-MIT-1d4ed8?style=flat-square"></a>
</p>

<p>
  <a href="#quick-install">Quick Install</a> &nbsp;·&nbsp;
  <a href="#downloads">Downloads</a> &nbsp;·&nbsp;
  <a href="#why-zeto">Why Zeto</a> &nbsp;·&nbsp;
  <a href="#architecture">Architecture</a> &nbsp;·&nbsp;
  <a href="#zeto-cli">CLI</a> &nbsp;·&nbsp;
  <a href="#verify-downloads">Verify</a> &nbsp;·&nbsp;
  <a href="#build-from-source">Build</a> &nbsp;·&nbsp;
  <a href="#contributing">Contributing</a> &nbsp;·&nbsp;
  <a href="SECURITY.md">Security</a> &nbsp;·&nbsp;
  <a href="CHANGELOG.md">Changelog</a>
</p>

</div>

**Zeto** (`com.zetbros.zeto`) is a desktop AI agent built with **Rust** (`src-tauri/`) and **React 19 + TypeScript + Vite** (`src/`) on **Tauri v2**. It runs an embedded loopback API backed by an embedded **`redb`** database, and keeps your chats, workspaces, memories, workflows and encrypted credentials on your own computer. This repository holds the full source, the install scripts and the releases.

> **Read this first:** Zeto is an agent that can run commands and change files with your user account's rights. Its permission levels are not operating-system isolation. See [SECURITY.md](./SECURITY.md).

---

## Quick Install

**Windows (x64, PowerShell)**
```powershell
irm https://raw.githubusercontent.com/ZETBROS/zeto/main/install.ps1 | iex
```

This downloads the installer from the latest GitHub release, checks its SHA-256 against the release's `SHA256SUMS`, installs Zeto without a wizard and opens it. To update, quit Zeto and run the same command again.

**macOS and Linux**
```bash
curl -fsSL https://raw.githubusercontent.com/ZETBROS/zeto/main/install.sh | sh
```

No macOS or Linux releases are published yet, so on those systems [build from source](#build-from-source).

<details>
<summary>Options (pinned version, interactive or silent install, Linux format, dry run)</summary>

```powershell
.\install.ps1 -Version v0.1.2 -Silent
.\install.ps1 -DryRun
```

```bash
sh install.sh --version v0.1.2 --format appimage   # deb | rpm | appimage
sh install.sh --dry-run
```

All options are in the [installer guide](./packaging/installers/README.md).
</details>

---

## Downloads

Installers and checksums are on the **[Releases](https://github.com/ZETBROS/zeto/releases/latest)** page.

| Platform | Package | Status |
| :--- | :--- | :--- |
| **Windows (x64)** | `Zeto_<version>_x64-setup.exe` (about 10 MB) and `.sig` | Published |
| **Windows CLI (x64)** | `zeto-cli-windows-x64.exe` | Published since `v0.1.2` |
| **macOS (Apple Silicon and Intel)** | `.dmg` | Release workflow configured; none published |
| **Linux (x64)** | `.AppImage`, `.deb`, `.rpm` | Release workflow configured; none published |

Each release has `SHA256SUMS` and `latest.json`, which the in-app updater reads.

**Zeto is not code signed.** If you download the installer in a browser:

- Windows may show *"Windows protected your PC"*. Choose **More info → Run anyway**.
- Smart App Control, where it is turned on, may block unsigned apps without offering that choice.

---

## Why Zeto

| Specialty | What you get |
| :--- | :--- |
| **Personal assistant and voice** | A continuing assistant with a sliding context (`200k` tokens by default), live thinking, `Task` / `Plan` / `Goal` / `Compact` modes, side questions (`btw`), voice typing, and **Call Mode** with optional local neural text-to-speech and captions. |
| **Built-in web search** | Web search inside the runtime, with results cached for 5 minutes. |
| **Browser and computer control** | Embedded browser tabs with DevTools-protocol automation, and desktop **Computer Use** on Windows, both gated by permission level, with an on-screen banner and pointer while the agent drives. |
| **My Org, WGO and Workboard** | A hierarchy of agents (CEO, departments, managers, workers) with approvals, live status in **WGO** (*What's Going On*), a task board, a rule book, per-role limits and spend tracking. |
| **Local first, with rollback** | Data lives in an embedded `redb` database; no Docker or database server. **Shadow Vault** keeps SHA-256 content-addressed checkpoints of a workspace, with diffs and restore, even without Git. |
| **Workflows and automations** | A node-based editor with schedules, signed webhooks, app-event triggers, HTTP, MCP, browser, shell and code nodes, branching and loops, and a global **Emergency Pause**. |
| **MCP, plugins and skills** | Pooled MCP connections over HTTP and stdio, **14 core skills** and **21 domain skills**, Learn Mode, and **Skill Guard**, which scans skills for secrets, prompt injection and destructive commands. |
| **Your own models** | API keys for Anthropic, OpenAI, Google Gemini, xAI Grok and DeepSeek, or an OpenAI-compatible endpoint such as Ollama on your machine. Reasoning levels come from what the provider reports. |
| **Messaging connectors** | Telegram, Discord (needs your own relay), Slack, LINE, Matrix, Zulip, Mattermost, Signal and a mobile companion API. Some need a public HTTPS tunnel. Set a sender allowlist: an empty one accepts anyone. |
| **Encrypted credentials** | Windows DPAPI, or AES-256-GCM with a key in macOS Keychain or Linux Secret Service. Backups (`zeto-backup-v1`) leave secrets out. |
| **Signed updates** | The in-app updater verifies a Minisign signature on every update (key ID `1AEC0780B5675D59`). |

---

## Architecture

<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/zeto-architecture-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="assets/zeto-architecture-light.svg">
  <img alt="Zeto architecture: desktop UI, Rust core, models and channels" src="assets/zeto-architecture-light.svg" width="900">
</picture>

</div>

The desktop app starts a loopback API on `127.0.0.1` with a new random token at each launch. Credentials are encrypted with your operating system's facilities and checkpoints are stored locally. Details are in [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md).

---

## `zeto-cli`

A small, dependency-free command-line installer and diagnostics tool (`zeto-cli/`). Download `zeto-cli-windows-x64.exe` from a release, or build it with `cargo build --release --manifest-path zeto-cli/Cargo.toml`.

Output of `zeto banner` from the current source, without colour:

```text

                ███████╗███████╗████████╗ ██████╗
                ╚══███╔╝██╔════╝╚══██╔══╝██╔═══██╗
                  ███╔╝ █████╗     ██║   ██║   ██║
                 ███╔╝  ██╔══╝     ██║   ██║   ██║
                ███████╗███████╗   ██║   ╚██████╔╝
                ╚══════╝╚══════╝   ╚═╝    ╚═════╝

                        ██████╗ ██╗   ██╗
                        ██╔══██╗╚██╗ ██╔╝
                        ██████╔╝ ╚████╔╝
                        ██╔══██╗  ╚██╔╝
                        ██████╔╝   ██║
                        ╚═════╝    ╚═╝

    ███████╗███████╗████████╗██████╗ ██████╗  ██████╗ ███████╗
    ╚══███╔╝██╔════╝╚══██╔══╝██╔══██╗██╔══██╗██╔═══██╗██╔════╝
      ███╔╝ █████╗     ██║   ██████╔╝██████╔╝██║   ██║███████╗
     ███╔╝  ██╔══╝     ██║   ██╔══██╗██╔══██╗██║   ██║╚════██║
    ███████╗███████╗   ██║   ██████╔╝██║  ██║╚██████╔╝███████║
    ╚══════╝╚══════╝   ╚═╝   ╚═════╝ ╚═╝  ╚═╝ ╚═════╝ ╚══════╝

Zeto CLI v0.1.3 — by ZetBros

Usage: zeto <command> [options]

Commands:
  banner             Show the ZETO BY ZETBROS banner
  install [--dry-run] [--version <tag>]   Install Zeto for this OS/arch
  update  [--dry-run]                     Check and install the latest release
  doctor | status    Inspect installation, database, bug reports & latest version
  open               Launch the installed Zeto desktop app
  version            Print Zeto CLI version
```

| Command | Description |
| :--- | :--- |
| `zeto` / `zeto banner` | Show the ZETO BY ZETBROS banner and the commands |
| `zeto install [--dry-run] [--version <tag>]` | Run the install script for your system |
| `zeto update [--dry-run]` | Check `ZETBROS/zeto` for a newer release and install it |
| `zeto doctor` / `zeto status` | Inspect the installed app, database, bug-report folder and latest version |
| `zeto open` | Open the installed desktop app |
| `zeto version` | Print the CLI version |

---

## Verify Downloads

Compare the file with its line in `SHA256SUMS` from the same release before you run it.

**Windows (PowerShell)**
```powershell
Get-FileHash .\Zeto_<version>_x64-setup.exe -Algorithm SHA256
Get-Content .\SHA256SUMS
```

**macOS and Linux**
```bash
sha256sum -c SHA256SUMS --ignore-missing
# on macOS:
shasum -a 256 -c SHA256SUMS --ignore-missing
```

The checksum comes from the same release as the download, so it catches a damaged or swapped file but does not prove who built it. In-app updates are checked against the updater public key, ID `1AEC0780B5675D59`.

---

## Build from Source

You need **Node.js 24**, **Rust stable** and the Tauri v2 system dependencies:

- **Windows:** MSVC Build Tools and the WebView2 Runtime
- **macOS:** Xcode Command Line Tools (macOS 12.0 or later)
- **Linux (Ubuntu 22.04+):** `libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev`, `patchelf`, `libxdo-dev`, `libssl-dev`, `pkg-config` (plus `rpm` and `gnupg` to build release packages)

```bash
git clone https://github.com/ZETBROS/zeto.git
cd zeto
npm ci
npm run tauri:dev
```

A source build checks the official ZetBros releases for updates; see [Forking](#forking). It also shares its data folder with an installed Zeto unless you set `ZETO_DATA_DIR`.

| Command | Purpose |
| :--- | :--- |
| `npm run dev` | Frontend dev server (`127.0.0.1:4200`) |
| `npm run build` | Type check and build the frontend into `dist/` |
| `npm test` | Frontend unit tests |
| `npm run tauri:dev` | Desktop app in development mode |
| `npm run tauri:build` | Build platform installers |
| `cargo test --locked --lib` | Rust unit tests (from `src-tauri/`, after `npm run build`) |

| Variable | Purpose |
| :--- | :--- |
| `ZETO_DATA_DIR` | Use another data folder |
| `ZET_OPERATOR_PORT` | Fix the API port (default: random in the desktop app, `4201` with `--web-only`) |
| `ZETO_WEB_ONLY` | `1` (or `--web-only`) runs the API without a window |
| `ZETO_API_TOKEN` | Fixed token for `--web-only` (otherwise random) |
| `ZETO_UPDATER_PUBKEY` | Override the updater public key |
| `ZETO_UPDATER_ENDPOINT` | Override the update feed URL |
| `ZETO_CRASH_REPORT_ENDPOINT` | Optional HTTPS endpoint for crash reports; none by default |

### Repository layout

```text
.github/             CI, release workflow, issue and pull request templates
assets/              README drawings
docs/                Guides
local-skills/        21 domain skills and 18 reference playbooks
skills/              14 core skills (built into the app)
packaging/           Installer guide and tests, release signature checks
public/              Brand images and wallpapers
src/                 React + TypeScript frontend
src-tauri/           Tauri app and Rust backend
tests/               Frontend tests
zeto-cli/            Command-line tool
install.ps1          Windows install script
install.sh           macOS and Linux install script
```

### Importing a domain skill

Domain skills stay on disk to keep the startup prompt small. Import one by asking Zeto to run `create_skill_from_file` with `file_path: "<repo-root>/local-skills/<pack>/<slug>/SKILL.md"` and `category: "<pack>"`, or `POST /api/skills` with `filePath` (token required).

---

## Documentation

| Guide | Description |
| :--- | :--- |
| [User guide](./docs/USER-GUIDE.md) | Setup, providers, chats and daily use |
| [Features](./docs/FEATURES.md) | Agents, workflows, connectors, browser, Git and planning |
| [Architecture](./docs/ARCHITECTURE.md) | Shell, embedded server, database and data flow |
| [Models](./docs/MODELS.md) | Model guide: benchmarks, prices and lifecycle |
| [Connectors](./docs/CONNECTORS.md) | Setting up messaging and mobile connectors |
| [Shadow Vault](./docs/SHADOW-VAULT.md) | Checkpoints, diffs and rollback |
| [Security and privacy](./docs/SECURITY-AND-PRIVACY.md) | Vault, permissions, authentication and redaction |
| [API reference](./docs/API-REFERENCE.md) | Loopback HTTP and SSE endpoints |
| [Signing and releases](./docs/SIGNING-AND-RELEASES.md) | Release pipeline and signing |
| [Updates and crash reporting](./docs/UPDATES-AND-CRASH-REPORTING.md) | Updater and crash reports |
| [Website distribution](./docs/WEBSITE-DISTRIBUTION.md) | Planned downloads on zetbros.com |
| [Troubleshooting](./docs/TROUBLESHOOTING.md) | Common problems |

Also: [core skills](./skills/README.md) and [domain skills](./local-skills/README.md).

---

## Status

- Source on `main` is version `0.1.3`, which is not released yet. The one-line commands install the latest published release; see the [changelog](./CHANGELOG.md).
- **Coming soon:** ZetBros account sign-in and subscription credits. The app contains early sign-in screens, but the feature is not offered yet. Use your own API keys or a local model.

## Contributing

Bug reports, fixes, skills and docs are welcome. Start with [CONTRIBUTING.md](./CONTRIBUTING.md), and use the [issue forms](https://github.com/ZETBROS/zeto/issues/new/choose). Report security problems [privately](./SECURITY.md).

## Forking

You are free to fork Zeto and build your own. A fork you distribute needs its own updater key and feed, app identity and, if you offer them, sign-in service and signing certificates; otherwise its users are offered ZetBros releases as updates. The [forking checklist](./CONTRIBUTING.md#forking) lists every file. Please do not present a fork as an official ZetBros build.

## License

**[MIT](LICENSE)**, with a notice on credentials and forks in the same file. The skill folders are **Apache-2.0**: [skills/LICENSE](./skills/LICENSE) and [local-skills/LICENSE](./local-skills/LICENSE).

<div align="center">
  <br>
  <img alt="ZetBros O" src="public/brand/zetbros-o.png" width="44">
  <br>
  <sub>Built by <strong><a href="https://zetbros.com">ZetBros</a></strong></sub>
</div>
