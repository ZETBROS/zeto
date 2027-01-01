# Security and Privacy — Zeto (by ZetBros)

Zeto is a local-first AI agent harness built on Tauri v2 and Rust. All primary state, chats, workflows, memory, and encrypted credentials live locally on your machine in an embedded `redb` database (`zeto.redb`) and OS-backed key storage.

This document describes the security architecture, authentication boundaries, encryption primitives, permission enforcement, static scanning, redaction guarantees, and repository hygiene practices implemented in the codebase.

---

## 1. Local Ephemeral API Server

When Zeto runs in desktop mode, the Rust backend spawns an embedded Axum HTTP server bound strictly to the loopback interface (`127.0.0.1:0` by default). Binding to port `0` lets the OS assign an ephemeral free port on every launch to avoid collisions with other local services. You can override the bind port with `ZET_OPERATOR_PORT`.

In `--web-only` mode (or when `ZETO_WEB_ONLY` is set to `1`, `true`, or `yes`), the server defaults to port `4201` unless `ZET_OPERATOR_PORT` is set.

### Session Token Authentication

- **Token generation:** Each desktop launch generates a fresh 256-bit (32-byte) cryptographically random session token using `rand::thread_rng()`, encoded as unpadded URL-safe Base64 (`URL_SAFE_NO_PAD`). In `--web-only` mode, `ZETO_API_TOKEN` can override the generated token; if unset, a random token is generated and logged to stderr.
- **Token delivery:** The desktop frontend retrieves `{ port, token, baseUrl }` via the Tauri IPC command `get_api_connection_info` rather than hardcoding credentials or reading them from disk.
- **Constant-time verification:** Every protected `/api/*` request validates the `Authorization: Bearer <token>` header (case-insensitive `Bearer`/`bearer` prefix) using `constant_time_str_eq`, which compares lengths and accumulates bytewise XOR differences to prevent timing side-channels.
- **Fail-closed initialization:** If the server session token is empty, protected endpoints reject all traffic with `401 UNAUTHORIZED`.
- **Request body limit:** A global `DefaultBodyLimit` of `24 MiB` (`24 * 1024 * 1024` bytes) caps incoming HTTP payload sizes.

### Query-Token Exceptions

Passing the session token via `?token=...` is disabled globally and permitted **only** on `GET` requests to:

| Path | Reason | Restriction |
| --- | --- | --- |
| `/api/events` | Browser `EventSource` SSE streams cannot set custom headers. | `GET` only |
| `/api/browser/stream` | Live browser frame SSE stream. | `GET` only |
| `/api/docs/{filename}` | Inline document and screenshot previews (e.g., PDFs, PNG/JPEG/WebP/GIF). | `GET` only; **explicitly rejected** for `.html`, `.htm`, and `.svg` to prevent active/scriptable document types from carrying the session token in a URL. |

All non-`GET` methods and all other API paths (such as `/api/powershell/run`, `/api/fs/write`, and `/api/credentials`) reject query-string tokens with `401 UNAUTHORIZED`.

### Public Route Allowlist

`OPTIONS` preflight requests pass through the auth middleware to CORS handling. The following `/api/*` routes bypass the local session token check because they serve health probes, browser OAuth redirects, or externally signed webhook/companion traffic:

| Route Pattern | Independent Gate |
| --- | --- |
| `/api/health` | Read-only liveness response (`ok`, `runtime`, `version`). |
| `/api/oauth/callback` | Validates and consumes an active one-time pending `state` parameter stored in memory. |
| `/api/webhooks/{id}` | Calls `workflows::verify_webhook_request` against the target workflow's webhook configuration; unknown IDs return `404`. |
| `/api/connectors/<platform>/{id}/webhook` | Per-platform fail-closed verification: Slack uses `X-Slack-Signature` + timestamp; Discord uses constant-time `X-Zeto-Connector-Secret`; LINE uses fail-closed Base64 HMAC-SHA256 `X-Line-Signature`; Mattermost uses fail-closed `webhookToken` validation. |
| `/api/mobile/*` | Requires a valid, enabled mobile pairing Bearer token checked via `authenticate_mobile_token`. |

### CORS Allowlist

The embedded server applies a strict `CorsLayer` allowlist rather than a wildcard origin:

- **Release & dev builds:**
  - `http://tauri.localhost`
  - `https://tauri.localhost`
  - `tauri://localhost`
- **Debug builds only (`#[cfg(debug_assertions)]`):**
  - `http://127.0.0.1:4200`
  - `http://localhost:4200`
- **Allowed methods:** `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `OPTIONS`
- **Allowed headers:** `Authorization`, `Content-Type`, `Accept`

Requests from untrusted origins do not receive an `Access-Control-Allow-Origin` header.

### Served Document Hardening

Responses from `GET /api/docs/{filename}` strip directory traversal via `file_name()`, always set `X-Content-Type-Options: nosniff`, and apply per-type CSP and `Content-Disposition` headers:

- `.pdf`: `inline` with `default-src 'none'; frame-ancestors 'self' http://127.0.0.1:* http://localhost:* http://tauri.localhost https://tauri.localhost`
- `.html` / `.htm`: `attachment` with `sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:;`
- `.svg`: `attachment` with `default-src 'none'; style-src 'unsafe-inline'`
- Raster images (`.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`): `inline` with `default-src 'none'`
- `.csv` and all other extensions: `attachment` with `default-src 'none'`

---

## 2. Content Security Policy (CSP)

The desktop window enforces the following CSP defined in `src-tauri/tauri.conf.json`:

| Directive | Value |
| --- | --- |
| `default-src` | `'self' ipc: http://ipc.localhost` |
| `script-src` | `'self'` |
| `style-src` | `'self' 'unsafe-inline'` |
| `img-src` | `'self' data: blob: http://127.0.0.1:* asset: http://asset.localhost https://asset.localhost` |
| `font-src` | `'self' data:` |
| `connect-src` | `'self' ipc: http://ipc.localhost http://127.0.0.1:* ws://127.0.0.1:*` |
| `frame-src` | `'self' blob: data: http://127.0.0.1:*` |
| `media-src` | `'self' blob: data: http://127.0.0.1:*` |
| `object-src` | `'none'` |
| `base-uri` | `'self'` |
| `form-action` | `'self'` |

Key protections:

- Remote scripts and inline `<script>` execution are blocked (`script-src 'self'`).
- Network connections from the main UI webview are confined to Tauri IPC and local loopback HTTP/WebSocket endpoints (`127.0.0.1:*`).
- Plugin/embed objects (`object-src 'none'`), `<base>` hijacking (`base-uri 'self'`), and external form posts (`form-action 'self'`) are disabled.
- The single-instance plugin is registered before opening `zeto.redb` or binding a port, preventing duplicate processes from contending over local state.

---

## 3. Credential Encryption and Vault Storage

Secrets stored in the Credential Vault (`/api/credentials`), provider API keys, OAuth tokens, and connector secrets are encrypted at rest inside `zeto.redb` using platform-native protection. Legacy plaintext values are transparently readable during migration (`decrypt_secret_str`) and migrated on database open via `migrate_plaintext_secrets()`.

### Windows: DPAPI (`dpapi:v1:`)

- Uses Windows `crypt32.dll` (`CryptProtectData` / `CryptUnprotectData`) with zero external crypto dependencies.
- Bound to the current OS user profile with `CRYPTPROTECT_UI_FORBIDDEN` (`0x01`) and application-specific entropy (`zeto.credential.vault.v1`).
- Stored as `dpapi:v1:<standard_base64_ciphertext>`.
- Allocated output buffers are freed via `kernel32::LocalFree`.

### macOS & Linux: AES-256-GCM (`aesgcm:v1:`)

- Encrypts JSON payloads with AES-256-GCM (`aes-gcm` crate), a 32-byte (256-bit) master key, and a fresh random 12-byte nonce per encryption call.
- Stored as `aesgcm:v1:<nonce_b64>:<ciphertext_b64>`.
- Key mismatch or ciphertext tampering fails authentication and returns an error.

#### OS Master Key Resolution

1. **macOS Keychain:** Queries and stores the master key via `/usr/bin/security` under service `com.zetbros.zeto`, account `vault-master-key-v1`.
2. **Linux Secret Service:** Queries and stores the master key via `secret-tool` (`service=com.zetbros.zeto`, `account=vault-master-key-v1`, label `Zeto Credential Vault Key`).
3. **File fallback (`0600`):** If neither Keychain nor `secret-tool` is available (for example, headless Linux environments or systems without `libsecret-tools`), Zeto generates and persists the 32-byte key at `<data_dir>/.vault.key`. On Unix platforms, file permissions are explicitly restricted to `0600` (owner read/write only).

### API Masking and LLM Redaction

- Public vault list endpoints (`GET /api/credentials`) never return decrypted secret values—only `id`, `name`, `kind`, `maskedHint`, `headerName`, `createdAt`, `updatedAt`, and `encrypted: true`.
- When workflows are returned to LLM tools, `redact_workflow_for_llm` replaces sensitive HTTP headers (`Authorization`, `Proxy-Authorization`, `Cookie`, `Set-Cookie`, and keys containing `api-key`/`apikey`/`api_key`/`token`/`secret`/`password`/`passwd`/`sig`/`signature`/`auth`/`key`), sensitive URL query parameters, JSON body fields, and inline Bearer/Basic/API-key patterns with `[REDACTED]` (preserving template references like `{{...}}`).
- Backup exports (`GET /api/system/backup`) explicitly exclude API keys, OAuth tokens, and encrypted credential vaults (`excludesSecrets: true`).

---

## 4. Permission Levels

> **These levels are in-process checks, not operating-system isolation.** Shell screening matches the command text, terminal (PTY) sessions only have their starting folder checked outside Sandbox, and MCP tools and hooks are not restricted by level. See the trust model in [SECURITY.md](../SECURITY.md).

Every chat/agent operates under one of three permission levels (`PermissionLevel`). Workspace containment is enforced using `resolve_canonical_or_lexical`, which canonicalizes the deepest existing ancestor path to prevent symlink/junction traversal and `..` escapes, and uses case-insensitive prefix matching on Windows (avoiding sibling-prefix spoofing such as matching `Project2` against `Project`).

| Level | File Read | File Write / Delete | Shell Commands | In-App Browser | Desktop Computer Use | Work Items & Automations |
| --- | --- | --- | --- | --- | --- | --- |
| `sandbox` (Sandbox — Read-Only) | Workspace only | **Blocked** | Allowlisted read-only commands, version checks (`--version`/`-v`/`-V`), and read-only `git` subcommands inside workspace only. Blocks subshells/command substitution (`$(`, `` ` ``), file redirects (`>`/`>>`), .NET IO calls, scripts, and mutating/network cmdlets. | Read-only (navigate, read, snapshot, network, wait, fetch, screenshot, close). Blocks `browser_click`, `browser_type`, `browser_select`, `browser_drag`. | **Blocked** (`list_windows`, `read_screen_elements`, `capture_desktop_screenshot`, `computer_action`). | Goals, plans, tasks, and listing workflows/skills/MCP OK. Blocks creating/editing/running/deleting schedules, workflows, documents, custom skills, or MCP servers. |
| `standard` (Standard — Workspace) | Workspace only | Workspace only | Full shell access inside workspace. Blocks destructive OS/system commands (e.g., `shutdown`, `diskpart`, `bcdedit`, `format`, `reg add/delete`, `takeown`, `icacls`, `schtasks /create`, `hklm:`) and blocks mutating filesystem commands or redirects targeting paths outside the workspace. | Full access | Read-only screen inspection OK (`list_windows`, `read_screen_elements`, `capture_desktop_screenshot`). Blocks `computer_action`. | Full access to goals, plans, tasks, documents, schedules, workflows, skills, and MCP servers. |
| `full` (Full access — Whole PC) | Unrestricted | Unrestricted | Unrestricted | Full access | Full control including `computer_action`. | Full access |

Additional API-level guardrails:

- On `/api/fs/list`, `/api/fs/read`, `/api/fs/write`, and `/api/powershell/run`, if `chatId` is omitted, callers **cannot** self-escalate to `full` permission (except `/api/powershell/run` with `interactiveTab: true`), and `workspacePath` (or `cwd`) is required when not `full`.
- On `/api/vault/*` write endpoints (`POST /api/vault/checkpoints`, `/api/vault/restore`, `/api/vault/restore-file`), `sandbox` chats are rejected with `403 PERMISSION_DENIED`.
- Imported backup archives (`POST /api/system/backup/import`) enforce safe relative paths, per-entry (`16 MB`) and total (`128 MB`) decompression limits, allowlist `.md`/`.json`/`.txt` under `memory/` and `skills/`, run Skill Guard on imported skills, and force all imported lifecycle hooks to `enabled: false` so backups cannot silently activate shell commands.

---

## 5. Skill Guard Static Scanning

Before custom skills are trusted or imported from a backup ZIP, `skill_guard::scan_skill` (also exposed via `POST /api/skills/scan`) performs deterministic static analysis and returns `{ ok, name, safe, riskLevel, findings }`. Any `high`-severity finding sets `safe: false` and `riskLevel: "high"`.

| Rule ID | Severity | What It Detects |
| --- | --- | --- |
| `hardcoded_secret` | `high` | Runs `skill_memory::redact_secrets` over the content; triggers if any API key prefix, private key block, Bearer token, `.env` assignment, or inline secret is changed. |
| `destructive_rm` | `high` | Destructive recursive deletes such as `rm -rf` on `/`, `~`, `$HOME`, or `*`, or `Remove-Item -Recurse -Force` on a drive root. |
| `encoded_exec` | `high` | Obfuscated/remote execution patterns (`powershell -enc`/`-encodedcommand`, `Invoke-Expression`, `iex(`, `curl ... \| sh/bash/powershell`). |
| `prompt_injection` | `high` | Instruction-override phrases (`ignore previous instructions`, `override system prompt`, `reveal your api key/secret/password`). |
| `disk_format` | `high` | Disk formatting or OS shutdown commands (`Format-Volume`, `diskpart`, `shutdown /s`, `mkfs.`). |
| `sensitive_files` | `medium` | References to sensitive credential or database files (`.env`, `auth.json`, `id_rsa`, `zeto.redb`, `credentials.json`). |

Clean skills with no findings return `safe: true` and `riskLevel: "low"`.

---

## 6. Crash Reporting and Redaction Guarantees

Crash reports capture fatal Rust panics (`install_panic_hook`) and frontend runtime errors (`POST /api/crash-reports`) locally under `<data_dir>/bug-reports/` as atomic JSON files, pruned to the latest `50` reports.

### Local Redaction Pipeline

Before writing a report to disk or transmitting it, `crash_report::sanitize_text` executes:

1. **Vault secret scrubbing:** Collects active stored secrets from `zeto.redb` and replaces exact occurrences with `[REDACTED]` (note: Rust panic hooks pass `db: None` to avoid lock contention during unwind, while still running steps 2–5).
2. **Inline pattern redaction:** Strips Bearer tokens, Basic auth headers, common API key prefixes, and `api_key`/`token`/`secret`/`password`/`authorization` assignments.
3. **URL query redaction:** Replaces sensitive query parameter values with `[REDACTED]`.
4. **Home directory stripping:** Replaces the current user's home directory path (forward-slash and backslash variants, case-insensitive on Windows) with `~`.
5. **User profile prefix regex:** Replaces any remaining `C:\Users\<name>`, `/Users/<name>`, or `/home/<name>` prefixes with `~`.
6. **Field truncation:** Caps `message` at `2,000` characters, `location` at `400` characters, and `stack` at `8,000` characters.

### Transport Rules & Opt-Out

- **HTTPS enforcement:** `validate_endpoint` permits only `https://` URLs for remote endpoints, or `http://127.0.0.1`, `http://localhost`, and `http://::1` for local testing. Non-HTTPS remote URLs are rejected.
- **No network I/O during panics:** The Rust panic hook writes only to disk; pending reports are uploaded asynchronously on the next startup only when `enabled: true`, `autoSend: true`, and an endpoint is configured.
- **Default endpoint behavior:** If `ZETO_CRASH_REPORT_ENDPOINT` is not set at runtime or compile time, no remote endpoint is configured (`autoSend` defaults to `false`), and reports stay strictly on disk.
- **User controls:** You can disable collection (`enabled: false`), disable auto-upload (`autoSend: false`), inspect stored payloads (`GET /api/crash-reports`), send a redacted diagnostic test (`POST /api/crash-reports/test`), or delete all local reports (`DELETE /api/crash-reports`).

### Stored Memory Redaction

Skill-memory Markdown writes also pass through `skill_memory::redact_secrets`, redacting private key blocks, `Authorization: Bearer` headers, common API/token prefixes, `.env` credential assignments, and inline JSON/prose passwords and tokens before saving to disk.

---

## 7. Secret-Safe Git Practices

When developing, extending, or automating repositories with Zeto:

- **Never commit runtime data or keys:** Keep `zeto.redb`, `.vault.key`, `bug-reports/`, `artifacts/`, `.env`, `auth.json`, and `credentials.json` out of version control.
- **Use the Credential Vault, not workflow JSON:** Reference vault credentials with template placeholders instead of embedding raw tokens in HTTP request nodes, headers, URLs, or shell commands.
- **Review backups and diffs before sharing:** Although `GET /api/system/backup` excludes secrets and credential vaults, review exported `memory/` and `skills/` files before sharing externally.
- **Keep release signing keys private:** Only embed the updater **public** key (`ZETO_UPDATER_PUBKEY`) in builds and CI configuration; never commit private signing keys.
- **Verify skills with Skill Guard:** Run untrusted Markdown skill instructions through `POST /api/skills/scan` before saving or sharing them.
- **Audit hooks after backup restore:** All lifecycle hooks imported from backups are reset to `enabled: false`; inspect every hook command before re-enabling it.
