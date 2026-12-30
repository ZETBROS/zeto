# Zeto Releases

Official desktop installers, lightweight wrapper scripts, and signed auto-update manifests for **Zeto** by ZetBros.

> This repository hosts **release binaries, install scripts, and update metadata only** (no application source code).

## Quick Install

**Windows (x64 PowerShell):**
```powershell
irm https://raw.githubusercontent.com/ZETBROS/zeto/main/install.ps1 | iex
```

**macOS (Apple Silicon & Intel) and Linux (x64):**
```bash
curl -fsSL https://raw.githubusercontent.com/ZETBROS/zeto/main/install.sh | sh
```

## Direct Downloads

See the [Releases](https://github.com/ZETBROS/zeto/releases/latest) page:

- **Windows (x64):** `Zeto_<version>_x64-setup.exe`
- **macOS (Apple Silicon / arm64):** `Zeto_<version>_aarch64.dmg`
- **macOS (Intel / x64):** `Zeto_<version>_x64.dmg`
- **Linux (x64):** `.AppImage`, `.deb`, `.rpm`

## Verify Downloads

```bash
sha256sum -c SHA256SUMS --ignore-missing
```

## License

Licensed under the [MIT License](LICENSE). Third-party credentials, signing keys, and hosted service endpoints are excluded.