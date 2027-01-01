# Adobe Photoshop UXP & `batchPlay` Reference

Load this file only when authoring or debugging Adobe Photoshop UXP plugins or scripts.

## Mandatory UXP Rules

1. **Wrap All Document Mutations in `core.executeAsModal`**:
   - Any DOM write or `action.batchPlay(...)` mutation outside `require("photoshop").core.executeAsModal(async () => { ... }, { commandName: "..." })` throws or silently no-ops.
   - Suspend history states inside `executeAsModal` (`executionContext.hostControl.suspendHistory`) when performing multi-step layer edits so users get a single clean Undo step.
2. **Manifest v5 Permissions (`manifest.json`)**:
   - Explicitly declare `requiredPermissions.localFileSystem` (`"plugin"` vs. `"fullAccess"`), `network.domains`, and `launchProcess` as needed; unpermitted calls fail silently or reject.
   - Use UXP `storage.localFileSystem` tokens (`getEntryWithUrl` / `getFileForSaving` / session tokens) instead of raw Node `fs` paths.
3. **Prefer DOM API Over Raw `batchPlay`**:
   - Use typed `app.activeDocument` DOM methods where available; reserve `action.batchPlay` for unsupported filters/layer styles and always inspect recorded descriptors via Alchemist / UXP Developer Tool.
4. **Lint & Validate**:
   - Run `uxp-eslint` and verify in UXP Developer Tool console with zero uncaught Promise rejections.

## Safe Execution Checklist

- [ ] Every document/layer mutation runs inside `core.executeAsModal`.
- [ ] `manifest.json` declares minimal required permissions for target Photoshop version.
- [ ] Batch scripts write exports to a separate output folder and never overwrite original `.psd` masters.
