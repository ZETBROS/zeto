# Distributing Zeto on `zetbros.com`

> **Status: planned, not live.** `zetbros.com/download`, `/releases/*`, `/install.ps1` and `/install.sh` returned 404 when last checked. Until they serve real content, direct users to GitHub: installers and checksums at <https://github.com/ZETBROS/zeto/releases/latest>, and install scripts at `https://raw.githubusercontent.com/ZETBROS/zeto/main/install.ps1` and `.../install.sh` (see [installer guide](../packaging/installers/README.md)).

This document describes how to host Zeto desktop downloads on **`zetbros.com`**, backed by **GitHub Releases** (`https://github.com/zetbros/zeto/releases`), including `latest.json` mirroring/redirects, the OS/architecture selector, user checksum verification instructions, and OS trust warnings before and after signing.

---

## 0. How People Install

1. **Recommended: the terminal command.** Show it first on any download page:

   ```powershell
   irm https://raw.githubusercontent.com/ZETBROS/zeto/main/install.ps1 | iex
   ```

2. **Secondary: download from GitHub Releases**, with this note beside the button: Zeto is not code signed, so Windows may show *"Windows protected your PC"* (**More info → Run anyway**) and Smart App Control may block it; check the file's SHA-256 against `SHA256SUMS` (Section 4).

Paid code signing is optional. Only Windows has published releases so far.

---

## 1. Hosting Architecture

Use **GitHub Releases** as the immutable artifact origin and **`zetbros.com`** as the stable public storefront and updater proxy:

- **Zero binary egress cost** for installers on `zetbros.com` (redirect download routes to GitHub Release asset URLs).
- **Decoupled updater domain:** Setting `ZETO_UPDATER_ENDPOINT=https://zetbros.com/releases/latest.json` lets ZetBros migrate away from GitHub Releases or roll back a broken release without shipping a new client binary first.
- **Stable human-friendly URLs:** Users bookmark `https://zetbros.com/download` rather than tracking GitHub tag numbers.

### Recommended `zetbros.com` Routes

| Route | Behavior | Cache-Control |
| --- | --- | --- |
| `GET /download` | OS/arch auto-detecting download page with manual selector for all installers and verification instructions. | `public, max-age=300` |
| `GET /releases/latest.json` | Mirror or `302` redirect to `https://github.com/zetbros/zeto/releases/latest/download/latest.json` (plus fallback handling if GitHub is briefly unreachable). | `public, max-age=60, s-maxage=120` |
| `GET /releases/SHA256SUMS` | `302` redirect (or cached proxy) to `https://github.com/zetbros/zeto/releases/latest/download/SHA256SUMS` (combined from per-target `SHA256SUMS-<artifact_name>.txt` workflow artifacts). | `public, max-age=60` |
| `GET /releases/SHA256SUMS.asc` | `302` redirect (or cached proxy) to `https://github.com/zetbros/zeto/releases/latest/download/SHA256SUMS.asc`. | `public, max-age=60` |
| `GET /releases/zeto-release-key.asc` | Static copy of the ZetBros Linux/checksum GPG **public** key. | `public, max-age=86400` |
| `GET /download/:platform` | Optional clean redirect (e.g., `windows-x64`, `macos-arm64`, `macos-x64`, `linux-appimage`, `linux-deb`, `linux-rpm`) to the latest matching release asset. | `no-store` (or `max-age=60`) |
| `POST /api/crash-reports` | Optional crash report receiver described in `UPDATES-AND-CRASH-REPORTING.md`. | `no-store` |

---

## 2. Mirroring `latest.json`

Two deployment options work cleanly in front of GitHub Releases:

### Option A — HTTP Redirect (Simplest)

Return a `302 Found` redirect from `https://zetbros.com/releases/latest.json` to:

```text
https://github.com/zetbros/zeto/releases/latest/download/latest.json
```

Pros: zero server code, instant updates when a GitHub Release is published.  
Cons: depends directly on GitHub's `latest` redirect; you cannot pin or roll back the served manifest without editing the GitHub Release.

### Option B — Cached Mirror / Edge Proxy (Recommended for Production)

Fetch `https://github.com/zetbros/zeto/releases/latest/download/latest.json` at the edge (e.g., Cloudflare Worker or CDN), validate that the JSON parses and contains `version` + `platforms`, cache for `60–120` seconds, and optionally support an environment flag `ZETO_PINNED_RELEASE_TAG` (e.g., `v0.1.0`) to roll back immediately if a release has a critical issue:

```ts
export default {
  async fetch(req: Request, env: { ZETO_PINNED_RELEASE_TAG?: string }): Promise<Response> {
    const url = new URL(req.url);
    if (url.pathname !== "/releases/latest.json") {
      return new Response("Not Found", { status: 404 });
    }
    const base = env.ZETO_PINNED_RELEASE_TAG
      ? `https://github.com/zetbros/zeto/releases/download/${env.ZETO_PINNED_RELEASE_TAG}`
      : "https://github.com/zetbros/zeto/releases/latest/download";

    const upstream = await fetch(`${base}/latest.json`, {
      cf: { cacheTtl: 60, cacheEverything: true },
      headers: { "User-Agent": "zetbros-updater-mirror" },
    });
    if (!upstream.ok) return new Response("Upstream unavailable", { status: 502 });

    const body = await upstream.text();
    try {
      const parsed = JSON.parse(body);
      if (!parsed.version || !parsed.platforms) {
        return new Response("Malformed upstream manifest", { status: 502 });
      }
    } catch {
      return new Response("Invalid upstream JSON", { status: 502 });
    }

    return new Response(body, {
      status: 200,
      headers: {
        "Content-Type": "application/json; charset=utf-8",
        "Cache-Control": "public, max-age=60, s-maxage=120",
      },
    });
  },
};
```

> **Security invariant:** Even if the mirror is cached or compromised, the Zeto desktop app **never installs** an update unless its Minisign signature matches `ZETO_UPDATER_PUBKEY` (or `plugins.updater.pubkey`). Always keep the manifest served over `https://` because `src-tauri/src/updater.rs` rejects plain `http://` endpoints outside loopback.

If configuring multiple endpoints (comma-separated via `ZETO_UPDATER_ENDPOINT`), put `zetbros.com` first and GitHub Releases second:

```text
ZETO_UPDATER_ENDPOINT=https://zetbros.com/releases/latest.json,https://github.com/zetbros/zeto/releases/latest/download/latest.json
```

---

## 3. OS & Architecture Selector Matrix

The `/download` page should expose **every** installer emitted by `.github/workflows/release.yml` so users can override auto-detection:

| OS / Architecture | Target Triple | Installer Formats | Recommended Default | Notes |
| --- | --- | --- | --- | --- |
| **Windows 10/11 (x64)** | `x86_64-pc-windows-msvc` | NSIS (`.exe`), MSI (`.msi`) | NSIS `.exe` | `installMode: "currentUser"` (no admin prompt required for standard user installs). Offer `.msi` for enterprise deployment. |
| **macOS Apple Silicon (M-series)** | `aarch64-apple-darwin` | `.dmg` | `.dmg` | Requires **macOS 12.0+** (`minimumSystemVersion: "12.0"`). Updater uses `.app.tar.gz` internally. |
| **macOS Intel (x64)** | `x86_64-apple-darwin` | `.dmg` | `.dmg` | Requires **macOS 12.0+**. Updater uses `.app.tar.gz` internally. |
| **Linux (x64)** | `x86_64-unknown-linux-gnu` | `.AppImage`, `.deb`, `.rpm` | `.AppImage` (portable) or `.deb` (Debian/Ubuntu) | Uses WebKitGTK 4.1. Provide `.rpm` for Fedora/RHEL-family distros. |

### Lightweight Client-Side OS/Arch Detection

Auto-highlight the best download button using `navigator.userAgentData` when available, falling back to `navigator.userAgent`, and always displaying the full platform selector grid below it:

```ts
type PlatformKey =
  | "windows-x64"
  | "macos-arm64"
  | "macos-x64"
  | "linux-x64";

export async function detectPlatform(): Promise<PlatformKey | null> {
  const ua = navigator.userAgent.toLowerCase();
  const nav = navigator as Navigator & {
    userAgentData?: {
      platform?: string;
      getHighEntropyValues?: (hints: string[]) => Promise<{ architecture?: string }>;
    };
  };

  if (ua.includes("windows")) return "windows-x64";
  if (ua.includes("mac os") || ua.includes("macintosh")) {
    try {
      const entropy = await nav.userAgentData?.getHighEntropyValues?.(["architecture"]);
      if (entropy?.architecture === "arm") return "macos-arm64";
      if (entropy?.architecture === "x86") return "macos-x64";
    } catch {
      // Fall through to neutral Apple Silicon preference with visible Intel link.
    }
    return "macos-arm64";
  }
  if (ua.includes("linux") && !ua.includes("android")) return "linux-x64";
  return null;
}
```

> **Note:** On macOS Safari/Firefox, `userAgentData` is often unavailable and cannot reliably distinguish Apple Silicon from Intel in JavaScript. Always show both **Apple Silicon** and **Intel** buttons clearly side-by-side.

---

## 4. End-User Checksum & Signature Verification Instructions

`.github/workflows/release.yml` emits per-target `SHA256SUMS-<artifact_name>.txt` checksum files (and per-package `.asc` detached signatures for Linux `.AppImage`/`.deb`/`.rpm` when `GPG_PRIVATE_KEY` is configured). When publishing a release, concatenate those into a single `SHA256SUMS` (plus optional `SHA256SUMS.asc`), attach them to the GitHub Release, and link `SHA256SUMS`, `SHA256SUMS.asc`, and `zeto-release-key.asc` directly beneath the download buttons with copyable verification commands.

### Windows (PowerShell)

```powershell
Get-FileHash ".\Zeto_0.1.0_x64-setup.exe" -Algorithm SHA256
# Compare the printed Hash (case-insensitive) against the matching line in SHA256SUMS.
```

### macOS (Terminal)

```bash
shasum -a 256 "./Zeto_0.1.0_aarch64.dmg"
# Compare the printed hex digest against the matching line in SHA256SUMS.
```

### Linux (Terminal — SHA-256 + GPG)

```bash
# 1. Verify file integrity against SHA256SUMS
sha256sum -c SHA256SUMS --ignore-missing

# 2. (Optional) Verify SHA256SUMS signature with ZetBros's release public key
curl -fsSLO https://github.com/ZETBROS/zeto/releases/latest/download/zeto-release-key.asc
gpg --import zeto-release-key.asc
gpg --verify SHA256SUMS.asc SHA256SUMS
```

For portable `.AppImage` launches, remind users to mark the file executable:

```bash
chmod +x ./Zeto_0.1.0_amd64.AppImage
./Zeto_0.1.0_amd64.AppImage
```

---

## 5. Gatekeeper & SmartScreen Notes (Unsigned, and If Signed Later)

Include a short, honest troubleshooting callout on `/download` reflecting the current release signing state (see `SIGNING-AND-RELEASES.md`).

### Windows — Microsoft Defender SmartScreen

| Release State | User Experience |
| --- | --- |
| **Before Azure Artifact Signing** | SmartScreen may display *"Windows protected your PC — Unknown publisher"*. Users must click **More info → Run anyway** after verifying the `SHA256SUMS` digest. Smart App Control, where it is on, may block the app with no such choice. |
| **After Azure Artifact Signing** | Publisher identity displays as **ZetBros** (backed by FIPS 140-3 cloud HSM Public Trust cert). Reputation warnings clear rapidly as installs accumulate across versions (note that brand-new certificate profiles can briefly show a low-reputation prompt until download volume builds). |

### macOS — Gatekeeper & Notarization

| Release State | User Experience |
| --- | --- |
| **Before Developer ID Signing & Notarization** | macOS may block launch with *"Zeto cannot be opened because the developer cannot be verified"* or *"is damaged"*. Users should confirm the `SHA256SUMS` hash first, then either use **System Settings → Privacy & Security → Open Anyway** or remove quarantine manually (`xattr -dr com.apple.quarantine /Applications/Zeto.app`). |
| **After Developer ID Signing & `notarytool` Stapling** | Gatekeeper verifies the stapled notarization ticket automatically and Zeto opens cleanly with only the standard first-launch downloaded-app confirmation. |

### Linux

- No OS-enforced SmartScreen or Gatekeeper prompt. Recommend verifying `SHA256SUMS` / `SHA256SUMS.asc`. On minimal distros lacking `libwebkit2gtk-4.1`, list the package install hint (e.g., `sudo apt install libwebkit2gtk-4.1-0` on Debian/Ubuntu) if `.AppImage` fails to launch.

---

## 6. Post-Release Website Checklist

After publishing a GitHub Release tag (e.g., `v0.1.0`):

1. Confirm `https://zetbros.com/releases/latest.json` returns HTTP `200`, valid JSON, and the new `"version"`.
2. Confirm every URL inside `latest.json` resolves over HTTPS to a downloadable asset with no `404`s.
3. Click each OS/arch button on `https://zetbros.com/download` (Windows `.exe`/`.msi`, macOS Apple Silicon/Intel `.dmg`, Linux `.AppImage`/`.deb`/`.rpm`).
4. Confirm `SHA256SUMS` and `SHA256SUMS.asc` match the live downloaded files.
5. If Windows Artifact Signing or Apple notarization is ever added to `.github/workflows/release.yml`, update the Gatekeeper/SmartScreen copy on `/download`.
