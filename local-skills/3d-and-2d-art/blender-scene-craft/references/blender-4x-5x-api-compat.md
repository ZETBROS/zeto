# Blender 4.x / 5.x `bpy` API Compatibility Reference

Load this file only when writing or upgrading `bpy` scripts, shaders, importers, or add-ons for Blender 4.0–5.x.

## Removed / Renamed 3.x -> 4.x / 5.x APIs

| Legacy 3.x Pattern (Broken) | Modern Blender 4.x / 5.x Replacement |
| :--- | :--- |
| `ShaderNodeMixRGB` | `ShaderNodeMix` with `node.data_type = 'RGBA'` (sockets: `Factor`, `A`, `B`, `Result` by name/index-aware lookup) |
| `ShaderNodeSeparateRGB` / `CombineRGB` | `ShaderNodeSeparateColor` / `ShaderNodeCombineColor` (`mode = 'RGB'`) |
| Principled `inputs["Specular"]` | `inputs["Specular IOR Level"]` |
| Principled `inputs["Clearcoat"]` / `Clearcoat Roughness` | `inputs["Coat Weight"]` / `inputs["Coat Roughness"]` |
| Principled `inputs["Transmission"]` | `inputs["Transmission Weight"]` |
| Principled `inputs["Emission"]` | `inputs["Emission Color"]` + `inputs["Emission Strength"]` |
| Principled `inputs["Subsurface"]` | `inputs["Subsurface Weight"]` + `inputs["Subsurface Scale"]` |
| `mesh.use_auto_smooth = True` (removed 4.1) | Smooth-by-angle modifier (`NodesModifier` / `MESH_OT_shade_smooth_by_angle`) or sharp edges via `bmesh` |
| `material.blend_method` (EEVEE-Next 4.2+) | `material.surface_render_method` (`'DITHERED'` or `'BLENDED'`) |
| `scene.render.engine = 'BLENDER_EEVEE'` (4.2+) | `'BLENDER_EEVEE_NEXT'` (check enum items dynamically on 5.x) |
| `bpy.ops.import_scene.obj` / `export_scene.obj` | `bpy.ops.wm.obj_import` / `bpy.ops.wm.obj_export` |
| Color socket 3-tuple `(r, g, b)` | Always 4-tuple `(r, g, b, 1.0)` |
| Blender 5.0+ `render.image_settings.file_format` video modes | Set `image_settings.media_type` appropriately before selecting container/image format on 5.x |

## Headless Context & Add-on Packaging

1. **Avoid Context Errors**: Prefer `bmesh.new()` + `bm.to_mesh(mesh)` + `bpy.data.objects.new(...)` over `bpy.ops.mesh.*`. When an operator is required, use `with bpy.context.temp_override(window=..., area=..., active_object=obj, selected_objects=[obj]):`.
2. **Version Guarding**: Branch cleanly on `bpy.app.version >= (4, 2, 0)` / `(5, 0, 0)` rather than catching bare `Exception`.
3. **Color Management**: Default to `scene.view_settings.view_transform = 'AgX'` for realistic lighting dynamic range (instead of legacy Filmic/Standard clipping).
4. **Extension Packaging (4.2+)**: Package as `<valid_python_id>/__init__.py` + `blender_manifest.toml` with zero dots in the directory name.
