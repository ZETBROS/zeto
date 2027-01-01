---
name: realtime-3d-pipeline
description: >-
  Builds real-time 3D asset pipelines for Unreal Engine 5, Unity URP/HDRP, Godot 4, and WebGL/Three.js with exact axis, PBR, LOD, and collision contracts.
  Use when exporting FBX/glTF/GLB/USD assets, fixing scale/handedness/pink shaders, setting up LODs and collisions, or profiling real-time frame budgets.
  Do NOT use when modeling, sculpting, or scripting bpy inside Blender (blender-scene-craft) or building standard 2D web apps (web-frontend-craft).
license: Apache-2.0
metadata:
  layer: "3d-and-2d-art"
  version: "1.0.0"
  owner: "zeto-core"
---

# Real-Time 3D Engines and Asset Pipeline

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** export 3D assets without baking target engine units, Up/Forward axes, and handedness into the export preset (because Blender is Z-up RH meters, Unity is Y-up LH meters, Unreal is Z-up LH centimeters at 100x, and Godot/glTF is Y-up RH meters); **instead** match the engine axis contract and verify the first import next to a 1 m reference cube.
2. **Never** send raw `.glb`/`.gltf` to stock Unity without glTFast or export `.obj` for rigged/animated assets (because stock Unity expects FBX or glTFast and OBJ strips skeletons, animations, and PBR graphs); **instead** use FBX for Unity/Unreal rigs, GLB/glTF 2.0 (metallic-roughness) for Godot 4/WebGL, and USD for Unreal/studio scenes.
3. **Never** assign sRGB color space to Normal, Roughness, Metallic, or AO textures (because sRGB gamma decoding corrupts linear surface vectors and washes out lighting); **instead** mark Base Color/Emissive as sRGB and all data maps as Linear (`Non-Color`).
4. **Never** export deprecated `KHR_materials_pbrSpecularGlossiness` glTF materials or leave Built-in Unity Standard shaders in URP/HDRP (because legacy shaders render solid pink/magenta or fail modern viewers); **instead** enforce core metallic-roughness PBR and run the target pipeline material upgrader.
5. **Never** drop raw high-poly hero or sculpted meshes straight into a real-time scene without budgets (because un-decimated meshes and mesh colliders collapse FPS); **instead** enforce triangle budgets, LOD chains, power-of-two textures, and simplified primitive/convex collision hulls.
6. **Never** hack broken scale, rotation, or pivot on placed engine instances (because instance hacks break re-imports, physics, and batch packs); **instead** fix origin/scale/axis in the source DCC export preset and validate one golden asset end-to-end before batch exporting.

## Routing Boundaries

- **Use when**: Real-time 3D engine integration and asset pipelines for Unreal Engine 5, Unity (URP/HDRP), Godot 4, and WebGL/Three.js—FBX/glTF/GLB/USD export contracts, PBR channel packing, LODs, collisions, and frame-time profiling.
- **Do NOT use when**: Raw mesh modeling, modifiers, Geometry Nodes, or `bpy` scripts inside Blender (`blender-scene-craft`), or standard 2D web frontends (`web-frontend-craft`).

## Workflow

1. **Lock Engine Contract**: Record target engine, render pipeline, file format, units, Up/Forward axes, handedness, normal-map green-channel convention (OpenGL vs. DirectX), and poly/texture budgets.
2. **Prep One Golden Asset**: Apply source transforms (`(1,1,1)`), place clean floor/center pivot, verify metallic-roughness PBR maps, and pack channels cleanly.
3. **Export & Validate Externally**: Run `gltf-validator` (for glTF/GLB) or engine CLI import checks before touching a batch.
4. **Verify In-Engine**: Inspect the golden asset beside a 1 m cube and 1.8 m reference mannequin for scale, face winding, Linear vs. sRGB textures, collision hulls, LOD swaps, and one animation clip.
5. **Lock Preset & Profile**: Freeze the validated export preset, batch remaining assets, and verify draw calls and frame time stay within budget.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] `gltf-validator` reports `0` errors (for glTF/GLB) or engine import log shows zero missing-material/skeleton errors.
- [ ] Golden asset verified at 1:1 scale against a 1 m reference with zero inside-out faces or pink/broken materials.
- [ ] Linear vs. sRGB color-space flags, simplified collision hulls, LODs, and draw-call/frame-time budgets verified.

## Tool Coverage

- **Free**: Godot 4, Unreal Engine 5, Unity Personal, Three.js / React Three Fiber, `gltf-validator`, `gltf-transform`, OpenUSD (`usdview`), `glTFast`.
- **Commercial**: Unity Pro, Substance 3D Suite, Marmoset Toolbag, Houdini, Simplygon.
