---
name: vector-raster-studio
description: >-
  Creates and automates 2D illustrations, SVGs, icons, pixel art, CMYK print layouts, and Photoshop UXP, GIMP 3, Inkscape, Affinity, or Krita workflows.
  Use when crafting vector/SVG graphics, sprites, print-ready art with bleed/300 DPI, or scripting raster/vector creative tools.
  Do NOT use when designing interactive app UX flows, token systems, or Figma handoffs (interface-systems-ux), or authoring 3D meshes in Blender (blender-scene-craft).
license: Apache-2.0
metadata:
  layer: "3d-and-2d-art"
  version: "1.0.0"
  owner: "zeto-core"
---

# 2D Art, Vector/SVG, Print, and Raster Automation

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** ship a hand-coded SVG without an explicit `viewBox`, verified element coordinates inside bounds, and visual inspection of a rasterized render (because sequential coordinate generation clips and overlaps shapes); **instead** validate bounds and inspect a browser/Inkscape PNG render.
2. **Never** export 72 DPI RGB files without bleed for commercial print or promise native CMYK press masters from GIMP (because GIMP operates internally in RGB with soft-proofing only and presses reject RGB/no-bleed PDFs); **instead** set 300 DPI, explicit bleed/trim marks, and CMYK ICC profiles in Illustrator, Affinity, InDesign, or Scribus.
3. **Never** emit legacy GIMP 2.10 `gimpfu` (Python 2) plugins or deprecated Inkscape `--verb` CLI flags (because GIMP 3.x moved to GI/Python 3 and Inkscape 1.1+ replaced verbs with `--actions`); **instead** load the matching 1-level reference playbook below.
4. **Never** mutate Photoshop UXP document state outside `core.executeAsModal` or skip manifest permission checks (because unmodalized UXP edits fail silently or throw runtime errors); **instead** wrap edits in `core.executeAsModal` and lint with `uxp-eslint`.
5. **Never** mix pixel grid resolutions ("mixels") or upscale pixel art with bilinear anti-aliasing (because inconsistent grids and smoothing destroy sprite crispness); **instead** lock one integer pixel grid and export with nearest-neighbor integer scaling (`2x`, `4x`).
6. **Never** run batch raster/vector scripts directly on master originals or promise lossless PSD smart-object round-trips in GIMP (because batch errors destroy masters and smart objects/effects partially drop across `.psd` <-> `.xcf`); **instead** process copies only and preserve native master files separately from delivery exports.

## Routing Boundaries

- **Use when**: 2D illustrations, SVG icons/diagrams, pixel art/sprites, print layouts (posters/packaging/CMYK bleed), color palettes, and scripting Photoshop, Illustrator, GIMP 3, Inkscape, Affinity, or Krita.
- **Do NOT use when**: Interactive web/mobile UX flows, `DESIGN.md` tokens, or Figma handoffs (`interface-systems-ux`), or 3D authoring (`blender-scene-craft`).

## Workflow

1. **Lock Medium & Specs**: Confirm target medium (Web/UI, Game Sprite, or Commercial Print), canvas pixels/mm, DPI, color space (sRGB vs. CMYK), and installed tool version.
2. **Load Tool Reference (If Scripting)**: Read ONLY the matching 1-level playbook in `references/` below.
3. **Build Non-Destructively**: Organize layers/palettes cleanly and execute any batch scripts strictly against working copies.
4. **Export Target Formats**: Export clean WebP/PNG/SVG for digital or PDF/X with bleed, ICC profile, and outlined/embedded fonts for print.
5. **Inspect Visually & Check Metadata**: Inspect rendered output at 100% and zoomed detail and confirm dimensions/DPI/color space via `identify`/`exiftool`.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Rasterized render of final artwork/SVG visually inspected with zero clipping, overlap, or bilinear pixel-art blur.
- [ ] Dimensions, DPI, color space (sRGB vs. CMYK), and bleed metadata confirmed against delivery specs.
- [ ] Native master file preserved untouched outside delivery exports.

## On-Demand Resources (1-Level Flat — Load Only When Triggered)

- If scripting Adobe Photoshop UXP plugins or `batchPlay`: read `references/photoshop-uxp.md`.
- If writing GIMP 3.x Python 3 / GObject Introspection plugins: read `references/gimp3-pythonfu.md`.
- If automating Inkscape CLI exports or SVG transforms: read `references/inkscape-cli.md`.
- If working with Affinity Suite or Krita workflows/scripting: read `references/affinity-krita.md`.

## Tool Coverage

- **Free**: Inkscape 1.3/1.4+, GIMP 3.x, Krita, Affinity, Photopea, Piskel, Scribus, ImageMagick, Pillow.
- **Commercial**: Adobe Photoshop/Illustrator/InDesign, Aseprite, Procreate, Clip Studio Paint, Canva Pro.
