# Zeto Installer Wrappers

[`install.ps1`](../../install.ps1) and [`install.sh`](../../install.sh) live at the root of the repository, and the one-line commands below fetch them from `main`. Both download from its [GitHub releases](https://github.com/ZETBROS/zeto/releases). A change merged to `main` reaches users at once.

The `zetbros.com/install.ps1` and `zetbros.com/install.sh` routes are not live. Do not document them until they return the script itself (check the response body, not only the status code).

The terminal command is the recommended way to install.

## Windows (x64 PowerShell)

```powershell
irm https://raw.githubusercontent.com/ZETBROS/zeto/main/install.ps1 | iex
```

It verifies the download, runs the installer silently (`/S`), confirms through the registry entry the installer writes that the expected version is installed, and opens Zeto. Works in Windows PowerShell 5.1 and PowerShell 7.

From an administrator PowerShell, Zeto is installed but not opened, so that it and its agent tools do not inherit administrator rights; open it from the Start menu.

| Flag | Effect |
| --- | --- |
| `-Version v0.1.3` | Install that release instead of the latest |
| `-Interactive` | Open the normal installer window instead of installing silently |
| `-Silent` | Install silently and do not open Zeto afterwards |
| `-DryRun` | Say what would be downloaded, then stop |
| `-AllowUnsigned` | Accept an unsigned build although a publisher is pinned |

Flags need the script-block form:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/ZETBROS/zeto/main/install.ps1))) -Interactive
```

**Updating, and Zeto already running.** The same command updates an existing install. The silent installer force-closes a running Zeto without asking, so the script checks first and stops, changing nothing, until you quit Zeto. With `-Interactive` the installer window itself asks before closing it.

## macOS (Apple Silicon & Intel) and Linux (x64)

```bash
curl -fsSL https://raw.githubusercontent.com/ZETBROS/zeto/main/install.sh | sh
```

No macOS or Linux releases are published yet. With flags (`--version v0.1.3`, `--format deb|rpm|appimage`, `--app-dir <dir>` (macOS), `--dry-run`, `--allow-unsigned`):

```bash
curl -fsSL https://raw.githubusercontent.com/ZETBROS/zeto/main/install.sh | sh -s -- --dry-run
```

## What is verified before anything is installed

Verification fails closed: on any failure the script stops with an error and deletes the download.

1. **Checksum (always).** `SHA256SUMS` from the release must be downloadable and hold exactly one well-formed entry for the file, and the digest must match. Linux and macOS also need `sha256sum` or `shasum`.
2. **Signature.** A signature that is present but broken or untrusted is refused in every mode: any Authenticode status other than `Valid` or `NotSigned`, a failed `codesign` check on a signed macOS app, or a `SHA256SUMS.asc` that does not verify. What else is required depends on whether the maintainer has set a pin:

| Platform | Required once the pin is set | Pin to set in the script |
| --- | --- | --- |
| Windows | Authenticode signature is `Valid` and from the expected publisher | `$ExpectedPublisher` in `install.ps1`: the certificate's exact `Subject` |
| Linux | `SHA256SUMS.asc` is a good GPG signature from the expected key (needs `gpg`) | `ZETO_GPG_FINGERPRINT` in `install.sh` |
| macOS | `Zeto.app` passes `codesign` and Gatekeeper (`spctl`) and is signed by the expected team | `ZETO_APPLE_TEAM_ID` in `install.sh` |

**The pins are empty, because releases are not code signed.** With an empty pin the script installs once the checksum matches and prints one line saying that only the checksum was verified; a signature it cannot tie to a publisher is never reported as verified. The checksum comes from the same release as the download, so it catches a corrupted or altered download but does not prove who built the file.

With a pin set, the platform's signature is required. `-AllowUnsigned` / `--allow-unsigned` is the explicit override for an unsigned build, with a warning; it never skips the checksum, and a different publisher than the pin is still refused. To read the values from a signed build:

```powershell
(Get-AuthenticodeSignature .\Zeto_x64-setup.exe).SignerCertificate.Subject
```

```bash
gpg --list-secret-keys --with-colons | awk -F: '$1 == "fpr" { print $10; exit }'   # on the signing machine
codesign -dv --verbose=4 Zeto.app 2>&1 | grep TeamIdentifier
```

On macOS the new app is copied next to the old one, verified, then swapped in. If the copy or swap fails or is interrupted, the previous app is kept or restored.

## Downloading from GitHub instead

Installers are on the [releases page](https://github.com/ZETBROS/zeto/releases/latest). Because they are not code signed, a browser download may show *"Windows protected your PC"* (**More info → Run anyway**), and Smart App Control may block unsigned apps without that choice. Compare `Get-FileHash <file> -Algorithm SHA256` with the file's line in `SHA256SUMS` before running it.

## Tests

The tests run offline with mocks and install nothing:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File packaging/installers/tests/test-install.ps1
```

```bash
sh packaging/installers/tests/test-install.sh
```
