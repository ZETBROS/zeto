# Inkscape CLI (`--actions`) Reference

Load this file only when automating SVG conversion, rasterization, path simplification, or batch exports via Inkscape CLI (1.2–1.4+).

## Modern CLI Syntax (No `--verb`)

1. **Never Use `--verb`**: Inkscape removed `--verb` in 1.2+. Use `--actions="..."` and direct export flags instead.
2. **Common Deterministic Commands**:
   - Rasterize SVG at exact DPI/size:
     `inkscape input.svg --export-type=png --export-dpi=300 --export-filename=out.png`
   - Export print PDF with text converted to paths (avoids missing font shifts at press):
     `inkscape input.svg --export-type=pdf --export-text-to-path --export-filename=out.pdf`
   - Fit page to drawing and save plain SVG via actions:
     `inkscape input.svg --actions="select-all;fit-canvas-to-selection;export-plain-svg;export-filename:clean.svg;export-do"`
   - Batch multiple files without restarting Inkscape each time: pipe action lines into `inkscape --shell`.
3. **Probe Available Actions**: Run `inkscape --action-list` when unsure of an exact action name for the installed version.

## Verification Checklist

- [ ] `inkscape --version` confirmed (`>=1.2`) and zero deprecated `--verb` flags used.
- [ ] Output file exists, is non-empty, and exported PNG/PDF visually verified for clipping and font rendering.
- [ ] Original source `.svg` preserved intact; exports written to a separate filename/folder.
