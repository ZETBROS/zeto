# VS Code / JetBrains MCP & Tasks Reference

Load this file only when configuring IDE MCP servers, workspace tasks, launch configs, or extension workflows.

## MCP Configuration Paths (Version-Sensitive)

1. **VS Code 1.102+**:
   - Workspace MCP servers live in `.vscode/mcp.json` using top-level `"servers": { ... }` (legacy `settings.json` `mcp.servers` is deprecated/migrated).
   - User-global MCP config lives in the VS Code user profile `mcp.json`.
   - Use `${input:...}` prompt variables or environment references instead of placing static credentials in tracked `.vscode/mcp.json`.
2. **JetBrains IDEs**:
   - Configure MCP integrations through the IDE's AI Assistant / MCP Servers settings or workspace config matching the installed build version; never invent menu paths without checking the exact IDE version.

## Windows vs. POSIX `tasks.json` Pitfalls

- On Windows, specify explicit `"windows": { "command": "...", "args": [...] }` overrides inside `.vscode/tasks.json` instead of passing POSIX `&&` shell pipelines to PowerShell 5.1.
- Prefer `"type": "process"` with explicit `args` arrays over `"type": "shell"` whenever quoting JSON or file paths containing spaces.
- Avoid `"runOptions": { "runOn": "folderOpen" }` for untrusted workspaces or heavy commands.

## Verification Checklist

- [ ] Exact IDE version confirmed before editing config file path (`mcp.json` vs. `tasks.json`).
- [ ] JSON validates strictly (no stray trailing commas if target parser rejects JSONC) and contains zero hardcoded secrets.
- [ ] Configured MCP server connects and lists tools cleanly inside the target IDE.
