# Security Policy

Security is foundational to **Zeto** by ZetBros. Because Zeto is a local-first AI desktop operator with access to workspaces, terminals, browsers, and credentials, we enforce defense in depth, OS-bound secret storage, strict loopback isolation, and cryptographic update verification.

> This repository hosts **official installers, install wrappers, documentation, and signed update metadata only** — no application source code is published here.

---

## Supported Versions

| Version | Status | Notes |
| :--- | :--- | :--- |
| `0.1.x` | Active | Security fixes ship on the `0.1.x` line with Minisign-signed auto-updates (`1AEC0780B5675D59`). |
| `< 0.1.0` | Unsupported | Internal pre-release builds only. |

---

## Reporting a Vulnerability

**Please do NOT open public GitHub issues or comments for suspected security vulnerabilities.**

To report a security issue privately:
1. Submit a private **Security Advisory** on the [`ZETBROS/zeto`](https://github.com/ZETBROS/zeto/security/advisories) repository (if enabled), or reach the ZetBros maintainers via [`zetbros.com`](https://zetbros.com).
2. Include enough detail to reproduce and assess impact:
   - Affected Zeto version (`0.1.x`), operating system, and CPU architecture.
   - Area involved (loopback API, credential vault, permission checks, Skill Guard, backup import/export, connector webhook, updater, browser automation, or `zeto-cli`).
   - Clear reproduction steps or a minimal proof of concept.
3. Never include live API keys, OAuth tokens, passwords, or private user files in your report.

We aim to acknowledge reports promptly, validate impact, ship a patched build, and coordinate disclosure once fixed installers are live.

---

## Security Architecture

### 1. Loopback API Isolation & Per-Launch Auth
- The embedded Rust HTTP/SSE server binds strictly to loopback (`127.0.0.1:0` ephemeral port in desktop mode).
- Every launch generates a fresh 256-bit random Bearer session token verified in constant time.
- CORS is restricted strictly to Tauri origins (`http://tauri.localhost`, `https://tauri.localhost`, `tauri://localhost`).
- Single-instance locking prevents duplicate processes from racing on `zeto.redb` or local ports.
- Request payloads are capped at **24 MB**.

### 2. Encrypted OS Credential Vault
- **Windows:** Secrets encrypted via **Windows DPAPI** (`CryptProtectData` / `CryptUnprotectData`), bound to the current OS user.
- **macOS:** Secrets encrypted via **AES-256-GCM** using a master key stored in **macOS Keychain**.
- **Linux:** Secrets encrypted via **AES-256-GCM** using a master key stored in **Secret Service**.
- **Fail-closed fallback:** If an OS keyring is temporarily locked or unavailable while encrypted records exist, Zeto refuses to silently rotate the key. New fallback key files on Unix are created exclusively with mode `0600`.
- API responses mask stored secrets, and portable backups (`zeto-backup-v1`) explicitly exclude all API keys, OAuth tokens, and credential vaults.

### 3. Safety Controls & Visual Transparency
- **Permission Levels:** `Sandbox`, `Standard`, and `Full` enforcement with strict path normalization. Inside **My Org**, permissions are limited to `Sandbox` and `Standard` with hierarchical folder isolation.
- **Skill Guard:** Static security scanner run before importing skills or backup archives — flagging hardcoded secrets, destructive recursive deletes, encoded script execution (`curl | sh`, encoded PowerShell), sensitive file references (`.env`, `id_rsa`, `zeto.redb`, `credentials.json`), prompt-injection phrases, and disk format/shutdown commands.
- **Backup Guardrails:** Archive imports reject path traversal, enforce **16 MB per-entry** and **128 MB total** limits, and keep imported lifecycle hooks disabled until manually reviewed.
- **Emergency Pause:** Global kill switch immediately halts autonomous tasks, schedules, and workflows (persisted across restarts).
- **Live Control Overlays:** Whenever Zeto drives the in-app browser or desktop computer use, a visible blue edge border, banner (`"Zeto is controlling your browser"` / `"Zeto is controlling your PC"`), animated pointer arrow, and short caption show every action live.
- **Messaging Allowlists:** Every external messaging connector verifies incoming webhook signatures/tokens and rejects senders outside your configured allowlist.

### 4. Supply Chain, Signing & Integrity
- **In-App Auto-Updater:** Requires `https://` endpoints and strictly verifies **Minisign Ed25519 signatures** against the embedded release public key ID **`1AEC0780B5675D59`**. Unverified or tampered packages are rejected automatically.
- **Checksums:** Every release publishes a flat basename-only `SHA256SUMS` verified by both `install.ps1` and `install.sh` before executing an installer.
- **OS Code Signing Status:** CI pipelines support Windows Azure Artifact Signing, macOS Developer ID + notarization, and Linux GPG detached signatures as platform certificates are provisioned. Check `Get-AuthenticodeSignature` / Gatekeeper / `gpg --verify` for your target build.
- **Diagnostics & Bug Reports:** Crash and bug reports are stored locally in your `bug-reports` folder (bounded ring buffer, max 50 entries) with remote forwarding disabled by default.

---

## Out of Scope

- **Compromised OS User Session:** Malware already executing as your logged-in OS account can access unlocked DPAPI/keychain items and active desktop processes.
- **User-Approved `Full` Access or Third-Party Extensions:** Untrusted MCP servers, external skills, or commands you explicitly approve carry the risk of the underlying tools. Always scan third-party skills with Skill Guard and review commands before approving.
