# Affinity Suite & Krita Workflow Reference

Load this file only when building print/vector/raster workflows in Affinity or digital painting/scripting workflows in Krita.

## Affinity Suite (Designer / Photo / Publisher)

1. **Print Preflight Settings**:
   - Create print documents natively in `CMYK/8` with the printer's requested ICC profile (e.g., FOGRA39 / US Web Coated SWOP v2) at `300 DPI` with explicit bleed (typically `3 mm` or `0.125 in`).
   - Export print deliveries as `PDF/X-4` (or `PDF/X-1a` if the press requires flattened transparency) with crop/bleed marks enabled and fonts embedded or converted to curves.
2. **Interchange Limits**:
   - Affinity imports/exports `.psd`, `.svg`, and `.pdf`, but complex Photoshop smart filters and editable text effects may rasterize or shift—always inspect exported previews and keep the native `.afdesign`/`.afphoto`/`.afpub` master file.
   - Affinity does not expose a full headless CLI renderer; use interactive export presets or OS-level automation only with explicit user confirmation.

## Krita (Digital Painting & Python Scripting)

1. **Python 3 `krita` API**:
   - Krita scripts run inside Krita's embedded Python 3 environment via `from krita import Krita, Document, Node`.
   - Use `doc.setBatchmode(True)` before headless/batch saves so export dialogs do not block execution.
   - Confirm `doc.refreshProjection()` and `doc.waitForDone()` before reading pixel data or exporting layers.
2. **Color & Pixel Art**:
   - Krita supports CMYK color spaces and ICC profiles natively via LittleCMS; verify soft-proofing and `300 DPI` before print exports.
   - For pixel art, disable anti-aliasing on brushes/selections and scale exports strictly by integer multiples using Nearest Neighbor filtering.

## Verification Checklist

- [ ] Native master (`.af*` or `.kra`) kept separate from delivery exports.
- [ ] Print exports verified for CMYK ICC profile, `300 DPI`, and bleed; pixel-art exports verified for crisp integer nearest-neighbor scaling.
