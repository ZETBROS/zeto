---
name: plugin-creator
description: >-
  Guides designing, scoping, and building a Zeto plugin bundle by asking targeted discovery questions before writing code.
  Use when the user asks to create, design, scaffold, or plan a new Zeto plugin or clicks Create Plugin.
  Do NOT use when authoring a standalone SKILL.md playbook only (use zeto-skill-forge) or configuring an existing MCP server.
license: Apache-2.0
metadata:
  layer: "core"
  version: "1.0.0"
  owner: "zeto-core"
---

# Plugin Creator

## Non-Negotiable Guardrails

1. **Never** write plugin code or scaffold files on the first turn before clarifying scope (because unconfirmed requirements produce bloated permissions and wrong integration formats); **instead** ask 3–5 concise discovery questions first (using `ask_user` when available, otherwise short numbered questions).
2. **Never** request broad wildcard permissions or embed credentials/secrets in plugin code (because leaked secrets and excessive grants violate least privilege); **instead** scope minimal capabilities and read secrets from Zeto's encrypted vault or environment variables.
3. **Never** scrape consumer web UIs or hijack sessions (because Zeto strictly allows official APIs, local endpoints, and standard MCP servers); **instead** build on official APIs or standard stdio/HTTP MCP servers.

## Routing Boundaries

- **Use when**: Creating, scoping, or designing a new Zeto plugin (tools/MCP + optional skills + hooks + UI panel).
- **Do NOT use when**: Writing only a standalone `SKILL.md` (`zeto-skill-forge`) or connecting a pre-existing MCP server directly.

## Workflow

1. **Clarify Requirements First (Mandatory First Reply)**:
   Ask concise questions covering only what is still unknown:
   - **Purpose & Name**: What problem should the plugin solve, and what name/ID should it use?
   - **Included Parts**: Which pieces do you need — external tools (MCP server), reusable Skills (`SKILL.md`), pre/post tool hooks, or a UI view?
   - **Integrations & Auth**: Which official APIs or local services does it connect to (and where are keys stored)?
   - **Permissions & Isolation**: What minimal capabilities does it need (files, shell, network, read-only vs write) and should it run `isolated` or `in-process`?
   - **Location**: Local workspace folder or a reusable bundle directory?
2. **Draft a Short Spec**: Once the user replies, summarize the plugin manifest, tool names, capability grants, and file layout in 6–10 lines and confirm any risky write/network action.
3. **Build & Verify**: Implement the chosen pieces (MCP server, `SKILL.md` playbooks, hooks, manifest), run `skill_guard` on any skill files, test tool execution and error handling, and verify clean cleanup of temp files.
4. **Report Clearly**: Summarize created files, exact command/config to register or toggle it in Zeto, and verified test results. (If Zeto's native plugin runner is not yet enabled for a requested piece, state honestly what works today via MCP + Skills + Hooks.)

## Mandatory Verification Gate

- [ ] Asked clarifying questions before scaffolding or writing plugin code.
- [ ] All included `SKILL.md` files pass `skill_guard` cleanly (`safe: true`).
- [ ] No hardcoded secrets, broad wildcard permissions, or consumer UI scraping exist anywhere in the bundle.
- [ ] Verified tool/MCP execution, error handling, and clean removal of temporary scratch files.
