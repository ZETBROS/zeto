---
name: workspace-app-automation
description: >-
  Automates cross-domain knowledge, workspace, and IDE tools including Notion API, Obsidian vaults, VS Code/JetBrains MCP configs, Apps Script, and Raycast/Shortcuts.
  Use when scripting Notion databases, fixing Obsidian YAML/Dataview/Bases, configuring IDE mcp.json/tasks, or writing Sheets Apps Script/cross-app glue.
  Do NOT use when handling Figma handoffs (interface-systems-ux), 2D art tools (vector-raster-studio), video NLEs (video-pipeline-edit), or Office file generation (office-doc-builder).
license: Apache-2.0
metadata:
  layer: "docs-and-software"
  version: "1.0.0"
  owner: "zeto-core"
---

# Popular Workspace and IDE Software Workflows

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** run tight per-row Notion API loops or treat Notion as a high-throughput database (because Notion rate-limits at ~3 req/s per integration, caps pages at 1,000 blocks, and lacks native cross-DB JOINs); **instead** batch blocks, throttle `<=3 req/s` with exponential backoff, maintain `<=500`-block margins, or recommend Postgres/SQLite for high-volume storage.
2. **Never** write Obsidian YAML frontmatter with unquoted `[[Wikilinks]]`, nested YAML maps, duplicate keys, missing space after `:`, or text above line 1 `---` (because Obsidian Properties silently breaks on those patterns); **instead** emit flat typed properties with quoted `"[[Page]]"` strings starting on line 1.
3. **Never** promise lossless raw Markdown copy-paste between Obsidian and Notion (because Notion import breaks `[[wikilinks]]`, `> [!callout]`, `![[embeds]]`, `%%comments%%`, Dataview queries, and turns YAML into plain text); **instead** transform or flag every unsupported syntax feature before migration.
4. **Never** cite GUI menu paths or config filenames from memory without confirming the user's app version and OS (because apps move settings quickly, e.g., VS Code 1.102+ moved MCP servers from `settings.json` to `mcp.json` and Obsidian added `.base` files); **instead** verify installed version/schema and prefer deterministic CLI/API/JSON edits.
5. **Never** execute bulk mutations against a live Obsidian vault, Notion workspace, or IDE config without a backup and dry-run (because bulk scripts corrupt personal knowledge bases irreversibly); **instead** back up first, implement `--dry-run`, and verify on a 1–3 item sandbox subset.
6. **Never** batch-script an iCloud or OneDrive synced local Obsidian vault without verifying local file hydration (because cloud-evicted stubs fail reads silently or trigger sync-conflict duplicates); **instead** verify files are locally downloaded before mutating.

## Routing Boundaries

- **Use when**: Cross-domain knowledge bases, IDE configs, and automation glue—Notion API, Obsidian vaults (YAML/Dataview/Bases), VS Code/JetBrains `mcp.json`/tasks, Google Apps Script/Power Query, and Zapier/Make/Raycast/Shortcuts.
- **Do NOT use when**: Figma (`interface-systems-ux`), Photoshop/GIMP/Inkscape/Affinity/Krita (`vector-raster-studio`), DaVinci Resolve/Premiere/After Effects (`video-pipeline-edit`), or standalone DOCX/XLSX/PPTX/PDF generation (`office-doc-builder`).

## Workflow

1. **Confirm App, Version & Tier**: Identify exact software, installed version, OS, and Free vs. Paid API/feature limits.
2. **Load Matching Reference**: Read ONLY the single matching 1-level playbook in `references/` below.
3. **Validate Schema & Limits**: Confirm rate limits, config file locations (`mcp.json`, YAML rules, Apps Script quotas), and local file hydration.
4. **Dry-Run on Backup/Sandbox**: Test mutations on a 1–3 item copy or sandbox page before touching full live data.
5. **Verify Round-Trip Readback**: Confirm the target app loads the edited config, page, or note cleanly without parser errors.

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] Target app version and config/API path verified against host or official schema.
- [ ] Dry-run or 1–3 item sandbox test passed with verified readback (valid YAML parse, HTTP 200 readback, or live IDE MCP tool discovery).
- [ ] Backup confirmed before any bulk write against user vaults or cloud workspaces.

## On-Demand Resources (1-Level Flat — Load Only When Triggered)

- If integrating Notion API / databases: read `references/notion-api.md`.
- If scripting or migrating Obsidian vaults / YAML / Bases: read `references/obsidian-vault.md`.
- If configuring VS Code / JetBrains MCP servers or tasks: read `references/vscode-mcp-tasks.md`.
- If automating Google Sheets Apps Script or Excel Power Query: read `references/sheets-apps-script.md`.

## Tool Coverage

- **Free**: Obsidian, VS Code, Notion Free, Google Apps Script, LibreOffice macros, Raycast Free, Apple Shortcuts.
- **Commercial**: Notion Plus/Enterprise, Obsidian Sync/Publish, JetBrains IDEs, Zapier/Make, Microsoft Power Automate/Power Query.
