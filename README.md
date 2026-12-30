# Zeto Releases

Official desktop installers and signed auto-update manifests for **Zeto** by ZetBros.

> This repository hosts **release binaries and update metadata only** (no source code).

## Downloads

Download the latest release from the [Releases](https://github.com/ZETBROS/zeto/releases/latest) page:

- **Windows (x64):** `Zeto_<version>_x64-setup.exe`
- **macOS (Apple Silicon / arm64):** `Zeto_<version>_aarch64.dmg` *(coming via CI runner)*
- **macOS (Intel / x64):** `Zeto_<version>_x64.dmg` *(coming via CI runner)*
- **Linux (x64):** `.AppImage`, `.deb`, `.rpm` *(coming via CI runner)*

## Verify Downloads

Each release includes a flat `SHA256SUMS` file (and `.sig` Minisign signatures used by Zeto's built-in auto-updater).

```bash
sha256sum -c SHA256SUMS --ignore-missing
```

## License

Licensed under the [MIT License](LICENSE). Third-party credentials, signing keys, and hosted service endpoints are excluded.