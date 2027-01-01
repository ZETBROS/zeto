# Zeto Code Signing & Release Pipeline

This guide describes how **Zeto** (by ZetBros, bundle identifier `com.zetbros.zeto`, product name `Zeto`) is verified, built, code-signed, notarized, and released across Windows, macOS, and Linux.

---

## Installing and Paid Signing

The recommended way to install Zeto is the terminal command:

```powershell
irm https://raw.githubusercontent.com/ZETBROS/zeto/main/install.ps1 | iex
```

Downloading the installer from GitHub Releases is the second way. Releases are not code signed, so a browser download may show *"Windows protected your PC"* (**More info → Run anyway**), Smart App Control may block unsigned apps, and users should check the file's SHA-256 against `SHA256SUMS`.

**Paid code signing (Sections 3 and 4) is optional.** What a release does need is free:

- the Minisign updater key (Section 2), so that `latest.json` and the in-app updater work; the install scripts read `latest.json`;
- `SHA256SUMS` attached to the release, which the install scripts require.

> `.github/workflows/release.yml` still stops a tag build that lacks the OS signing secrets. Until that check is relaxed, unsigned releases cannot be produced by the workflow as a normal tag build.

---

## 1. Current Repository State

The existing repository configuration already provides cross-platform CI, bundling, updater artifact generation, conditional signing hooks, and per-target checksums:

| File | Current Status |
| --- | --- |
| `.github/workflows/ci.yml` | Runs on `push` (`main`, `develop`) and `pull_request` (`main`) across `ubuntu-22.04`, `macos-latest`, and `windows-latest`. Uses Node.js 24, Rust stable, `npm ci`, `npm run build`, fails if any JS chunk in `dist/assets` exceeds `500 kB`, and runs `cargo test --lib` in `src-tauri`. |
| `.github/workflows/release.yml` | *Build, Sign & Release Zeto (Windows, macOS, Linux)* — runs on `v*` tag pushes and `workflow_dispatch` with `permissions: contents: write`. Repeats the `500 kB` JS chunk check and `cargo test --lib`, conditionally decodes `APPLE_API_KEY_B64` to `$RUNNER_TEMP/AuthKey.p8`, conditionally runs `azure/login@v2` when `AZURE_TENANT_ID` is set, invokes `tauri-apps/tauri-action@v0` with `includeUpdaterJson: true` and `releaseDraft: true` (passing `TAURI_SIGNING_*`, `ZETO_*`, `APPLE_*`, and `AZURE_*` env vars), generates `SHA256SUMS-<artifact_name>.txt` (+ optional Linux `.asc` signatures when `GPG_PRIVATE_KEY` is set), and uploads installers, `.sig`, `.asc`, and checksum files as workflow artifacts. |
| `src-tauri/tauri.conf.json` | Version `0.1.3`, `bundle.active: true`, `bundle.targets: "all"`, `bundle.createUpdaterArtifacts: true`, Windows NSIS `installMode: "currentUser"`, macOS `minimumSystemVersion: "12.0"`. `plugins.updater` holds the ZetBros updater public key and feed; [forks must replace both](../CONTRIBUTING.md#forking). |
| `src-tauri/Cargo.toml` | Crate `zeto` (`zeto_lib`) version `0.1.3`, `[profile.release]` sets `panic = "abort"`, `codegen-units = 1`, `lto = true`, `opt-level = "s"`, `strip = true`. |

> **Maintainer-supplied:** the repository secrets and variables listed below. The workflow already requests `id-token: write`, writes the Azure signing overlay itself, and has a `finalize-release` job that combines the checksums into `SHA256SUMS` (+ `SHA256SUMS.asc` when a GPG key is set).

### Release Target Matrix

| Platform | GitHub Runner | Rust Target Triple | Artifact Name | Produced Installers |
| --- | --- | --- | --- | --- |
| Windows x64 | `windows-latest` | `x86_64-pc-windows-msvc` | `zeto-windows-x64` | NSIS `.exe` (+ `.sig`), MSI `.msi` (+ `.sig`) |
| macOS Apple Silicon | `macos-latest` | `aarch64-apple-darwin` | `zeto-macos-arm64` | `.dmg`, `.app.tar.gz` (+ `.sig`) |
| macOS Intel | `macos-latest` | `x86_64-apple-darwin` | `zeto-macos-x64` | `.dmg`, `.app.tar.gz` (+ `.sig`) |
| Linux x64 | `ubuntu-22.04` | `x86_64-unknown-linux-gnu` | `zeto-linux-x64` | `.AppImage` (+ `.sig`), `.deb`, `.rpm` (+ optional `.asc`) |

Linux bundling in `ci.yml` installs `libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev`, `patchelf`, `libxdo-dev`, `libssl-dev`, and `pkg-config`; `release.yml` additionally installs `rpm` and `gnupg` to emit `.rpm` packages and optional detached `.asc` signatures.

---

## 2. Tauri Updater Signing Keys (Minisign)

Tauri's updater verifies downloaded updates against an embedded Minisign public key. These keys are **separate** from OS code-signing certificates (Windows Azure Artifact Signing and Apple Developer ID).

### Generate the Keypair

Run once on a trusted offline or maintainer workstation:

```bash
npx tauri signer generate -w ~/.tauri/zeto.key
```

This creates:
- `~/.tauri/zeto.key` — **private key** (never commit to Git, store only in a password manager and GitHub Actions Secrets).
- `~/.tauri/zeto.key.pub` — **public key** (safe to embed in release binaries and/or `src-tauri/tauri.conf.json`).

Choose a strong passphrase when prompted; you will store it in `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.

### GitHub Secrets & Variables for Updater Signing

| Name | GitHub Scope | Value |
| --- | --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY` | Secret | Exact contents of `~/.tauri/zeto.key` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Secret | Passphrase protecting `~/.tauri/zeto.key` (omit or leave empty only if unencrypted) |
| `ZETO_UPDATER_PUBKEY` | Variable (or Secret) | Exact contents of `~/.tauri/zeto.key.pub` |
| `ZETO_UPDATER_ENDPOINT` | Variable (optional) | Override feed URL (defaults to `https://github.com/zetbros/zeto/releases/latest/download/latest.json`) |
| `ZETO_CRASH_REPORT_ENDPOINT` | Variable (optional) | Built-in `https://` crash report receiver baked at compile time via `option_env!` |

Because `src-tauri/tauri.conf.json` already sets `"createUpdaterArtifacts": true` and `.github/workflows/release.yml` sets `includeUpdaterJson: true`, populating `TAURI_SIGNING_PRIVATE_KEY` (and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`) causes `tauri-apps/tauri-action@v0` to automatically generate `.sig` files and the `latest.json` update manifest on the GitHub Release.

`.github/workflows/release.yml` already passes `ZETO_UPDATER_PUBKEY` (`vars.ZETO_UPDATER_PUBKEY || secrets.ZETO_UPDATER_PUBKEY`), `ZETO_UPDATER_ENDPOINT` (defaulting to `https://github.com/zetbros/zeto/releases/latest/download/latest.json`), and `ZETO_CRASH_REPORT_ENDPOINT` (`vars.ZETO_CRASH_REPORT_ENDPOINT`) into the build job. Because `src-tauri/src/updater.rs` and `src-tauri/src/crash_report.rs` read these via `option_env!`, release binaries bake them in automatically at compile time (see `UPDATES-AND-CRASH-REPORTING.md` for runtime precedence).

> **Key rotation:** Store a secure offline backup of `~/.tauri/zeto.key`. If you lose it, existing installations cannot accept signed updates and users must manually reinstall a build compiled with a new public key.

---

## 3. Windows Code Signing — Azure Artifact Signing (optional, paid)

Zeto uses **Azure Artifact Signing** (formerly *Azure Trusted Signing*) for Windows Authenticode signing:
- Private keys live in **FIPS 140-3 validated cloud HSMs** and perform digest signing over TLS.
- **No EV USB hardware token** is required, making it natively compatible with ephemeral GitHub Actions `windows-latest` runners via OpenID Connect (OIDC) federated credentials.
- Supports Public Trust code-signing certificates for verified publishers (US/EU/supported regions per Microsoft eligibility requirements) and helps build SmartScreen reputation quickly.

### One-Time Azure Setup

1. Create an **Azure Artifact Signing** account in your Azure subscription (note the region endpoint URL, e.g., `https://eus.codesigning.azure.net`).
2. Complete identity validation for the ZetBros publisher entity.
3. Create a **Public Trust** certificate profile inside the Artifact Signing account.
4. Create a Microsoft Entra ID (Azure AD) App Registration / Service Principal and configure a **GitHub Actions OIDC federated credential** scoped to your repository (e.g., `repo:zetbros/zeto:ref:refs/tags/v*` and/or your release GitHub Environment).
5. Assign the **Artifact Signing Certificate Profile Signer** RBAC role on the certificate profile to the App Registration.

### Required GitHub Secrets & Variables (Windows)

| Name | GitHub Scope | Purpose |
| --- | --- | --- |
| `AZURE_CLIENT_ID` | Secret | Entra ID Application (client) ID for OIDC login |
| `AZURE_TENANT_ID` | Secret | Entra ID Directory (tenant) ID |
| `AZURE_SUBSCRIPTION_ID` | Secret | Azure Subscription ID hosting the Artifact Signing account |
| `AZURE_SIGNING_ENDPOINT` | Variable | Regional Artifact Signing URI (e.g., `https://eus.codesigning.azure.net`) |
| `AZURE_SIGNING_ACCOUNT_NAME` | Variable | Name of the Azure Artifact Signing account |
| `AZURE_CERT_PROFILE_NAME` | Variable | Name of the Public Trust certificate profile |

### GitHub Actions Wiring (Windows)

`.github/workflows/release.yml` already includes the conditional `azure/login@v2` step (gated on `secrets.AZURE_TENANT_ID != ''`) and forwards `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT_NAME`, and `AZURE_CERT_PROFILE_NAME` into the `tauri-apps/tauri-action@v0` build environment.

To activate live OIDC signing on Windows:

1. **Add `id-token: write` to `permissions:`** in `.github/workflows/release.yml` so GitHub Actions can mint OIDC tokens for `azure/login@v2`:

```yaml
permissions:
  contents: write
  id-token: write
```

2. **Sign *before* Minisign `.sig` generation via `bundle.windows.signCommand`:** Pass a Tauri config overlay JSON file via `--config` (e.g., `src-tauri/tauri.windows-signing.conf.json`) calling `trusted-signing-cli` (installed earlier on the runner) so Authenticode signing finishes on the `.exe` / `.msi` installers **before** Tauri computes updater `.sig` files:

```json
{
  "bundle": {
    "windows": {
      "signCommand": {
        "cmd": "trusted-signing-cli",
        "args": [
          "-e", "%AZURE_SIGNING_ENDPOINT%",
          "-a", "%AZURE_SIGNING_ACCOUNT_NAME%",
          "-c", "%AZURE_CERT_PROFILE_NAME%",
          "-d", "Zeto by ZetBros",
          "-du", "https://zetbros.com",
          "-t", "http://timestamp.acs.microsoft.com",
          "%1"
        ]
      }
    }
  }
}
```

Then append `--config src-tauri/tauri.windows-signing.conf.json` to the Windows matrix entry's `args` (or conditionally inside the workflow when `HAS_AZURE_SIGNING == 'true'`).

> **Important ordering for updater signatures:** Always use `bundle.windows.signCommand` (pre-`.sig` signing). Post-hoc signing with `azure/artifact-signing-action@v1` after `tauri-action` changes the installer hash and invalidates any previously computed Minisign `.sig` file and `latest.json` entry.

*(Ensure the `trusted-signing-cli` binary is installed on `windows-latest` before the build step, e.g., via `cargo install trusted-signing-cli` or a prebuilt release binary.)*

Verify a signed Windows binary locally with:

```powershell
signtool verify /pa /v ".\Zeto_0.1.0_x64-setup.exe"
```

---

## 4. macOS Code Signing & Notarization — Apple Developer Program (optional, paid)

macOS enforces Gatekeeper and notarization checks on downloaded `.dmg` and `.app` bundles.

### One-Time Apple Setup

1. Enroll in the **Apple Developer Program** (**\$99/year**) under the ZetBros organization or legal entity.
2. Create a **Developer ID Application** certificate in the Apple Developer portal, install it in Keychain, and export it (with its private key) as a password-protected `.p12` file.
3. Base64-encode the `.p12` file:
   ```bash
   base64 -i DeveloperID.p12 | tr -d '\n'
   ```
4. In **App Store Connect → Users and Access → Integrations → Keys**, generate an App Store Connect API key (`.p8` file) for `xcrun notarytool`. Record the **Key ID**, **Issuer ID**, and base64-encode the `.p8` file:
   ```bash
   base64 -i AuthKey_XXXXXXXXXX.p8 | tr -d '\n'
   ```

### Required GitHub Secrets (macOS)

| Name | GitHub Scope | Purpose |
| --- | --- | --- |
| `APPLE_CERTIFICATE` | Secret | Base64-encoded Developer ID Application `.p12` certificate |
| `APPLE_CERTIFICATE_PASSWORD` | Secret | Password used when exporting the `.p12` file |
| `APPLE_SIGNING_IDENTITY` | Secret | Exact certificate identity string (e.g., `Developer ID Application: ZetBros (TEAMID1234)`) |
| `APPLE_API_KEY` | Secret | App Store Connect API Key ID (for `xcrun notarytool`) |
| `APPLE_API_ISSUER` | Secret | App Store Connect Issuer UUID |
| `APPLE_API_KEY_B64` | Secret | Base64-encoded contents of the `.p8` private key file |

### GitHub Actions Wiring (macOS)

`.github/workflows/release.yml` already wires macOS Developer ID signing and notarization:

1. **Decode `APPLE_API_KEY_B64`** to `$RUNNER_TEMP/AuthKey.p8` and export `APPLE_API_KEY_PATH` into `$GITHUB_ENV` (step *Prepare macOS App Store Connect API key (if configured)*):

```yaml
- name: Prepare macOS App Store Connect API key (if configured)
  if: matrix.platform == 'macos-latest' && env.APPLE_API_KEY_B64 != ''
  env:
    APPLE_API_KEY_B64: ${{ secrets.APPLE_API_KEY_B64 }}
  shell: bash
  run: |
    KEY_PATH="$RUNNER_TEMP/AuthKey.p8"
    echo "$APPLE_API_KEY_B64" | base64 --decode > "$KEY_PATH"
    echo "APPLE_API_KEY_PATH=$KEY_PATH" >> "$GITHUB_ENV"
```

2. **Pass signing and notarization secrets** to `tauri-apps/tauri-action@v0` (`APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_API_KEY`, `APPLE_API_ISSUER`, plus `APPLE_API_KEY_PATH` from `$GITHUB_ENV`).

> **Workflow hardening tips:** When enabling live Apple credentials, move the `APPLE_API_KEY_B64` check to a non-secret flag (or job `env:`) so GitHub evaluates `if:` reliably, add `chmod 600 "$KEY_PATH"` after decoding, and append an `if: always()` cleanup step to remove `$RUNNER_TEMP/AuthKey.p8` once bundling finishes.

### Manual Notarization & Verification Commands

If notarizing a `.dmg` outside `tauri-action`:

```bash
xcrun notarytool submit "./Zeto_0.1.0_aarch64.dmg" \
  --key "$RUNNER_TEMP/AuthKey.p8" \
  --key-id "$APPLE_API_KEY" \
  --issuer "$APPLE_API_ISSUER" \
  --wait

xcrun stapler staple "./Zeto_0.1.0_aarch64.dmg"
xcrun stapler validate "./Zeto_0.1.0_aarch64.dmg"
spctl --assess --type open --context context:primary-signature -vv "./Zeto_0.1.0_aarch64.dmg"
```

Repeat verification for both `aarch64-apple-darwin` (Apple Silicon) and `x86_64-apple-darwin` (Intel) outputs.

---

## 5. Linux Signing, Checksums & Optional Store Distribution

Linux has **no OS-enforced desktop signing gate** analogous to Gatekeeper or SmartScreen. Distribution trust relies on:

1. **SHA-256 checksums (`SHA256SUMS`)** across **all** platform release assets.
2. **GPG detached ASCII-armored signatures (`.asc`)** over `SHA256SUMS` (and optionally each `.AppImage`, `.deb`, and `.rpm`).
3. **Tauri Minisign `.sig` files** for in-app auto-updates (generated via Section 2).

### Generating Checksums & Detached GPG Signatures

`.github/workflows/release.yml` already runs *Generate SHA256SUMS and optional Linux GPG signatures* on every matrix leg:
- Writes a per-target checksum file `SHA256SUMS-<artifact_name>.txt` covering `*.exe`, `*.msi`, `*.dmg`, `*.AppImage`, `*.deb`, `*.rpm`, `*.tar.gz`, and `*.sig` (using `sha256sum`, or `shasum -a 256` on macOS).
- On `ubuntu-22.04`, when `secrets.GPG_PRIVATE_KEY` is non-empty, imports the key and emits detached ASCII-armored `.asc` signatures for `*.AppImage`, `*.deb`, and `*.rpm` using `secrets.GPG_PASSPHRASE` (`--pinentry-mode loopback --passphrase-fd 0 --armor --detach-sign`).
- Uploads all installers, `.sig`, `.asc`, and `SHA256SUMS-<artifact_name>.txt` files via `actions/upload-artifact@v4`.

| Secret | Scope | Purpose |
| --- | --- | --- |
| `GPG_PRIVATE_KEY` | Secret (optional) | ASCII-armored GPG private key for Linux package `.asc` signatures |
| `GPG_PASSPHRASE` | Secret (optional) | Passphrase unlocking `GPG_PRIVATE_KEY` |

To publish a single release-level `SHA256SUMS` (and signed `SHA256SUMS.asc`) directly on the GitHub Release, download the four `SHA256SUMS-*.txt` workflow artifacts and concatenate/sign them before publishing:

```bash
cat SHA256SUMS-zeto-*.txt | sort -k2 > SHA256SUMS

gpg --batch --yes --armor --detach-sign \
  --output SHA256SUMS.asc \
  SHA256SUMS
```

Attach `SHA256SUMS`, `SHA256SUMS.asc` and the public key `zeto-release-key.asc` to every GitHub Release (the `finalize-release` job does this). Users fetch them from `https://github.com/ZETBROS/zeto/releases/latest/download/`. Never commit the private GPG key.

### Installer pins and release verification

The install scripts always require a matching SHA-256 and refuse a broken signature. While their signing pins are empty, that checksum is all they enforce, and they say so. If signing identities are set up later, set `$ExpectedPublisher` in [`install.ps1`](../install.ps1) and `ZETO_GPG_FINGERPRINT` / `ZETO_APPLE_TEAM_ID` in [`install.sh`](../install.sh) so that a valid signature from that identity becomes required. The one-line commands read both files from `main`, so the change applies once it is merged there. See the [installer guide](../packaging/installers/README.md).

The release workflow also builds the standalone CLI (`zeto-cli-windows-x64.exe`), signs and verifies it with the other Windows artifacts, and verifies every updater `.sig` against its artifact with the public key in `tauri.conf.json` (`packaging/release/verify-updater-signatures.mjs`) before checksums are signed.

### Optional Linux Store Channels

- **Flathub (Flatpak):** Package Zeto using the `org.gnome.Platform` / WebKitGTK 4.1 runtime, submit a manifest to Flathub, and update the manifest source URL + SHA-256 per release tag. Note: disable or gate the in-app self-updater inside Flatpak builds because Flatpak manages updates centrally.
- **Snap Store:** Optional alternative for Ubuntu-focused users. Requires confinement tuning for local HTTP loopback, filesystem access, and secret-service (`libsecret`) integration (`secret-tool` is used by `src-tauri/src/credentials.rs` on Linux).

---

## 6. Release Tag Workflow

1. **Verify CI is green** on `main` (`.github/workflows/ci.yml` passes across Linux, macOS, and Windows, including the `500 kB` chunk check and `cargo test --lib`).
2. **Bump the version** consistently in:
   - `src-tauri/tauri.conf.json` (`"version"`)
   - `src-tauri/Cargo.toml` (`[package] version`)
   - Frontend `package.json` (`"version"`)
3. **Commit the version bump** and merge/push to `main`.
4. **Create and push the release tag:**
   ```bash
   git tag v0.1.3 && git push origin v0.1.3
   ```
5. **Monitor `.github/workflows/release.yml`:**
   - Confirms the `500 kB` JS chunk check, `cargo test --lib`, and all 4 matrix jobs (`zeto-windows-x64`, `zeto-macos-arm64`, `zeto-macos-x64`, `zeto-linux-x64`) succeed.
   - Confirms installers, `.sig` files, `latest.json` (`includeUpdaterJson: true`), and per-target `SHA256SUMS-<artifact_name>.txt` (+ optional Linux `.asc` signatures) are emitted.
6. **Combine & attach `SHA256SUMS` (and `SHA256SUMS.asc`)** from the 4 `SHA256SUMS-*.txt` workflow artifacts onto the draft GitHub Release (until automated in a finalization job).
7. **Smoke-test installers** on clean Windows, macOS, and Linux machines (verify signatures, launch, credential vault, and update check against the previous version if applicable).
8. **Publish the draft GitHub Release** (uncheck draft; leave `prerelease: false` for stable releases so `releases/latest/download/latest.json` advances).
9. **Verify the documented install commands** against the GitHub release and raw script URLs. The `zetbros.com` routes in `WEBSITE-DISTRIBUTION.md` are planned and not live.

> **Re-running a tag build:** You can manually trigger `workflow_dispatch` on `.github/workflows/release.yml` to test bundling without pushing a tag. Avoid moving an already-published `v*` tag once users have downloaded it, because cached checksums and `latest.json` signatures will diverge.

---

## 7. Security Checklist

- [ ] `~/.tauri/zeto.key` is never committed to Git and has an offline encrypted backup.
- [ ] `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` are stored as GitHub Actions Secrets.
- [ ] Azure OIDC uses short-lived federated tokens scoped to release refs/environments (no static Azure client secrets).
- [ ] Apple `.p12` and `.p8` files are decoded only into `$RUNNER_TEMP` and deleted in an `if: always()` step.
- [ ] Draft releases are smoke-tested before publishing to `releases/latest`.
- [ ] `SHA256SUMS` and `SHA256SUMS.asc` match the exact final signed artifacts attached to the release.
