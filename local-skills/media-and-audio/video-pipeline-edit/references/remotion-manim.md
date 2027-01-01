# Remotion & Manim Programmatic Video Reference

Load this file only when generating programmatic motion graphics or math/explainer animations in Remotion (React/TS) or Manim Community (Python).

## Remotion (React/TypeScript) Guardrails

1. **Strict Frame Determinism**:
   - Remotion spawns parallel headless Chromium workers rendering arbitrary frames out-of-order.
   - **Never** use CSS `transition`, CSS `@keyframes`, `requestAnimationFrame`, `setTimeout`, `Date.now()`, or `Math.random()`.
   - Drive every visual property from `useCurrentFrame()` + `useVideoConfig()` via `interpolate(..., { extrapolateLeft: 'clamp', extrapolateRight: 'clamp' })` or `spring(...)`, and use Remotion's deterministic `random("unique-seed")`.
2. **Async Assets & Fonts**:
   - Load static assets via `staticFile("...")` and fonts via `@remotion/google-fonts` or `delayRender()` / `continueRender()` so frames never render before fonts/data finish loading.
3. **Render & Inspect**:
   - Render a fast frame preview (`npx remotion still <CompId> out.png --frame=30`) before full video export, then verify full MP4 via `ffprobe` (`yuv420p`, CFR, exact frame count = `durationInFrames`).

## Manim Community (Python) Guardrails

1. **Confirm Edition**: Distinguish **Manim Community (`manim`)** from Grant Sanderson's `manimgl` before writing imports (`from manim import *`).
2. **Prevent Overlapping Labels & Off-Screen Clipping**:
   - Respect the `14.22 x 8.0` default Manim coordinate frame (`config.frame_width` / `config.frame_height`).
   - Position labels relatively (`.next_to(..., buff=0.25)`, `VGroup(...).arrange(...)`) and clamp width (`scale_to_fit_width(...)`) rather than hardcoding raw coordinates.
3. **Fast Preview -> Final Quality**:
   - Iterate at low quality (`manim -pql scene.py SceneName` or `-ql --format=png -s` last frame), inspect rendered frames visually, then render final `1080p60` (`-qh`) and verify with `ffprobe`.
