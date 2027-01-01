# GIMP 3.x Python 3 (GObject Introspection) Reference

Load this file only when writing plugins or headless batch scripts for GIMP 3.x.

## Breaking Changes From GIMP 2.10 (`gimpfu` -> GIMP 3 GI)

1. **Python 3 + `gi.repository` Only**:
   - GIMP 3 dropped Python 2 and the old `from gimpfu import *` module completely.
   - Import via `import gi; gi.require_version('Gimp', '3.0'); from gi.repository import Gimp, Gegl, Gio, GLib`.
2. **Plugin Subdirectory Layout**:
   - Each GIMP 3 plugin MUST live inside its own subdirectory matching the executable script stem: `plug-ins/my-plugin/my-plugin.py` (with executable bit set on POSIX).
3. **Multi-Layer Drawables & Procedure Config**:
   - GIMP 3 supports multi-layer selections; `Gimp.ImageProcedure` callbacks receive `drawables` (a list), not a single `drawable`.
   - File paths use `Gio.File.new_for_path(...)` instead of raw string paths in `Gimp.file_load` / `Gimp.file_save`.
4. **Color Space Boundary**:
   - GIMP edits internally in RGB (with CMYK soft-proofing/export profiles). For commercial CMYK print masters requiring native spot colors, bleed, and PDF/X preflight, use Scribus, Affinity, or Adobe InDesign/Illustrator.

## Verification Checklist

- [ ] Installed GIMP version confirmed (`gimp --version` >= 3.0).
- [ ] Script uses `gi.repository.Gimp` (zero legacy `gimpfu` imports) and `Gio.File` paths.
- [ ] Tested on copies of `.xcf`/`.png` inputs via headless `--batch-interpreter=python-fu-eval` or plugin menu with zero console tracebacks.
