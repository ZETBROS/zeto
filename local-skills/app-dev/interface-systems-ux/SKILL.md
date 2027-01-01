---
name: interface-systems-ux
description: >-
  Produces UX flows, DESIGN.md token systems, WCAG 2.2 AA accessibility specs, anti-AI-slop audits, and Figma Dev Mode MCP handoffs.
  Use when designing layouts, design tokens, typography/color scales, component state matrices, or syncing Figma variables.
  Do NOT use when writing full app routing/API logic (web-frontend-craft), creating standalone illustrations or print vectors (vector-raster-studio), or running Playwright E2E scripts (live-browser-qa).
license: Apache-2.0
metadata:
  layer: "app-dev"
  version: "1.0.0"
  owner: "zeto-core"
---

# UI/UX Design and Token Handoff

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** emit generic "AI slop" defaults such as violet gradients, unchosen Inter stacks, 3 centered filler cards, or fake testimonials (because statistical SaaS averages look templated and erode trust); **instead** define an intentional palette, max 2 font families, modular type scale, spacing, and elevation tokens in `DESIGN.md` first.
2. **Never** ship text under `4.5:1` contrast (`3:1` for large text, UI borders, and focus rings) or convey status by color alone (because low-contrast gray text and color-only badges fail WCAG 2.2 AA); **instead** pair semantic tokens with icons/labels and verify contrast ratios mathematically.
3. **Never** design only a single populated desktop frame (because unstated states break in production and at `375px` mobile widths); **instead** specify `default`, `hover`, `focus`, `disabled`, `loading`, `empty`, and `error` states plus `375px` mobile reflow.
4. **Never** copy raw Figma Inspect hex or pixel CSS verbatim into code (because hardcoded values cause token drift and detached styling); **instead** map fills, radii, and type styles to published semantic tokens (`var(--color-*)`) and flag detached instances.
5. **Never** replace visible form labels with placeholders or omit keyboard focus traps and Escape return rules on modals (because vanishing placeholders and lost focus break keyboard and screen-reader accessibility); **instead** keep visible labels, modal focus management, and `>=44x44px` mobile hit targets.
6. **Never** assume Figma MCP connects via legacy VS Code `settings.json` or mixes personal access tokens with local Dev Mode Desktop MCP (because VS Code 1.102+ uses `mcp.json` and local vs. remote OAuth differ); **instead** consult `references/figma-dev-mode-mcp.md` and read published Variables first.

## Routing Boundaries

- **Use when**: User flows, wireframes, information architecture, `DESIGN.md` token systems, WCAG 2.2 AA contrast/keyboard audits, anti-AI-slop visual critique, and Figma Dev Mode / MCP handoff contracts.
- **Do NOT use when**: Implementing full React/Next/Vite state and APIs (`web-frontend-craft`), creating standalone illustrations/logos/CMYK print layouts (`vector-raster-studio`), or running automated browser E2E checks (`live-browser-qa`).

## Workflow

1. **Anchor Job & Real Copy**: Define the single-sentence user goal, audience, visual direction, and real content (zero fabricated social proof).
2. **Establish `DESIGN.md` Tokens**: Lock semantic colors, 1–2 font families, type scale, spacing, radii, and elevation variables.
3. **Design Flows & State Matrix**: Map responsive desktop + `375px` mobile layouts plus every interactive, empty, loading, and error state.
4. **Run Accessibility & Slop Audit**: Verify WCAG 2.2 AA contrast ratios, focus indicators, visible labels, hit targets, and absence of generic visual clichés.
5. **Deliver Handoff Contract**: Output the semantic token table, component state matrix, and SVG/asset export list (load Figma reference only when syncing Figma).

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Contrast ratios verified (`>=4.5:1` body text, `>=3:1` large text/UI controls/focus rings) with non-color status cues.
- [ ] `>=80%` of sampled core components map cleanly to semantic tokens (`DESIGN.md` / Variables).
- [ ] State matrix covers `default`, `hover`, `focus`, `disabled`, `loading`, `empty`, `error`, and `375px` mobile reflow with zero fake testimonials.

## On-Demand Resources (1-Level Flat — Load Only When Triggered)

- If syncing Figma Dev Mode, Variables, or MCP servers: read `references/figma-dev-mode-mcp.md`.

## Tool Coverage

- **Free**: Penpot, Figma Free, Google Fonts, contrast checkers/`axe-core`, `DESIGN.md`/Style Dictionary.
- **Commercial**: Figma Pro/Org + Dev Mode + Variables + Figma MCP, Sketch, Framer, Stark.
