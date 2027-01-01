---
name: video-pipeline-edit
description: >-
  Executes video editing, FFmpeg transcoding/compositing, programmatic Remotion/Manim renders, NLE automation, and subtitle sync.
  Use when running FFmpeg pipelines, scripting DaVinci Resolve/Premiere/After Effects, building Remotion/Manim videos, or syncing captions.
  Do NOT use when writing screenplays, shot lists, or blocking (screenplay-shot-craft), or mixing/mastering audio stems (sound-mix-master).
license: Apache-2.0
compatibility: "Requires ffmpeg and ffprobe on PATH for CLI transcoding and verification"
metadata:
  layer: "media-and-audio"
  version: "1.0.0"
  owner: "zeto-core"
---

# Video Creation, Editing, and Pipeline Automation

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** export universal/web H.264 MP4s without `-pix_fmt yuv420p`, even width/height (`scale=trunc(iw/2)*2:trunc(ih/2)*2`), and `-movflags +faststart` (because 4:4:4/10-bit formats and odd dimensions break QuickTime, Safari, Windows players, and mobile streaming); **instead** enforce `yuv420p`, even dimensions, and `+faststart`.
2. **Never** use `-ss` + `-c copy` when frame-accurate cuts are required or edit variable frame rate (VFR) screen recordings directly on a timeline (because stream-copy snaps to keyframes causing frozen opening frames and VFR drifts A/V sync); **instead** re-encode frame-accurate cuts and normalize VFR inputs to constant frame rate (CFR) first.
3. **Never** mix FFmpeg input and output options or leave `-filter_complex` output pads unmapped (because FFmpeg resets options per file and unmapped filter labels silently drop streams or error); **instead** place input flags strictly before `-i`, output flags before the output file, and `-map` every labeled output pad explicitly.
4. **Never** use CSS transitions, `setTimeout`, or `Math.random()` inside Remotion compositions (because Remotion renders frames out-of-order in headless Chromium, causing flicker and font fallback bugs); **instead** drive all animation from `useCurrentFrame()` + `interpolate()`/`spring()`, use seeded `random(seed)`, and gate async assets with `delayRender()`/`continueRender()`.
5. **Never** deliver an external Python API script for DaVinci Resolve without checking Free vs. Studio license (because external scripting, >4K UHD, >60fps, and Neural Engine tools are locked to Resolve Studio); **instead** use internal Console or FCPXML/OTIO interchange on Resolve Free.
6. **Never** run scripted edits against the sole live copy of a Premiere Pro or After Effects project or burn unreadable captions >17–20 CPS (because NLE script undo is incomplete and fast captions become unreadable); **instead** duplicate project files first, verify CEP vs. UXP (Premiere 25.6+), keep captions `<=17–20 CPS` (max 2 lines), and escape Windows paths in FFmpeg `subtitles=` filters.

## Routing Boundaries

- **Use when**: Video editing, FFmpeg transcoding/compositing, Remotion/Manim programmatic video, DaVinci Resolve/Premiere Pro/After Effects scripting, codec/FPS engineering, and subtitle burn-in/sync.
- **Do NOT use when**: Screenwriting, blocking, or continuity tracking (`screenplay-shot-craft`), or dedicated audio cleanup/mixing/LUFS mastering (`sound-mix-master`).

## Workflow

1. **Probe Sources**: Inspect all input media with `ffprobe` (codec, VFR vs. CFR, `pix_fmt`, dimensions, audio sample rate, stream durations).
2. **Load Tool Reference**: Read ONLY the single matching 1-level playbook in `references/` below.
3. **Normalize & Back Up**: Normalize VFR/incompatible clips to CFR and duplicate any NLE project file before mutating.
4. **Execute Pipeline**: Run the FFmpeg filtergraph, deterministic Remotion/Manim render, or NLE script/OTIO export.
5. **Verify Output & Keyframes**: Inspect final output via `ffprobe` plus extracted thumbnail frames (`ffmpeg -vf fps=...`) and verify A/V duration alignment and subtitle readability.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] `ffprobe` confirms target codec, `yuv420p`, CFR, even dimensions, and matching video/audio stream durations.
- [ ] Extracted opening/mid/ending frames visually verified with zero frozen start frames, glitches, or clipped captions.
- [ ] Subtitles verified `<=20 CPS` (max 2 lines) and source NLE/media originals left untouched.

## On-Demand Resources (1-Level Flat — Load Only When Triggered)

- If building FFmpeg transcode, trim, filtergraph, or subtitle commands: read `references/ffmpeg-recipes.md`.
- If scripting DaVinci Resolve or Free-vs-Studio interchange: read `references/davinci-resolve-api.md`.
- If scripting Adobe Premiere Pro (UXP 25.6+ vs. CEP): read `references/premiere-uxp-cep.md`.
- If scripting Adobe After Effects ExtendScript: read `references/after-effects-extendscript.md`.
- If generating programmatic video with Remotion or Manim: read `references/remotion-manim.md`.

## Tool Coverage

- **Free**: FFmpeg/`ffprobe`, DaVinci Resolve (Free), OpenTimelineIO (OTIO), Manim Community, Remotion (individuals/small orgs), Kdenlive, Shotcut, Subtitle Edit.
- **Commercial**: DaVinci Resolve Studio, Adobe Premiere Pro & After Effects, Final Cut Pro, Remotion Company License.
