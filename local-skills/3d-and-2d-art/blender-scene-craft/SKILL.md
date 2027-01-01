---
name: blender-scene-craft
description: >-
  Authors Blender 4.x/5.x models, clean topology, UVs, Principled BSDF v2 shaders, Geometry Nodes, lighting, and bpy Python scripts.
  Use when modeling, scripting bpy/bmesh, building shaders/rigs, or rendering inside Blender 4.0–5.x.
  Do NOT use when configuring real-time Unreal/Unity/Godot/WebGL scene pipelines (realtime-3d-pipeline) or editing 2D vector/raster art (vector-raster-studio).
license: Apache-2.0
compatibility: "Requires Blender 4.2+ / 5.x CLI for headless bpy execution and test renders"
metadata:
  layer: "3d-and-2d-art"
  version: "1.0.0"
  owner: "zeto-core"
---

# Blender 3D Authoring and `bpy` Scripting

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** write removed Blender 3.x `bpy` APIs such as `ShaderNodeMixRGB`, `ShaderNodeSeparateRGB`, `Specular`, `use_auto_smooth`, `material.blend_method`, or `bpy.ops.import_scene.obj` for Blender 4.x/5.x (because 4.0–5.x removed or renamed them and breaks scripts immediately); **instead** check `bpy.app.version` and use 4.x/5.x Principled v2 socket keys and current `wm.*` operators (see `references/blender-4x-5x-api-compat.md`).
2. **Never** pass 3-tuples `(r, g, b)` to RGBA Color sockets or index Principled BSDF inputs by integer position (because Blender Color sockets require 4-tuples and socket indices shift between versions); **instead** pass `(r, g, b, a)` 4-tuples and explicit string socket keys (`inputs["Base Color"]`).
3. **Never** rely on fragile viewport selection state in `bpy.ops` when direct data APIs exist (because headless/scripted `bpy.ops` throws `RuntimeError: Operator context is incorrect`); **instead** mutate geometry via `bmesh`/`bpy.data` or wrap required operators with explicit mode checks and `bpy.context.temp_override(...)`.
4. **Never** deliver procedural or edited meshes with unmerged vertices, interior faces, or flipped normals (because non-manifold geometry breaks shading, UVs, and 3D printing); **instead** run merge-by-distance, delete loose/interior faces, recalculate normals outside, and verify `0` non-manifold edges via `bmesh`.
5. **Never** apply bevels, modifiers, rigging, physics, or exports onto objects with unapplied non-uniform or negative scale (because non-`(1,1,1)` scale distorts modifiers and negative scale turns face winding inside-out); **instead** apply rotation/scale and verify scale reads `(1.0, 1.0, 1.0)`.
6. **Never** package a Blender add-on zip with top-level `__init__.py` or dots in the folder name like `my_addon_v0.2` (because Blender 4.x/5.x rejects flat zips and invalid Python module identifiers); **instead** nest inside a valid identifier directory (`addon_name/__init__.py`) with a valid `blender_manifest.toml` for 4.2+ extensions.

## Routing Boundaries

- **Use when**: Modeling, topology cleanup, modifiers, UVs, Principled BSDF v2 shaders, Geometry Nodes, Cycles/EEVEE-Next lighting, rigging/animation, and `bpy` scripting inside Blender.
- **Do NOT use when**: Export/import axis presets, LODs, collisions, or shader wiring inside Unreal/Unity/Godot/Three.js (`realtime-3d-pipeline`), or 2D SVG/raster work (`vector-raster-studio`).

## Workflow

1. **Probe Version & Renderer**: Query `blender --version` / `bpy.app.version` and confirm Cycles vs. EEVEE-Next target.
2. **Load API Compat Reference (If Scripting)**: Read `references/blender-4x-5x-api-compat.md` before writing `bpy` shader/mesh/import/render code.
3. **Author Clean Scene & Data**: Use real-world Metric scale (`1.0 = 1m`), organized collections, AgX color management, and `bmesh`/`bpy.data` builders.
4. **Sanitize Topology & Transforms**: Delete loose geometry, merge by distance, recalculate normals outside, and apply scale/rotation to `(1, 1, 1)`.
5. **Execute Headless & Inspect Render**: Run `blender -b --python <script>.py` confirming zero Python tracebacks and visually inspect a rendered preview PNG.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] `blender -b --python <script>.py` exits `0` with zero Python tracebacks or operator context errors.
- [ ] Mesh stats verified via `bmesh`: `0` non-manifold edges (for closed meshes), outward normals, and object scales equal `(1, 1, 1)`.
- [ ] Rendered preview PNG inspected visually confirming lighting, shader response, and framing.

## On-Demand Resources (1-Level Flat — Load Only When Triggered)

- If writing `bpy` shader, mesh, import/export, or render scripts for Blender 4.x/5.x: read `references/blender-4x-5x-api-compat.md`.

## Tool Coverage

- **Free**: Blender 4.2/4.5 LTS & 5.x, `bpy`/`bmesh`, 3D-Print Toolbox, `fake-bpy-module`, Blender Development VS Code extension.
- **Commercial**: Superhive/Blender Market add-ons (DECALmachine, HardOps), Substance 3D Painter.
