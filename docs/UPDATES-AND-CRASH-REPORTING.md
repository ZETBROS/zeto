# Zeto Auto-Updates & Crash Reporting

This document specifies the exact runtime behavior, configuration precedence, event contracts, privacy guarantees, payload schemas, and receiver endpoint design for Zeto's auto-updater (`src-tauri/src/updater.rs`) and crash reporter (`src-tauri/src/crash_report.rs`).

---

## 1. Auto-Updater (`src-tauri/src/updater.rs`)

Zeto uses `tauri-plugin-updater` v2 with Minisign signature verification. Non-desktop builds return `supported: false` / `configured: false` cleanly.

### Configuration Precedence

`resolve_updater_config(tauri_updater_conf)` resolves the public signing key and feed endpoints in the following strict order:

1. **Runtime environment variables:**
   - `ZETO_UPDATER_PUBKEY` (non-empty, trimmed)
   - `ZETO_UPDATER_ENDPOINT` (non-empty, trimmed; supports comma-separated URLs)
2. **Compile-time baked environment variables (`option_env!`):**
   - `option_env!("ZETO_UPDATER_PUBKEY")`
   - `option_env!("ZETO_UPDATER_ENDPOINT")`
   *(Used when values are supplied at release build time in CI.)*
3. **`src-tauri/tauri.conf.json` → `plugins.updater`:**
   - `pubkey`: string
   - `endpoints`: array of URL strings
4. **Default endpoint fallback (endpoints only):**
   - `DEFAULT_UPDATER_ENDPOINT`:
     ```
     https://github.com/zetbros/zeto/releases/latest/download/latest.json
     ```
   - There is **no** fallback for `pubkey`. If no public key is resolved from steps 1–3, `configured` is `false`, update checks return `{ ok: true, configured: false, available: false }`, and downloads are refused.

The status payload also includes `fromTauriConf: boolean`, which is `true` only when `ZETO_UPDATER_PUBKEY` (env or baked) is absent and `plugins.updater.pubkey` is present.

### Endpoint Transport Rules

Before initializing the updater, `build_updater` parses every endpoint URL and enforces:
- Scheme must be `https://`, **except** loopback hosts `127.0.0.1` or `localhost` (for local testing).
- At least one valid endpoint URL must exist.

### Tauri IPC Commands

All commands are registered in `src-tauri/src/lib.rs` and called from `src/lib/api/apiSystem.ts`:

| Command | Behavior |
| --- | --- |
| `updater_get_status` | Returns `{ ok, supported, currentVersion, configured, pubkeyConfigured, fromTauriConf, endpoints }`. |
| `updater_check` | Checks the configured feed(s). When unconfigured, returns `ok: true, configured: false, available: false` with a setup message. When an update is available, returns `{ ok, configured, available: true, currentVersion, version, date, body, endpoints }`. |
| `updater_download_and_install` | Re-checks the feed, streams and verifies the Minisign-signed bundle, emits `zeto:updater-progress` events, installs the update, and returns `{ ok: true, installed: true, version }`. |
| `updater_restart` | Calls `app.restart()` to relaunch into the installed version. |

### Progress Event Contract (`zeto:updater-progress`)

During `updater_download_and_install`, the backend emits `zeto:updater-progress` events on the Tauri event bus:

```json
{ "phase": "downloading", "downloaded": 1048576, "total": 4194304, "percent": 25.0 }
{ "phase": "installing", "percent": 100.0 }
{ "phase": "ready", "version": "0.2.0", "percent": 100.0 }
```

When `content_len` is omitted by the server, `total` is `0` and `percent` stays `0.0` until the `"installing"` phase.

### `latest.json` Manifest Format

Tauri v2 updater endpoints serve a JSON document mapping platform keys to signed artifact URLs and Minisign signatures (generated automatically when `bundle.createUpdaterArtifacts` is `true`, `includeUpdaterJson: true` is set in `.github/workflows/release.yml`, and `TAURI_SIGNING_PRIVATE_KEY` is configured):

```json
{
  "version": "0.2.0",
  "notes": "Bug fixes and performance improvements.",
  "pub_date": "2026-01-15T18:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "<base64-minisign-signature>",
      "url": "https://github.com/zetbros/zeto/releases/download/v0.2.0/Zeto_0.2.0_x64-setup.exe"
    },
    "darwin-aarch64": {
      "signature": "<base64-minisign-signature>",
      "url": "https://github.com/zetbros/zeto/releases/download/v0.2.0/Zeto_aarch64.app.tar.gz"
    },
    "darwin-x86_64": {
      "signature": "<base64-minisign-signature>",
      "url": "https://github.com/zetbros/zeto/releases/download/v0.2.0/Zeto_x64.app.tar.gz"
    },
    "linux-x86_64": {
      "signature": "<base64-minisign-signature>",
      "url": "https://github.com/zetbros/zeto/releases/download/v0.2.0/Zeto_0.2.0_amd64.AppImage"
    }
  }
}
```

### Settings UI (`Settings → Updates & Diagnostics`)

Implemented in `src/components/settings/UpdatesAndCrashTab.tsx` (opened via the **Updates & Diagnostics** tab in `SettingsModal.tsx`):
- Displays current version (`v<currentVersion>`), signing status (`Signed auto-updates enabled` vs `Signing key not configured yet` vs `Web-only session`), and active feed URL.
- **Check for Updates** button → displays release version, release date, and release notes (`body`).
- **Download & Install** button → displays live progress bar driven by `zeto:updater-progress`.
- **Restart Now** button once installation finishes (`phase === "ready"`).

---

## 2. Crash Reporting (`src-tauri/src/crash_report.rs`)

Zeto captures Rust panics and frontend runtime errors locally first and optionally uploads sanitized JSON payloads to an HTTPS receiver.

### Privacy & Redaction Design

Zeto's crash reporter is strictly scoped to diagnostic metadata:
- **Never collected:** prompts, chat messages, memories, user files, or API keys.
- **Secret redaction via `src-tauri/src/credentials.rs`:**
  1. When a database handle is safe to lock (all non-panic reports recorded via `record_crash_report`), `collect_secret_values(db)` decrypts stored credential values (length ≥ 6) and `redact_string` replaces exact matches with `[REDACTED]`.
  2. `redact_inline_secret_patterns` replaces `Bearer ...`, `Basic ...`, common API token prefixes (`sk-...`, `ghp_...`, `gho_...`, `xox[baprs]-...`, `AIza...`), and key/value secret assignments (`api_key`, `token`, `secret`, `password`, `authorization`) with `[REDACTED]`.
  3. `redact_url_query_secrets` redacts sensitive query string parameters (e.g., `api_key`, `token`, `secret`, `password`, `sig`, `signature`, `auth`, `key`) to `[REDACTED]`.
- **Home directory stripping:**
  - Replaces the current user's home directory (`default_home_dir()`, handling both `/` and `\` variants, ASCII case-insensitive on Windows) with `~`.
  - Applies regex replacement for common user profile prefixes (`<DRIVE>:\Users\<name>`, `/Users/<name>`, `/home/<name>`) even when environment variables differ.
- **Truncation caps:**
  - `message`: max `2,000` characters (`MAX_MESSAGE_CHARS`)
  - `location`: max `400` characters (`MAX_LOCATION_CHARS`)
  - `stack`: max `8,000` characters (`MAX_STACK_CHARS`)
  - Truncated strings end with `\n...[truncated <N> chars]`.

> **Panic hook locking caveat:** Inside `install_panic_hook`, `build_report` is intentionally called with `db = None` so the panic handler never attempts to acquire `redb` locks during a crash. Inline secret regex redaction, URL query redaction, and home-path stripping still run unconditionally.

### Local Panic Hook & Storage

- `install_panic_hook(db)` registers a global Rust panic hook once (`OnceLock`), called on startup in both desktop and `--web-only` modes in `src-tauri/src/lib.rs`.
- On panic, it writes a sanitized JSON file **synchronously** with **zero network I/O** inside the panic context, then chains to the previous panic hook.
- Writes are atomic: serialized to `.<id>.tmp` then renamed to `<YYYYMMDDTHHMMSSZ>-<id>.json` inside `<data_dir>/bug-reports/`.
  - `<data_dir>` resolves to `ZETO_DATA_DIR` if set, otherwise `<OS data directory>/Zeto/data` (`src-tauri/src/db.rs`).
- Local retention: keeps at most **50** JSON files (`MAX_LOCAL_REPORTS`); oldest filenames are pruned automatically.
- **Release build note:** `src-tauri/Cargo.toml` sets `panic = "abort"` and `strip = true` in `[profile.release]`. The Rust panic hook still runs before aborting; backtrace detail depends on OS symbols / `RUST_BACKTRACE`.

### Frontend Error Capture (`src/lib/crashReporter.ts`)

`initGlobalCrashReporter()` listens for:
- `window` `"error"` → `source: "frontend_error"`
- `window` `"unhandledrejection"` → `source: "unhandled_rejection"`
- React error boundaries call `reportCrash` → `source: "react_boundary"`

Client-side throttling prevents crash loops from flooding disk or network:
- Max **10 reports per 60 seconds** (`MAX_REPORTS_PER_WINDOW = 10`, `WINDOW_MS = 60_000`).
- Duplicate fingerprints (`source|message[0..120]|location[0..80]`) are suppressed for **15 seconds**.

### Configuration, Environment Variables & Startup Upload

Configuration is persisted in `redb` under the KV key `crash_report_config`:

```json
{
  "enabled": true,
  "autoSend": false,
  "endpoint": ""
}
```

- **Built-in endpoint resolution (`built_in_endpoint`):** checks runtime `ZETO_CRASH_REPORT_ENDPOINT`, then compile-time `option_env!("ZETO_CRASH_REPORT_ENDPOINT")`.
- **Default config:** `enabled: true`, `endpoint: <built_in_endpoint or "">`, `autoSend: !<endpoint is empty>`.
- If the saved `endpoint` is empty, `load_config` fills it from `built_in_endpoint()` if present.
- **HTTPS enforcement (`validate_endpoint`):**
  - Empty string `""` is valid (local-only mode).
  - Requires `https://`, except `http://` on loopback hosts `127.0.0.1`, `localhost`, or `::1` for local testing.
  - Any other scheme or non-loopback `http://` URL is rejected.
- **Startup upload:** `src-tauri/src/server.rs` calls `crash_report::spawn_pending_crash_upload(db)` on startup. If `enabled && auto_send && !endpoint.trim().is_empty()` and any local report has `sent: false`, unsent reports upload asynchronously in the background.
- Reports created via `POST /api/crash-reports` also spawn an immediate background upload when `autoSend` is enabled and an endpoint is configured.

### Local Runtime REST API (`src-tauri/src/server/crash_api.rs`)

| Method & Path | Purpose |
| --- | --- |
| `GET /api/crash-reports` | Returns `{ ok, config, reports, pendingCount, defaultEndpointConfigured, appVersion }`. |
| `POST /api/crash-reports` | Validates non-empty `message`, sanitizes and saves report, optionally triggers background send. |
| `DELETE /api/crash-reports` | Deletes all `.json` files in `<data_dir>/bug-reports/`. |
| `PUT` / `PATCH /api/crash-reports/config` | Updates `enabled`, `autoSend`, and/or `endpoint` (validates HTTPS/loopback). |
| `POST /api/crash-reports/send` | Sends all unsent reports, or a single report when `{ "id": "cr-..." }` is supplied. |
| `POST /api/crash-reports/test` | Records a `manual_test` report (even if capture is disabled) and attempts delivery if an endpoint is configured. |

In `Settings → Updates & Diagnostics`, users can toggle **Capture local crash reports**, toggle **Automatically send reports to ZetBros**, edit/save the receiver URL, click **Send Pending**, **Send Test Report**, **Clear Logs**, and expand any stored JSON record to inspect its exact contents before sending.

---

## 3. Outbound HTTP Request & JSON Payload Schema

`send_report_http` sends an HTTP `POST` with a **10-second timeout** and expects any HTTP `2xx` status code (otherwise records `Endpoint returned HTTP <code>` in `lastSendError`).

### HTTP Headers

```http
POST <configured-endpoint> HTTP/1.1
Content-Type: application/json
X-Zeto-Version: 0.1.0
X-Zeto-Report-Id: cr-3f2a9c4b1e8d4f0a9b2c3d4e5f6a7b8c
```

### JSON Payload (`CrashReportRecord`, camelCase)

```json
{
  "id": "cr-3f2a9c4b1e8d4f0a9b2c3d4e5f6a7b8c",
  "source": "rust_panic",
  "appVersion": "0.1.0",
  "os": "windows",
  "arch": "x86_64",
  "timestamp": "2026-01-15T18:05:12.345Z",
  "message": "index out of bounds: the len is 0 but the index is 1",
  "location": "src/example.rs:42:9",
  "stack": "   0: ...\n   1: ...",
  "sent": false,
  "sentAt": null,
  "lastSendError": null
}
```

| Field | Type | Notes |
| --- | --- | --- |
| `id` | `string` | `cr-` + 32-char lowercase hex UUID v4 |
| `source` | `string` | One of `rust_panic`, `frontend_error`, `unhandled_rejection`, `react_boundary`, `manual_test`, `runtime_error` |
| `appVersion` | `string` | `CARGO_PKG_VERSION` |
| `os` | `string` | `std::env::consts::OS` (e.g., `windows`, `macos`, `linux`) |
| `arch` | `string` | `std::env::consts::ARCH` (e.g., `x86_64`, `aarch64`) |
| `timestamp` | `string` | ISO-8601 UTC timestamp |
| `message` | `string` | Sanitized error message (≤ 2,000 chars + truncation notice) |
| `location` | `string` | Sanitized file/line/column or UI context (≤ 400 chars) |
| `stack` | `string` | Sanitized backtrace / JS stack (≤ 8,000 chars) |
| `sent` | `boolean` | Local delivery flag (`false` at transmission time; updated to `true` after `2xx`) |
| `sentAt` | `string \| null` | ISO-8601 timestamp recorded locally after `2xx` |
| `lastSendError` | `string \| null` | Last error message if a previous upload attempt failed |

---

## 4. Example Receiver Endpoint Specification

Any HTTPS endpoint implementing `POST /api/crash-reports` can receive Zeto crash reports. Recommended receiver invariants:
- Reject payloads larger than **64 KiB** (`413 Payload Too Large`).
- Validate `id` starts with `cr-`, `source` is in the known enum, and `appVersion`/`os`/`arch` are short strings.
- Rate-limit by client IP and deduplicate by `X-Zeto-Report-Id` (or `id`) to make retries idempotent.
- Re-run lightweight secret scrubbing defensively before storage; never log full raw request bodies to plaintext stdout.
- Respond `202 Accepted` (or `200 OK`) promptly so the client's 10-second timeout never trips.

### Example A — Cloudflare Worker (`POST /api/crash-reports`)

```ts
const ALLOWED_SOURCES = new Set([
  "rust_panic",
  "frontend_error",
  "unhandled_rejection",
  "react_boundary",
  "manual_test",
  "runtime_error",
]);
const MAX_BYTES = 64 * 1024;

export default {
  async fetch(req: Request, env: { CRASH_BUCKET: R2Bucket }): Promise<Response> {
    if (req.method !== "POST") return new Response("Method Not Allowed", { status: 405 });
    const contentLength = Number(req.headers.get("content-length") || 0);
    if (contentLength > MAX_BYTES) return new Response("Payload Too Large", { status: 413 });

    const raw = await req.text();
    if (raw.length > MAX_BYTES) return new Response("Payload Too Large", { status: 413 });

    let payload: Record<string, unknown>;
    try {
      payload = JSON.parse(raw);
    } catch {
      return new Response("Invalid JSON", { status: 400 });
    }

    const id = typeof payload.id === "string" ? payload.id : "";
    const source = typeof payload.source === "string" ? payload.source : "";
    const appVersion = typeof payload.appVersion === "string" ? payload.appVersion.slice(0, 32) : "unknown";
    if (!/^cr-[a-f0-9]{32}$/.test(id) || !ALLOWED_SOURCES.has(source)) {
      return new Response("Invalid report payload", { status: 400 });
    }

    const day = new Date().toISOString().slice(0, 10);
    await env.CRASH_BUCKET.put(`crashes/${appVersion}/${day}/${id}.json`, JSON.stringify({
      id,
      source,
      appVersion,
      os: String(payload.os ?? "").slice(0, 32),
      arch: String(payload.arch ?? "").slice(0, 32),
      timestamp: String(payload.timestamp ?? "").slice(0, 64),
      message: String(payload.message ?? "").slice(0, 2200),
      location: String(payload.location ?? "").slice(0, 500),
      stack: String(payload.stack ?? "").slice(0, 8200),
      headerVersion: req.headers.get("X-Zeto-Version"),
      headerReportId: req.headers.get("X-Zeto-Report-Id"),
      receivedAt: new Date().toISOString(),
    }), {
      httpMetadata: { contentType: "application/json" },
    });

    return Response.json({ ok: true, id }, { status: 202 });
  },
};
```

### Example B — Minimal Node.js 24 (`node:http`) Receiver

```ts
import http from "node:http";

const MAX_BYTES = 64 * 1024;
const server = http.createServer((req, res) => {
  if (req.method !== "POST" || req.url !== "/api/crash-reports") {
    res.writeHead(404).end();
    return;
  }
  const chunks: Buffer[] = [];
  let total = 0;
  req.on("data", (chunk: Buffer) => {
    total += chunk.length;
    if (total > MAX_BYTES) {
      res.writeHead(413).end();
      req.destroy();
      return;
    }
    chunks.push(chunk);
  });
  req.on("end", () => {
    try {
      const report = JSON.parse(Buffer.concat(chunks).toString("utf8"));
      if (typeof report.id !== "string" || !report.id.startsWith("cr-")) {
        res.writeHead(400).end("Invalid report id");
        return;
      }
      // Persist report to database or object store (idempotent on report.id).
      res.writeHead(202, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ ok: true, id: report.id }));
    } catch {
      res.writeHead(400).end("Invalid JSON");
    }
  });
});

server.listen(8080, "127.0.0.1");
```

*(For local end-to-end testing, point **Settings → Updates & Diagnostics** at `http://127.0.0.1:8080/api/crash-reports` and click **Send Test Report**.)*

### Example C — Rust Axum Handler Skeleton

```rust
use axum::{http::{HeaderMap, StatusCode}, Json};
use serde_json::{json, Value};

async fn ingest_crash_report(
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let Some(id) = body.get("id").and_then(Value::as_str).filter(|s| s.starts_with("cr-")) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "ok": false, "error": "invalid_id" })));
    };
    let _ver = headers.get("x-zeto-version").and_then(|v| v.to_str().ok());
    // Validate field lengths, deduplicate by `id`, persist to storage.
    (StatusCode::ACCEPTED, Json(json!({ "ok": true, "id": id })))
}
```
