# LibreOffice Headless (`soffice`) Operations Reference

Load this file only when invoking LibreOffice headless conversions, PDF exports, or batch Office rendering.

## Cross-Platform Binary Probe

- **Linux/macOS**: Check `which soffice` or `/Applications/LibreOffice.app/Contents/MacOS/soffice`.
- **Windows PowerShell**: Check `Get-Command soffice` or `C:\Program Files\LibreOffice\program\soffice.exe`.
- Never silently skip conversion if `soffice` is absent; report the missing binary and exact install step.

## Avoiding Profile Lock & Hanging Bugs

1. **Always Pass an Isolated User Profile**: Concurrent or repeated headless calls silently exit with no output when another LibreOffice instance holds the default profile lock. Always pass a unique temp profile URI:
   - POSIX: `-env:UserInstallation=file:///tmp/lo-prof-<id>`
   - Windows: `-env:UserInstallation=file:///C:/Temp/lo-prof-<id>` (forward slashes, triple slash after `file:`)
2. **Non-Interactive Flags**: Always pass `--headless --norestore --nolockcheck --nodefault` with an explicit timeout.
3. **Verify Output Artifact**: `soffice` can exit `0` even when conversion fails silently if the target file is locked or malformed. Always assert the expected output file exists, is non-empty, and has a fresh modification timestamp.

## Font Fidelity Warning

- LibreOffice substitutes missing Microsoft proprietary fonts (Calibri, Cambria, Segoe UI) with metric-compatible open fonts (Carlito, Caladea, Liberation Sans), which can subtly shift line wrapping.
- Prefer universally installed fonts (or metric-compatible families) and inspect rendered PNGs via `pdftoppm` before shipping.
