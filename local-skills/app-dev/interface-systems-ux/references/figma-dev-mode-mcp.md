# Figma Dev Mode, Variables, and MCP Handoff Reference

Load this file only when integrating Figma files, Variables, Code Connect, or Figma MCP servers into a UI/UX handoff.

## Connection Modes & Config Paths

1. **Local Dev Mode MCP (Desktop App)**:
   - Requires the Figma Desktop app open with Dev Mode enabled on a supported plan.
   - Exposes a local MCP endpoint tied to the currently selected frame/node in Figma Desktop.
   - Do not confuse this with REST personal access token scripts; local Dev Mode MCP authenticates through the running desktop session.
2. **Remote Hosted Figma MCP (OAuth)**:
   - Connects via hosted HTTPS MCP endpoint using OAuth authorization rather than pasting static tokens into workspace files.
   - Works from URLs (`fileKey` + `node-id`) without requiring an active Figma Desktop selection.
3. **IDE Configuration (VS Code 1.102+ / Zeto)**:
   - VS Code 1.102+ stores workspace MCP config in `.vscode/mcp.json` (not legacy `settings.json`).
   - In Zeto, verify the server via `list_mcp_servers` and `list_mcp_tools` before calling any tool name.

## Token & Variable Extraction Rules

1. **Read Published Variables First**: Pull Variable collections and modes (Light/Dark, Compact/Comfortable) before inspecting individual layers.
2. **Map to Semantic Tokens**: Translate Figma Variable names (e.g., `surface/elevated`, `text/muted`) to CSS custom properties (`var(--surface-elevated)`) or Tailwind theme tokens rather than copying raw `#RRGGBB` values from Inspect CSS.
3. **Flag Detached Instances**: When a layer uses raw hex fills or unlinked font sizes instead of a bound Variable or Text Style, log it explicitly in the handoff report rather than silently inventing a new token.
4. **Preserve Component Variants**: Extract variant properties (`size`, `state`, `tone`, `iconPosition`) directly into the component state matrix (`default`, `hover`, `focus`, `disabled`, `loading`, `empty`, `error`).

## Handoff Verification Checklist

- [ ] MCP server mode (local Dev Mode vs. remote OAuth) confirmed and tool list queried live.
- [ ] Every color, spacing, radius, and typography property maps to a semantic token or is flagged as detached.
- [ ] Exported icons/illustrations use clean SVGs with explicit `viewBox` and `currentColor` where appropriate.
