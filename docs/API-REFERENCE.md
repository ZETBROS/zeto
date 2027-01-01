# API Reference — Zeto (by ZetBros)

Zeto exposes two local control surfaces:

1. **Embedded Axum REST/SSE API** bound to `http://127.0.0.1:<port>` (ephemeral OS-assigned port by default; override with `ZET_OPERATOR_PORT`; `--web-only` defaults to `4201`).
2. **Tauri v2 IPC Commands** invoked by the desktop frontend via `@tauri-apps/api/core`.

---

## Authentication Rules

| Mode | Rule |
| --- | --- |
| **Bearer (default)** | All `/api/*` endpoints require `Authorization: Bearer <session_token>` unless listed under Public Routes below. Tokens are compared in constant time. |
| **Query token (`?token=`)** | Allowed **only** on `GET /api/events`, `GET /api/browser/stream`, and `GET /api/docs/{filename}` (explicitly **denied** for `.html`, `.htm`, and `.svg`). Rejected everywhere else with `401 UNAUTHORIZED`. |
| **Public routes** | `OPTIONS` preflight, `/api/health`, `/api/oauth/callback`, `/api/webhooks/{id}`, `/api/connectors/{id}/webhook` (including platform-specific paths), and `/api/mobile/*`. Each non-health public route enforces its own cryptographic signature, verify token, OAuth `state`, or mobile pairing token check. |
| **Body limit** | Maximum `24 MiB` per request body. |
| **Error format** | Errors return JSON `{ "ok": false, "code": "<CODE>", "error": "<message>" }`. |

---

## Embedded Axum REST Endpoints

Unless noted otherwise in the **Auth** column, endpoints require the **Bearer** local session token.

### Core, Events, Runs & System Operations

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/health` | Public | None | `{ ok, runtime: "zeto-rust", version }` |
| `GET` | `/api/events` | Bearer or `?token=` | SSE stream | Global broadcast events (`work_sync`, `workflows_updated`, `backup_imported`, etc.) |
| `GET` | `/api/bootstrap` | Bearer | None | Full initial snapshot: `groupies`, `chats`, `assistant`, `headAgentMemories`, `headState`, `apiProviders`, `oauthConnections`, `automations`, `backgroundRuns`, `pendingWakes`, `goals`, `plans`, `tasks`, `plugins`, `mcpServers`, `psTabs`, `settings`, `routing`, `account`, `homeDir`, `modelCapabilities` |
| `GET` | `/api/harness-bridge/status` | Bearer | None | `{ ok, connected, latencyMs }` |
| `GET` | `/api/runs` | Bearer | None | `{ ok, runs }` |
| `POST` | `/api/runs/{id}/stop` | Bearer | Path: `id` | Stops background run; `{ ok, run, runs }` |
| `POST` | `/api/wakes/{id}/ack` | Bearer | Path: `id` | Acknowledges pending wake; `{ ok }` |
| `GET` | `/api/system/pause` | Bearer | None | `{ ok, paused }` |
| `POST` | `/api/system/pause` | Bearer | None | Enables emergency pause; `{ ok, paused }` |
| `POST` | `/api/system/resume` | Bearer | None | Clears emergency pause; `{ ok, paused }` |
| `GET` | `/api/system/backup` | Bearer | None | Secret-free `application/zip` (`zeto-backup.zip`) containing `manifest.json`, `data/*.json`, `memory/`, `skills/` |
| `POST` | `/api/system/backup/import` | Bearer | Raw ZIP bytes (non-empty) | Validates paths, sizes, Skill Guard, disables imported hooks; `{ ok, restoredItems, restoredFiles, errors }` |
| `GET` | `/api/system/prompt-size` | Bearer | None | Prompt token/size breakdown |
| `POST` | `/api/system/voice-typing` | Bearer | None | Triggers OS voice typing; `{ ok, triggered }` |

### Crash Reports & Diagnostics

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/crash-reports` | Bearer | None | `{ ok, config, reports, pendingCount, defaultEndpointConfigured, appVersion }` |
| `POST` | `/api/crash-reports` | Bearer | `{ source?, message, location?, stack? }` (`message` required) | Redacts secrets and home paths; auto-sends if configured; `{ ok, recorded, report }` |
| `DELETE` | `/api/crash-reports` | Bearer | None | Deletes all local crash report JSON files; `{ ok, removed, reports: [] }` |
| `PUT`, `PATCH` | `/api/crash-reports/config` | Bearer | `{ enabled?, autoSend?, endpoint? }` (`endpoint` must be `https://` or loopback `http://`) | `{ ok, config }` |
| `POST` | `/api/crash-reports/send` | Bearer | Optional `{ id? }` | Uploads pending reports (or single ID); `{ ok, sent, failed, errors, reports }` |
| `POST` | `/api/crash-reports/test` | Bearer | None | Records redacted `manual_test` report and sends if endpoint configured; `{ ok, report, ... }` |

### Account

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/account` | Bearer | None | `{ ok, account }` |
| `GET` | `/api/account/check-nickname` | Bearer | Query: `nickname` | `{ ok, available }` |
| `PATCH` | `/api/account/nickname` | Bearer | `{ nickname }` | `{ ok, account }` (`409` if taken) |
| `POST` | `/api/account/delete` | Bearer | None | Deletes local account record; `{ ok }` |

### Groupies (Workspaces)

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/groupies` | Bearer | None | `{ ok, groupies }` |
| `POST` | `/api/groupies` | Bearer | Groupie object (`name`, `workspacePath`, `memoryType`, etc.) | `201 Created`; `{ ok, groupie }` |
| `PATCH` | `/api/groupies/{id}` | Bearer | Partial groupie fields (`id` immutable) | `{ ok, groupie }` |
| `DELETE` | `/api/groupies/{id}` | Bearer | Path: `id` | `{ ok, deleted }` |
| `POST` | `/api/groupies/{id}/memories` | Bearer | `{ tier?, title?, content, pinned? }` | Deduped memory save + emits `memory_saved`; `{ ok, groupie, memory }` |
| `DELETE` | `/api/groupies/{id}/memories/{mem_id}` | Bearer | Path: `id`, `mem_id` | `{ ok, groupie }` |
| `POST` | `/api/groupies/{id}/files` | Bearer | Source file metadata object | `{ ok, groupie }` |
| `DELETE` | `/api/groupies/{id}/files/{file_id}` | Bearer | Path: `id`, `file_id` | `{ ok, groupie }` |

### Chats, Sessions, Skill Memory & Learn Mode

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/chats` | Bearer | Query: `full=1\|true` (optional; defaults to summaries) | `{ ok, chats }` |
| `POST` | `/api/chats` | Bearer | Chat config (`title`, `groupieId`, `permissionLevel`, `modelId`, `memorySharing`, etc.; strips org fields) | `201 Created`; `{ ok, chat }` |
| `GET` | `/api/chats/{id}` | Bearer | Path: `id` | `{ ok, chat }` (`messagesLoaded: true`) |
| `PATCH` | `/api/chats/{id}` | Bearer | Partial chat update | `{ ok, chat }` |
| `DELETE` | `/api/chats/{id}` | Bearer | Path: `id` | `{ ok, deleted }` |
| `GET` | `/api/chats/{id}/memories` | Bearer | Path: `id` | Chat memory entries |
| `POST` | `/api/chats/{id}/memories` | Bearer | `{ tier?, title?, content, pinned? }` | Saved chat memory |
| `DELETE` | `/api/chats/{id}/memories/{mem_id}` | Bearer | Path: `id`, `mem_id` | Updated memories |
| `POST` | `/api/chats/{id}/messages` | Bearer | `{ text, attachments? }` | Non-streaming assistant turn result |
| `POST` | `/api/chats/{id}/messages/stream` | Bearer | `{ text, attachments? }` | SSE stream of turn deltas, tool steps, and final message |
| `POST` | `/api/chats/{id}/compact` | Bearer | Path: `id` | Compacts chat conversation context |
| `POST` | `/api/chats/{id}/btw` | Bearer | Mid-turn side note payload | Queues side note for active chat turn |
| `POST` | `/api/chats/{id}/questions/{question_id}/answer` | Bearer | Answer payload | Submits answer to pending `ask_user` prompt |
| `POST` | `/api/chats/{id}/fork` | Bearer | Optional fork parameters | Creates forked chat copy |
| `GET` | `/api/sessions/search` | Bearer | Search query params | Matching chats/messages |
| `GET` | `/api/skill-memory/index` | Bearer | None | `INDEX.md` overview |
| `GET` | `/api/skill-memory/pending` | Bearer | None | Pending skill-memory reflections |
| `POST` | `/api/skill-memory/reflect/{chat_id}` | Bearer | Path: `chat_id` | Runs reflection on a chat |
| `POST` | `/api/skill-memory/chats/{chat_id}/snapshot-override` | Bearer | Override payload | Saves chat memory snapshot override |
| `GET` | `/api/learn-mode` | Bearer | None | Learn Mode state, settings, and pending reviews |
| `PUT` | `/api/learn-mode/settings` | Bearer | Settings JSON | Updates Learn Mode configuration |
| `POST` | `/api/learn-mode/run` | Bearer | None | Triggers Learn Mode pass immediately |
| `POST` | `/api/learn-mode/reviews/{id}/approve` | Bearer | Path: `id` | Approves pending Learn Mode suggestion |
| `POST` | `/api/learn-mode/reviews/{id}/reject` | Bearer | Path: `id` | Rejects pending Learn Mode suggestion |

### Head Assistant, Call Mode & TTS

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/assistant` | Bearer | None | `{ ok, assistant, memories, headState }` |
| `PATCH` | `/api/assistant` | Bearer | Partial assistant profile fields | Updated assistant profile |
| `GET` | `/api/assistant/state` | Bearer | None | `{ ok, headState }` |
| `POST` | `/api/assistant/clear-context` | Bearer | None | Aborts active turn, clears messages and `headState`; `{ ok, assistant, memories, headState }` |
| `POST` | `/api/assistant/stop` | Bearer | None | Stops active head assistant turn |
| `POST` | `/api/assistant/sub-agents/{agent_id}/stop` | Bearer | Path: `agent_id` | `{ ok, stopped, agentId }` |
| `POST` | `/api/assistant/approvals/{message_id}` | Bearer | `{ decision: "approved"\|"denied", approvalId? }` | Applies approval decision |
| `POST` | `/api/assistant/messages` | Bearer | `{ text, attachments? }` | Non-streaming head assistant turn |
| `POST` | `/api/assistant/messages/stream` | Bearer | `{ text, attachments? }` | SSE stream of head assistant turn |
| `POST` | `/api/assistant/call/start` | Bearer | None | Starts voice call session seeded with recent context |
| `POST` | `/api/assistant/call/stream` | Bearer | Call turn payload | SSE stream for active call turn |
| `POST` | `/api/assistant/call/end` | Bearer | Call session payload | Ends active call session |
| `POST` | `/api/assistant/btw` | Bearer | Side note payload | Queues side note for active assistant turn |
| `POST` | `/api/assistant/questions/{question_id}/answer` | Bearer | Answer payload | Submits answer to pending assistant question |
| `POST` | `/api/assistant/memories` | Bearer | Memory fields | Adds head assistant memory |
| `POST` | `/api/assistant/memories/edit` | Bearer | Edit payload | Edits existing memory |
| `DELETE` | `/api/assistant/memories/{mem_id}` | Bearer | Path: `mem_id` | Deletes memory |
| `GET` | `/api/assistant/tts/status` | Bearer | None | Local TTS installation/availability status |
| `POST` | `/api/assistant/tts/install` | Bearer | Optional options | Installs/prepares TTS backend |
| `POST` | `/api/assistant/tts/speak` | Bearer | Text / voice options | Synthesizes/plays speech |

### Settings, Routing, Providers & OAuth

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `PATCH` | `/api/settings` | Bearer | UI settings object (may include nested `routing`) | `{ ok, settings, routing, chats }` |
| `PATCH` | `/api/settings/ui` | Bearer | Alias of `PATCH /api/settings` | `{ ok, settings, routing, chats }` |
| `PATCH` | `/api/settings/routing` | Bearer | Routing policy fields | `{ ok, routing }` |
| `POST` | `/api/settings/providers` | Bearer | Provider config (`name`, `provider`, `apiKey`, `endpoint`, `models`) | Creates provider and auto-fetches models if configured/local |
| `PATCH` | `/api/settings/providers/{id}` | Bearer | Partial provider fields | `{ ok, providers, modelCapabilities }` |
| `DELETE` | `/api/settings/providers/{id}` | Bearer | Path: `id` | `{ ok, providers }` |
| `POST` | `/api/settings/providers/{id}/test` | Bearer | Path: `id` | Provider connectivity check + `{ providers }` |
| `POST` | `/api/settings/providers/{id}/fetch-models` | Bearer | `{ apiKey?, endpoint? }` | Discovered model list |
| `GET` | `/api/oauth/connections` | Bearer | None | `{ ok, connections }` |
| `POST` | `/api/oauth/{id}/start` | Bearer | Path: `id` | Starts OAuth flow targeting `127.0.0.1:<port>` |
| `POST` | `/api/oauth/{id}/disconnect` | Bearer | Path: `id` | Clears stored token & marks disconnected; `{ ok, connections }` |
| `POST` | `/api/oauth/{id}/manual` | Bearer | `{ token, handle? }` | Stores manual token; `{ ok, connections }` |
| `GET` | `/api/oauth/callback` | Public | Query: `state`, `code`/`error` | HTML callback page; consumes pending in-memory `state` |

### Lifecycle Hooks

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/hooks` | Bearer | None | Saved lifecycle hooks |
| `POST` | `/api/hooks` | Bearer | Hook definition | `201 Created`; `{ ok, hook, hooks }` |
| `PUT` | `/api/hooks` | Bearer | Full replacement hooks array | `{ ok, hooks }` |
| `PATCH` | `/api/hooks/{id}` | Bearer | Partial hook fields (`id` immutable) | `{ ok, hook, hooks }` |
| `DELETE` | `/api/hooks/{id}` | Bearer | Path: `id` | `{ ok, deleted, hooks }` |

### Shell / PowerShell Terminal

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/powershell/tabs` | Bearer | None | `{ ok, tabs, shellInfo: { exe, version } }` |
| `POST` | `/api/powershell/tabs` | Bearer | `{ title?, cwd? }` | `201 Created`; `{ ok, tab, tabs }` |
| `DELETE` | `/api/powershell/tabs/{id}` | Bearer | Path: `id` | `{ ok, deleted, tabs }` |
| `POST` | `/api/powershell/tabs/{id}/clear` | Bearer | Path: `id` | `{ ok, tab }` |
| `POST` | `/api/powershell/run` | Bearer | `{ tabId?, command, cwd?, chatId?, workspacePath?, permissionLevel?, interactiveTab?, timeoutMs? }` | Enforces `PermissionLevel`; clamps caller-supplied `full` to `standard` when `chatId` is omitted and `interactiveTab` is false; default timeout `45000 ms` |

### Git, Shadow Vault (`/api/vault/*`) & Filesystem

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/git/status` | Bearer | Query: `workspacePath` | Git status/diff or tracked Shadow Vault diff + `vaultStats` for non-Git workspaces |
| `POST` | `/api/git/tracked/clear` | Bearer | `{ workspacePath }` | Clears tracked non-Git diffs and returns reset status + `vaultStats` |
| `GET` | `/api/git/branches` | Bearer | Query: `workspacePath` | Branch list |
| `POST` | `/api/git/stage` | Bearer | `{ workspacePath, filePath, unstage? \| staged? }` | Updated Git status |
| `POST` | `/api/git/commit` | Bearer | `{ workspacePath, message, stageAll? }` | `{ ok, commitHash, summary, status }` |
| `POST` | `/api/git/checkout` | Bearer | `{ workspacePath, branch, create? }` | Updated Git status |
| `POST` | `/api/git/open` | Bearer | `{ workspacePath \| path, app? \| target? }` | Opens workspace externally (`explorer` or `vscode`/`code`) |
| `POST` | `/api/git/open-external` | Bearer | Alias of `POST /api/git/open` | Opens workspace externally |
| `GET` | `/api/vault/checkpoints` | Bearer | Query: `workspacePath` | Lists Shadow Vault checkpoints for non-Git workspace |
| `POST` | `/api/vault/checkpoints` | Bearer | `{ workspacePath, label?, chatId?, permissionLevel? }` | Rejects `sandbox` (`403`) and Git repos (`400 IS_GIT_REPO`); `{ ok, checkpoint }` |
| `GET` | `/api/vault/diff` | Bearer | Query: `workspacePath`, `checkpointId` | Diff between checkpoint and current workspace files |
| `POST` | `/api/vault/restore` | Bearer | `{ workspacePath, checkpointId, dryRun?, chatId?, permissionLevel? }` | Rejects `sandbox` and Git repos; restores snapshot (or previews with `dryRun: true`) |
| `POST` | `/api/vault/restore-file` | Bearer | `{ workspacePath, filePath, checkpointId?, chatId?, permissionLevel? }` | Rejects `sandbox` and Git repos; restores single file |
| `GET` | `/api/vault/stats` | Bearer | Query: `workspacePath` | Shadow Vault storage statistics |
| `GET` | `/api/fs/list` | Bearer | Query: `path`, `workspacePath` or `chatId` | Workspace-enforced directory listing (max 250 entries); `{ ok, path, parentPath, entries }` |
| `GET` | `/api/fs/read` | Bearer | Query: `path`, `workspacePath` or `chatId` | Workspace-enforced UTF-8 read; `{ ok, path, content }` |
| `POST` | `/api/fs/write` | Bearer | `{ path, content, workspacePath?, chatId?, permissionLevel? }` | Workspace/permission-enforced write + edit diff tracking; `{ ok, path, saved }` |

### Automations, Workflows, Webhooks & Credential Vault

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/automations` | Bearer | None | `{ ok, automations }` |
| `POST` | `/api/automations` | Bearer | `{ name?, schedule?, targetGroupie?, prompt?, enabled? }` | `{ ok, automation, automations }` |
| `PATCH` | `/api/automations/{id}` | Bearer | Partial fields | `{ ok, automation, automations }` |
| `DELETE` | `/api/automations/{id}` | Bearer | Path: `id` | `{ ok, automations }` |
| `POST` | `/api/automations/{id}/run` | Bearer | Path: `id` | Executes schedule immediately; `{ ok, automation, automations }` |
| `GET` | `/api/workflows` | Bearer | None | `{ ok, workflows, executions, runningIds }` |
| `POST` | `/api/workflows` | Bearer | Workflow JSON graph | `{ ok, workflow, workflows }` |
| `GET` | `/api/workflows/schedule-preview` | Bearer | Query: `expr` | `{ ok, expr, timezone, nextRuns }` (next 3 runs) |
| `PUT`, `PATCH` | `/api/workflows/{id}` | Bearer | Workflow JSON graph | `{ ok, workflow, workflows }` |
| `DELETE` | `/api/workflows/{id}` | Bearer | Path: `id` | `{ ok, workflows }` |
| `POST` | `/api/workflows/{id}/run` | Bearer | Optional JSON trigger payload | `{ ok, execution, workflows, executions }` |
| `POST` | `/api/workflows/{id}/stop` | Bearer | Path: `id` | `{ ok, stopped, runningIds }` |
| `GET` | `/api/workflows/{id}/executions` | Bearer | Path: `id` | `{ ok, executions }` |
| `DELETE` | `/api/workflows/{id}/executions` | Bearer | Path: `id` | `{ ok, executions: [] }` |
| `GET`, `POST` | `/api/webhooks/{id}` | Public (workflow webhook gate) | Headers + raw body (`POST`) or query params (`GET`) | Runs `verify_webhook_request` then triggers workflow; `{ ok, workflow, execution }` |
| `GET` | `/api/credentials` | Bearer | None | Masked public credential list (`encrypted: true`, never plaintext) |
| `POST` | `/api/credentials` | Bearer | `{ name, kind, ... }` (`bearer_token`, `api_key_header`, `basic_auth`, `custom_headers`, `secret_text`) | Encrypts with DPAPI / AES-256-GCM; `{ ok, credential, credentials }` |
| `PUT`, `PATCH` | `/api/credentials/{id}` | Bearer | Updated credential fields | `{ ok, credential, credentials }` |
| `DELETE` | `/api/credentials/{id}` | Bearer | Path: `id` | `{ ok, credentials }` |

### Goals, Plans & Tasks

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/goals` | Bearer | None | `{ ok, goals }` |
| `POST` | `/api/goals` | Bearer | `{ title?, description?, status?, ... }` | `{ ok, goal, goals }` |
| `PATCH` | `/api/goals/{id}` | Bearer | Partial fields | `{ ok, goal, goals }` |
| `DELETE` | `/api/goals/{id}` | Bearer | Path: `id` | `{ ok, goals }` |
| `GET` | `/api/plans` | Bearer | None | `{ ok, plans }` |
| `POST` | `/api/plans` | Bearer | `{ title?, summary?, status?, steps?, ... }` | `{ ok, plan, plans }` |
| `PATCH` | `/api/plans/{id}` | Bearer | Partial fields | `{ ok, plan, plans }` |
| `DELETE` | `/api/plans/{id}` | Bearer | Path: `id` | `{ ok, plans }` |
| `GET` | `/api/tasks` | Bearer | None | `{ ok, tasks }` |
| `POST` | `/api/tasks` | Bearer | `{ title?, description?, status?, priority?, chatId?, ... }` | Prunes stale completed tasks when all done; `{ ok, task, tasks }` |
| `PATCH` | `/api/tasks/{id}` | Bearer | Partial fields | `{ ok, task, tasks }` |
| `DELETE` | `/api/tasks/{id}` | Bearer | Path: `id` | `{ ok, tasks }` |

### Plugins, Skills & MCP Servers

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/plugins` | Bearer | None | Non-skill, non-MCP plugins |
| `POST` | `/api/plugins` | Bearer | Plugin definition | Installs/creates plugin |
| `POST` | `/api/plugins/install` | Bearer | Alias of `POST /api/plugins` | Installs/creates plugin |
| `PATCH` | `/api/plugins/{id}` | Bearer | Partial fields | Updated plugin |
| `DELETE` | `/api/plugins/{id}` | Bearer | Path: `id` | Removes plugin |
| `GET` | `/api/skills` | Bearer | None | Installed skills |
| `POST` | `/api/skills` | Bearer | Skill definition | Saves skill |
| `DELETE` | `/api/skills/{id}` | Bearer | Path: `id` | Deletes skill |
| `POST` | `/api/skills/scan` | Bearer | `{ name?, content \| instructions }` | Skill Guard result `{ ok, guard: { ok, name, safe, riskLevel, findings } }` |
| `GET` | `/api/mcp/servers` | Bearer | None | MCP server list (shares handler with `GET /api/plugins`) |
| `POST` | `/api/mcp/servers` | Bearer | MCP server config (`name`, `transport`, `url`/`command`, etc.) | Creates MCP server |
| `POST` | `/api/mcp/import` | Bearer | `{ mcpServers: { ... } }` or `{ json: "..." }` | `{ ok, importedCount, imported, skipped, servers }` |
| `PUT`, `PATCH` | `/api/mcp/servers/{id}` | Bearer | Partial MCP server fields | Resets pool entry if needed; `{ ok, server, servers }` |
| `DELETE` | `/api/mcp/servers/{id}` | Bearer | Path: `id` | Deletes MCP server |
| `POST` | `/api/mcp/servers/{id}/connect` | Bearer | Path: `id` | Lists tools via pool; `{ ok, connected, latencyMs, tools, server }` |
| `POST` | `/api/mcp/servers/{id}/disconnect` | Bearer | Path: `id` | Resets pool entry and marks `disconnected`; `{ ok, server }` |
| `POST` | `/api/mcp/servers/{id}/call` | Bearer | Tool name & arguments | Invokes MCP tool via pool |
| `GET` | `/api/mcp/pool` | Bearer | None | Active pooled MCP connections |
| `POST` | `/api/mcp/pool/reset` | Bearer | Optional server filter | Resets pooled MCP connections |

### Documents, Uploads & Web Search

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `POST` | `/api/docs/generate` | Bearer | `{ kind \| format, title?, content? \| sections? }` | Generates document under `artifacts/` |
| `POST` | `/api/docs/create` | Bearer | Alias of `POST /api/docs/generate` | Generates document under `artifacts/` |
| `GET` | `/api/docs/{filename}` | Bearer or `?token=` (non-HTML/SVG only) | Path: `filename` | Serves artifact or temp screenshot with strict CSP & `X-Content-Type-Options: nosniff` |
| `POST` | `/api/uploads` | Bearer | `{ dataUrl }` (base64 image) | `{ ok, filename, filePath, url, sizeBytes }` |
| `GET` | `/api/web-search` | Bearer | Query: `q` (or `query`), `limit?`, `deep\|fetchTop?` | Search results JSON |
| `POST` | `/api/web-search` | Bearer | `{ query \| q, limit?, fetchTop\|deep? }` | Search results JSON |

### Browser Automation & Computer Use

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/browser/state` | Bearer | Query: `tabId?` | Browser tab state JSON |
| `GET` | `/api/browser/stream` | Bearer or `?token=` | Query: `tabId?`, `fps?` (1–15, default 10) | SSE stream emitting `frame` and `state` events |
| `POST` | `/api/browser/navigate` | Bearer | `{ url, tabId?, headless? }` | Updated browser tab state |
| `POST` | `/api/browser/action` | Bearer | Action payload (`click`, `type`, etc.) | Updated browser state |
| `GET` | `/api/browser/dom` | Bearer | Query: `tabId?`, `maxElements?` (5–120, default 45) | Interactive DOM elements |
| `GET` | `/api/browser/snapshot` | Bearer | Query: `tabId?`, `maxRefs?` (10–200, default 80) | Accessibility tree snapshot & refs |
| `GET` | `/api/browser/network` | Bearer | Query: `tabId?`, `limit?` (default 120) | Recent network and console entries |
| `GET` | `/api/browser/discover` | Bearer | None | Discovered local browsers / CDP endpoints |
| `POST` | `/api/browser/launch-local` | Bearer | `{ browser?, port?, url?, headless?, attach? }` | Launches and optionally attaches local browser |
| `POST` | `/api/browser/config` | Bearer | `{ headless?, agentControl?, mode?, cdpUrl?, cdpPort?, activeUrl? }` | Updated browser config |
| `POST` | `/api/browser/close` | Bearer | Optional `{ tabId? }` | Closes specified tab or browser session |
| `GET` | `/api/computer/windows` | Bearer | None | Open desktop windows list |
| `POST` | `/api/computer/screenshot` | Bearer | None | Captures desktop screenshot into `artifacts/` |

### Messaging Connectors & Mobile Companion

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/connectors` | Bearer | None | `{ ok, connectors, apiPort }` |
| `POST` | `/api/connectors` | Bearer | Connector config (`enabled`, `config`, etc.) | `201 Created`; `{ ok, connector, pairingPayload, connectors }` |
| `PUT`, `PATCH` | `/api/connectors/{id}` | Bearer | Updated connector config | Starts or stops background task based on `enabled` |
| `DELETE` | `/api/connectors/{id}` | Bearer | Path: `id` | `{ ok, deleted, connectors }` |
| `POST` | `/api/connectors/{id}/start` | Bearer | Path: `id` | Starts connector runtime |
| `POST` | `/api/connectors/{id}/stop` | Bearer | Path: `id` | Stops connector runtime |
| `POST` | `/api/connectors/{id}/test` | Bearer | Path: `id` | Tests connector credentials/reachability |
| `POST` | `/api/connectors/slack/{id}/webhook` | Public (`X-Slack-Signature`) | Slack Events API body + `X-Slack-Request-Timestamp` | Supports `url_verification` challenge and message dispatch |
| `POST` | `/api/connectors/discord/{id}/webhook` | Public (`X-Zeto-Connector-Secret`) | `{ senderId, senderName?, channelId?, text }` | Constant-time verified against `verifyToken`; `{ ok, reply }` |
| `POST` | `/api/connectors/line/{id}/webhook` | Public (`X-Line-Signature`) | LINE Messaging API JSON body | Fail-closed Base64 HMAC-SHA256 verified against `channelSecret`; free `replyToken` `/message/reply` only |
| `POST` | `/api/connectors/mattermost/{id}/webhook` | Public (`webhookToken`) | Form-urlencoded or JSON payload with `token` | Fail-closed token check; ignores `bot_id` and self replies |
| `GET` | `/api/mobile/status` | Public (mobile Bearer token) | Paired device `Authorization: Bearer <token>` | `{ ok, app, version, os, device, assistant, chats, workflowsCount, runningBackgroundRuns }` |
| `POST` | `/api/mobile/command` | Public (mobile Bearer token) | `{ message \| text, chatId? }` | Dispatches message to assistant/chat; `{ ok, reply }` |

### My Org, Finance & Governance (WGO)

| Method | Path | Auth | Request / Query Highlights | Response Highlights |
| --- | --- | --- | --- | --- |
| `GET` | `/api/org` | Bearer | None | Organization hierarchy nodes and metadata |
| `PUT` | `/api/org` | Bearer | `{ nodes }` (1–200 nodes, single root, max depth 8, valid tiers, `sandbox`/`standard` perms only, cycle-checked) | Saved org tree + syncs workspace folders |
| `GET` | `/api/org/plugins-mcp` | Bearer | None | Available installed Plugins & MCP servers plus `includedIds` pool |
| `PUT` | `/api/org/plugins-mcp` | Bearer | `{ includedIds }` | Saves org pool, enforces top-down BFS subset hierarchy, broadcasts update |
| `GET` | `/api/org/settings` | Bearer | None | My Org settings (`defaultWorkspaceName`, `defaultWorkspacePath`, `compactSizeTokens`, `autoApproveRecruit`, `autoApproveFire`, clamped permission) |
| `PUT` | `/api/org/settings` | Bearer | `{ settings }` | Saves settings and syncs `RULEBOOK.md` & employee record folders |
| `GET` | `/api/org/rulebook` | Bearer | None | Rule Book Markdown (`RULEBOOK.md`), resolved paths, and employee folder list |
| `PUT` | `/api/org/rulebook` | Bearer | `{ content }` (max 32k chars) | Saves Rule Book to KV and `<Workspace Root>/RULEBOOK.md` |
| `GET` | `/api/org/ceo-chat` | Bearer | None | Single canonical unnamed CEO chat (`{ chatId, chat }`) |
| `GET` | `/api/org/ceo-requests` | Bearer | None | Pending & reviewed Manager-to-CEO employee hire reports (`my_org_ceo_inbox_v1`) |
| `POST` | `/api/org/brief` | Bearer | `{ task }` | Sends message to the single canonical CEO chat (reuses history with sliding context) |
| `GET` | `/api/org/wgo` | Bearer | None | "What's Going On" governance digest |
| `GET` | `/api/org/finance` | Bearer | None | Finance entries, categories, and summary |
| `POST` | `/api/org/finance` | Bearer | Finance entry JSON | Adds entry (max 500 entries) |
| `POST` | `/api/org/finance/categories` | Bearer | Category name JSON | Adds custom finance category (max 60) |
| `DELETE` | `/api/org/finance/{id}` | Bearer | Path: `id` | Deletes finance entry |
| `GET` | `/api/org/proposals` | Bearer | None | Governance proposals (max 120) |
| `POST` | `/api/org/proposals` | Bearer | Proposal JSON (`agent_addition`, `agent_deletion`, `agent_change`, `payment`, `rules_change`, `promo`, `marketing`) | Creates pending proposal |
| `POST` | `/api/org/proposals/{id}/decide` | Bearer | Decision payload | Approves/rejects proposal |

---

## Tauri v2 IPC Commands

All 18 native IPC commands registered in `src-tauri/src/lib.rs`:

### Runtime & Window Management

| Command | Arguments | Returns | Notes |
| --- | --- | --- | --- |
| `get_api_connection_info` | None | `{ port, token, baseUrl }` | Waits up to 12 seconds for the embedded Axum server to finish binding. |
| `window_minimize` | None | `()` | Minimizes calling webview window. |
| `window_toggle_maximize` | None | `bool` | Toggles maximize state; returns new `is_maximized` boolean. |
| `window_is_maximized` | None | `bool` | Current maximize state of calling window. |
| `window_close` | None | `()` | Closes associated `inapp-browser-*` child webviews and window; exits process if `main`. |
| `open_agent_popup_window` | `chat_id: String`, `title: String` | `{ ok, label, focused }` | Focuses existing `agent-popup-*` window or opens an independent top-level `540×700` window loading `index.html?popupChat=<chat_id>`. |

### In-App Browser Child Webviews

Child webviews use labels prefixed with `inapp-browser-`. On Windows, WebView2 stores profile data in `<LocalDataDir>/Zeto/inapp-browser-profile` with CDP port `9230` (falling back to a default environment if WebView2 conflicts).

| Command | Arguments | Returns | Notes |
| --- | --- | --- | --- |
| `inapp_browser_sync` | `tab_id`, `visible`, `x`, `y`, `width`, `height`, `url?` | `{ ok, visible, created?, url? }` | Creates, positions, sizes, shows, or hides the child webview for `tab_id` (hides all if `visible` is false or dimensions `< 40`). |
| `inapp_browser_navigate` | `tab_id`, `url`, `x`, `y`, `width`, `height` | `{ ok, url, visible? }` | Normalizes bare domains to `https://` and search terms to Google search, then navigates or spawns tab. |
| `inapp_browser_nav` | `tab_id`, `action` (`"back" \| "forward" \| "reload"`) | `()` | Runs browser history/reload navigation on the tab webview. |
| `inapp_browser_close` | `tab_id` | `()` | Closes and disposes the child webview for `tab_id`. |
| `inapp_browser_hide_all` | None | `()` | Hides all `inapp-browser-*` child webviews owned by the calling window. |
| `inapp_browser_url` | `tab_id` | `{ ok, exists, url }` | Reads current URL of `tab_id` if open. |
| `inapp_browser_set_agent_lock` | `tab_id`, `locked: bool` | `()` | Injects or removes the visual cyan lock overlay and agent cursor element. |
| `inapp_browser_move_cursor` | `tab_id`, `x?`, `y?`, `selector?`, `text?`, `clicking?`, `perform_click?` | `()` | Animates the injected agent cursor to coordinates or DOM target, optionally playing a ripple and dispatching pointer/mouse click events. |

### Auto-Updater (`updater_*`)

Desktop builds resolve the signing public key from `ZETO_UPDATER_PUBKEY` (runtime or compile-time `option_env!`) or `plugins.updater.pubkey` in `tauri.conf.json`. Endpoints resolve from `ZETO_UPDATER_ENDPOINT` (comma-separated), `plugins.updater.endpoints`, or default to `https://github.com/zetbros/zeto/releases/latest/download/latest.json`. Remote endpoints must use `https://` (loopback `127.0.0.1` / `localhost` allowed for testing).

| Command | Arguments | Returns | Notes |
| --- | --- | --- | --- |
| `updater_get_status` | None | `{ ok, supported, currentVersion, configured, pubkeyConfigured, fromTauriConf?, endpoints }` | Reports whether updater is supported and has a public signing key configured. |
| `updater_check` | None | `{ ok, configured, available, currentVersion, version?, date?, body?, endpoints?, message? }` | Returns `configured: false` with setup instructions if no signing key is present; otherwise queries update endpoints. |
| `updater_download_and_install` | None | `{ ok, installed, version?, message? }` | Downloads and installs update while emitting `zeto:updater-progress` events (`phase`: `"downloading"`, `"installing"`, `"ready"`, with `percent`, `downloaded`, `total`). |
| `updater_restart` | None | `()` | Calls `app.restart()` to relaunch into the installed version (desktop only). |
