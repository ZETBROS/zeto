# Troubleshooting — Zeto (by ZetBros)

Common issues, environment overrides, platform dependencies, and recovery procedures for Zeto desktop and `--web-only` deployments.

---

## 1. Platform Installation & Startup Warnings

### Windows: SmartScreen "Windows protected your PC"
Unsigned or newly published current-user NSIS installers (`installMode: "currentUser"`) can trigger Windows Defender SmartScreen before reputation builds up.

- Verify you downloaded the installer from the official ZetBros release channel.
- Click **More info** -> **Run anyway** to proceed with installation.

### macOS: Gatekeeper "cannot be opened because the developer cannot be verified"
Requires macOS `12.0` or later (`bundle.macOS.minimumSystemVersion: "12.0"`). For unsigned local or pre-release builds:

- Right-click `Zeto.app` in Finder -> **Open** -> **Open** (or allow it under **System Settings -> Privacy & Security**).
- Alternatively, clear the quarantine attribute if you trust the build source:
  ```bash
  xattr -dr com.apple.quarantine /Applications/Zeto.app
  ```

### Linux: Unsigned AppImage / Executable Permissions
- Make an AppImage executable before launching:
  ```bash
  chmod +x Zeto_*.AppImage
  ```
- If FUSE is unavailable on minimal distributions, extract and run it directly:
  ```bash
  ./Zeto_*.AppImage --appimage-extract-and-run
  ```

---

## 2. WebView Runtime Dependencies

### Windows: WebView2 Missing or In-App Browser Conflicts
- Tauri on Windows requires the **Microsoft Edge WebView2 Runtime** (pre-installed on Windows 11 and most updated Windows 10 systems). If the window stays blank or fails to start, install the Evergreen WebView2 Runtime from Microsoft.
- Zeto's in-app browser child webviews create a dedicated profile under `<LocalDataDir>\Zeto\inapp-browser-profile` and pass `--remote-debugging-port=9230`. If another process locks that profile or port, Zeto automatically retries without custom `data_directory`/args as a fallback. Closing conflicting WebView2/browser instances using port `9230` resolves persistent CDP attach failures.

### Linux: WebKitGTK / GTK Libraries Missing
Zeto's `.deb` bundle leaves runtime dependency resolution to the system (`bundle.linux.deb.depends: []`). On minimal Linux installations or containers, install the WebKitGTK and GTK3 packages matching your distribution (for example, `libwebkit2gtk-4.1-0` / `libgtk-3-0` on Debian/Ubuntu, or `webkit2gtk4.1` on Fedora), plus SSL/TLS libraries (`ca-certificates`).

---

## 3. Port Conflicts & `--web-only` Mode

### Overriding the Local API Port (`ZET_OPERATOR_PORT`)
- **Desktop mode:** Binds to `127.0.0.1:0` (OS-assigned ephemeral port) by default so it does not collide with other local tools.
- **Override:** Set `ZET_OPERATOR_PORT` to a specific port number if you need a stable local port:
  ```powershell
  # Windows PowerShell
  $env:ZET_OPERATOR_PORT = "4201"
  ```
  ```bash
  # macOS / Linux
  export ZET_OPERATOR_PORT=4201
  ```
- If you see `Failed to bind local API on 127.0.0.1:<port>`, another process already owns that port—unset `ZET_OPERATOR_PORT` or pick a free port.

### Running Headless (`--web-only` Mode)
Start the embedded Axum API without opening a Tauri desktop window:

```bash
./zeto --web-only
# or via environment variable:
ZETO_WEB_ONLY=1 ./zeto
```

Behavior:
- Defaults to port `4201` unless `ZET_OPERATOR_PORT` is set.
- Reads `ZETO_API_TOKEN` if non-empty; otherwise generates a random 256-bit token and prints it once on stderr:
  `[zeto] web-only API listening on http://127.0.0.1:<port> (token: <token>)`
- Remember that CORS only allows `http://tauri.localhost`, `https://tauri.localhost`, `tauri://localhost` (and `http://127.0.0.1:4200` / `http://localhost:4200` in debug builds). Use direct HTTP clients with `Authorization: Bearer <token>` or update origins only in local debug builds.

---

## 4. Custom Data Directory (`ZETO_DATA_DIR`)

By default, Zeto stores `zeto.redb`, `artifacts/`, `memory/`, `skills/`, `bug-reports/`, and (on non-Windows fallback) `.vault.key` inside the OS application data directory resolved by `dirs::data_dir()` + `Zeto/data`:

| OS | Default Data Directory |
| --- | --- |
| Windows | `%APPDATA%\Zeto\data` |
| macOS | `$HOME/Library/Application Support/Zeto/data` |
| Linux | `$XDG_DATA_HOME/Zeto/data` (usually `$HOME/.local/share/Zeto/data`) |

To isolate testing, run portable profiles, or move data to another drive, set `ZETO_DATA_DIR`:

```powershell
# Windows PowerShell
$env:ZETO_DATA_DIR = "D:\ZetoTestData"
```
```bash
# macOS / Linux
export ZETO_DATA_DIR="$HOME/zeto-profile"
```

Always quit Zeto before moving or switching data directories.

---

## 5. Auto-Updater Signing Key Not Configured

Calling `updater_check` or checking updates in Settings may display:

> `Auto-updater signing key is not configured yet in this build. Set ZETO_UPDATER_PUBKEY at release build time or configure plugins.updater in tauri.conf.json.`

Why this happens:
- The build has no updater public key. The checked-in `src-tauri/tauri.conf.json` holds the ZetBros key and feed, so this appears only when a fork or local change removed the key and supplied no other.
- `updater_download_and_install` also fails closed if no public key is set.

How to fix:
- **End users:** Install a release from `https://github.com/ZETBROS/zeto/releases`. Updates are Minisign signed; the installers are not operating-system code signed.
- **Self-hosters / release builders:** Supply the public key via `ZETO_UPDATER_PUBKEY` (and optional comma-separated `ZETO_UPDATER_ENDPOINT` `https://` URLs) or populate `plugins.updater.pubkey` and `plugins.updater.endpoints` in `src-tauri/tauri.conf.json` before building.

---

## 6. Crash Report Endpoint HTTPS Validation Error

When saving crash report settings (`PUT /api/crash-reports/config` or Settings -> Updates & Diagnostics), you may receive:

> `Crash report endpoint must use https:// (or http://localhost for local testing).`

How to fix:
- Use an `https://` URL for any remote crash-report receiver.
- Plain `http://` is permitted **only** for loopback hosts: `127.0.0.1`, `localhost`, or `::1`.
- Leave the endpoint blank if you want crash reports stored strictly locally under `<data_dir>/bug-reports/` without remote upload.

---

## 7. Linux `secret-tool` / Secret Service Fallback

On Linux, Zeto attempts to store the 32-byte AES-256-GCM vault master key in the desktop Secret Service via `secret-tool`.

- If `secret-tool` is not installed or no keyring daemon is running (common in tiling window managers, WSL, or headless servers), Zeto automatically falls back to saving the key at `<data_dir>/.vault.key` with file mode `0600` (owner read/write only).
- To use desktop Secret Service integration instead, install `libsecret-tools` (Debian/Ubuntu) or `libsecret` (Fedora/Arch), ensure a Secret Service daemon (e.g., GNOME Keyring or KWallet) is running and unlocked, and migrate if needed.
- **Warning:** Do **not** delete `<data_dir>/.vault.key` while encrypted entries exist in `zeto.redb` unless your key is stored in the OS keyring—losing the master key makes existing `aesgcm:v1:` secrets permanently unreadable (`AES-GCM decryption failed (key mismatch or tampered data).`).

---

## 8. Stale Start Menu Install vs. Dev Build

If UI changes or bug fixes do not appear after rebuilding from source:

- **Single-instance guard:** Zeto registers `tauri-plugin-single-instance` before opening `zeto.redb`. If an older Start Menu / installed copy is already running in the background, launching a dev build simply focuses the existing window and exits.
- **Fix:**
  1. Fully quit the running Zeto instance (`window_close` on the main window or terminate it from Task Manager / Activity Monitor / `ps`).
  2. Confirm whether you launched the installed `currentUser` NSIS build (`%LOCALAPPDATA%\Programs\Zeto` or Start Menu shortcut) vs. the newly compiled dev/release binary in `src-tauri/target/`.
  3. Notice that both share the same default `ZETO_DATA_DIR` unless you isolate the dev build with `ZETO_DATA_DIR`.

---

## 9. Resetting Corrupted Local State Safely

If Zeto fails to open `zeto.redb` or hits repeated startup crashes:

1. **Close all Zeto processes** first so no handle locks `zeto.redb`.
2. **Back up the entire data directory** before removing anything:
   - Copy `<data_dir>` (see Section 4) to a timestamped backup folder.
   - Keep `.vault.key` (on macOS/Linux fallback) if you want to preserve access to any encrypted vault blobs.
3. **Clear only the corrupted component first:**
   - **Corrupt crash report JSON:** Delete files inside `<data_dir>/bug-reports/` (or run `DELETE /api/crash-reports` once running).
   - **Stale in-app browser cache:** On Windows, remove `<LocalDataDir>\Zeto\inapp-browser-profile`.
   - **Corrupt `zeto.redb` database:** Move `<data_dir>/zeto.redb` aside (e.g., rename to `zeto.redb.bak`). On the next launch, Zeto creates a fresh `zeto.redb` and re-seeds defaults while leaving `memory/`, `skills/`, and `artifacts/` intact.
4. **Restore data** from a previously exported backup ZIP (see Section 10) and re-enter API keys / OAuth tokens / vault secrets.

---

## 10. Backup and Restore

### Exporting a Backup
Download a secret-free portable ZIP via the UI or API:

```bash
curl -sS -H "Authorization: Bearer <token>" \
  "http://127.0.0.1:<port>/api/system/backup" \
  -o zeto-backup.zip
```

Included in `zeto-backup.zip`:
- `manifest.json` (`format: "zeto-backup-v1"`, `excludesSecrets: true`)
- `data/chats.json`, `data/groupies.json`, `data/goals.json`, `data/plans.json`, `data/tasks.json`, `data/automations.json`, `data/workflows.json`, `data/hooks.json`, `data/assistant.json`
- `memory/` and `skills/` files (individual files `> 4 MB` and `.tmp` files are skipped)

**Not** included (by design):
- API provider keys, OAuth access tokens, Credential Vault secrets, connector tokens, and `.vault.key`

### Importing a Backup
Upload the ZIP via Settings or raw POST:

```bash
curl -sS -X POST -H "Authorization: Bearer <token>" \
  --data-binary @zeto-backup.zip \
  "http://127.0.0.1:<port>/api/system/backup/import"
```

Safety checks during import:
- Rejects traversal/absolute paths, individual entries `> 16 MB`, and total uncompressed archives `> 128 MB`.
- Restores only `.md`, `.json`, and `.txt` files under `memory/` and `skills/`.
- Runs **Skill Guard** on every file under `skills/` or `memory/skills/` and skips any flagged with `safe: false`.
- Forces all restored lifecycle hooks in `data/hooks.json` to `enabled: false`; review and re-enable them manually after import.
- Check the `errors` array in the JSON response for any skipped entries, then re-configure API keys and credentials in Settings.

### Full Encrypted Local Snapshot (Same Machine / Same OS User)
If you need a full local snapshot including encrypted credentials for the **same OS user**:
- Quit Zeto and copy the entire `<data_dir>` folder (including `zeto.redb`, `memory/`, `skills/`, and `artifacts/`).
- On **Windows**, DPAPI-encrypted values (`dpapi:v1:`) can only be decrypted by the same Windows user profile.
- On **macOS/Linux**, `aesgcm:v1:` values require the matching master key in Keychain / Secret Service or `<data_dir>/.vault.key`.
