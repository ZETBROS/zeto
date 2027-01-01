# Zeto Local Domain Skill Library (Layer 2 — Kept Local)

This directory holds **21 Layer 2 Domain Skills** (17 across Packs 2A–2E plus the 4 high-value additions from the Zeto Skill Library Architecture blueprint) and **18 flat 1-level `references/<tool>.md` playbooks**.

These skills are intentionally **kept local on disk** (not bundled into `zeto.exe` startup context) so Zeto's active runtime prompt stays lean with only Layer 0 + the 14 Layer 1 Core Skills (`skills/core/`).

## Packs & Skills Included

### Pack 2A — `app-dev/` (9 skills)
- `web-frontend-craft` — React 19, Next.js 15/16, Vite, TypeScript, CSS/Tailwind, Core Web Vitals
- `backend-service-craft` — APIs, zero-downtime expand-contract migrations, idempotency, observability
- `interface-systems-ux` — UX flows, `DESIGN.md` tokens, WCAG 2.2 AA, anti-AI-slop (`references/figma-dev-mode-mcp.md`)
- `native-android-build` — Kotlin, Jetpack Compose BOM, Gradle/AGP, 16 KB `.so` compliance
- `native-apple-build` — Swift 6 strict concurrency, SwiftUI, `xcodebuild`, `PrivacyInfo.xcprivacy`
- `multiplatform-app-build` — Flutter, React Native New Architecture, Electron, Tauri v2, Capacitor/Skip
- `devops-and-infra` — Docker/Compose hardening, Terraform/OpenTofu IaC, Kubernetes, CI/CD, IAM/cost
- `ai-and-llm-engineering` — Production LLM apps, RAG + ACLs, Structured Outputs, MCP v2, evals
- `qa-and-test-engineering` — Test pyramids, contract/property/load suites, oracle strength, anti-flake

### Pack 2B — `docs-and-software/` (4 skills)
- `office-doc-builder` — DOCX, PDF, PPTX, XLSX deliverables (`references/excel-openpyxl-recalc.md`, `references/pptx-docx-visual-qa.md`, `references/libreoffice-headless.md`)
- `document-extract-audit` — Layout-aware PDF/Office extraction, OCR routing, citation grounding
- `workspace-app-automation` — Notion API, Obsidian vaults, IDE MCP/tasks, Apps Script (`references/notion-api.md`, `references/obsidian-vault.md`, `references/vscode-mcp-tasks.md`, `references/sheets-apps-script.md`)
- `data-analysis-and-viz` — EDA, DuckDB/Polars/pandas/SQL pipelines, stats, publication visuals

### Pack 2C — `3d-and-2d-art/` (3 skills)
- `blender-scene-craft` — Blender 4.x/5.x modeling, shaders, Geometry Nodes, `bpy` (`references/blender-4x-5x-api-compat.md`)
- `realtime-3d-pipeline` — Unreal 5, Unity URP/HDRP, Godot 4, WebGL/Three.js export & LOD/PBR pipelines
- `vector-raster-studio` — SVG/vector, sprites, CMYK print, creative scripting (`references/photoshop-uxp.md`, `references/gimp3-pythonfu.md`, `references/inkscape-cli.md`, `references/affinity-krita.md`)

### Pack 2D — `media-and-audio/` (3 skills)
- `screenplay-shot-craft` — Fountain screenplays, 5-axis continuity ledgers, 180-degree blocking shot lists
- `video-pipeline-edit` — FFmpeg, Remotion/Manim, NLE scripting (`references/ffmpeg-recipes.md`, `references/davinci-resolve-api.md`, `references/premiere-uxp-cep.md`, `references/after-effects-extendscript.md`, `references/remotion-manim.md`)
- `sound-mix-master` — SFX/Foley, dialogue cleanup, mono check, 2-pass EBU R128 LUFS mastering

### Pack 2E — `career-and-education/` (2 skills)
- `hiring-bar-mock` — Timed DSA, System Design, AI/LLM Design, Behavioral STAR mocks & rubric critiques
- `socratic-study-coach` — Active Socratic 1:1 tutoring, diagnostics, worked examples, transfer checks

## Importing Any Local Skill Into Zeto On Demand

Ask Zeto to import a specific skill whenever you need it in your active workspace:
- Via chat tool: `call_tool({ name: "create_skill_from_file", args: { file_path: "<repo-root>/local-skills/<pack>/<slug>/SKILL.md", category: "<pack>" } })`
- Or pass the `SKILL.md` file directly to Zeto's skill import API (`POST /api/skills` with `filePath`).
