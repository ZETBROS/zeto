# DaVinci Resolve API & Free-vs-Studio Reference

Load this file only when automating timelines, renders, or media pipelines with DaVinci Resolve.

## Free vs. Studio Capability Gate (Check First!)

Before writing external Python/Lua scripts or high-res export presets, verify whether the user runs **DaVinci Resolve Free** or **DaVinci Resolve Studio**:
- **Locked to Studio**:
  - External Python / Lua / JS scripting (`DaVinciResolveScript` from outside Resolve)
  - Exports above 4K UHD (`3840x2160`) or above `60 fps`
  - 10-bit H.264/H.265 hardware encoding on certain platforms and Neural Engine AI tools (Magic Mask, Voice Isolation, Scene Cut AI, Speed Warp)
- **Available on Resolve Free**:
  - Internal Workspace -> Console interactive scripting
  - Standardized timeline interchange via **OpenTimelineIO (`.otio`)**, **FCPXML (`.fcpxml`)**, **EDL**, and **AAF** — use OTIO/FCPXML generation as the clean cross-tier automation path when the user is on Resolve Free!

## Studio External Scripting Environment

1. Confirm `RESOLVE_SCRIPT_API`, `RESOLVE_SCRIPT_LIB`, and `PYTHONPATH` point to the installed Resolve Developer Scripting paths for the user's OS (Windows `ProgramData\Blackmagic Design\...`, macOS `/Library/Application Support/Blackmagic Design/...`).
2. Confirm Resolve Studio is running with External Scripting enabled (`Local`, never `Network` on untrusted LANs).
3. Duplicate the active timeline (`timeline.DuplicateTimeline(...)`) before running automated cuts, marker injections, or grade copies so the original edit remains intact.
4. Poll render job status (`project.IsRenderingInProgress()`) with a bounded timeout and verify rendered file integrity via `ffprobe`.
