# Zeto User Guide

Welcome to **Zeto** (by ZetBros) — your local-first AI assistant, workspace orchestrator, and visual automation studio. Zeto works fully on your machine with no mandatory cloud login.

---

## 1. First-Run Default Folder Setup

When you launch Zeto for the first time, the **Choose Default Chat Folder** dialog appears:

1. Click **Browse** to select a local folder using your system picker, or paste a folder path directly.
2. Click **Save & Continue** to make that folder the default working directory for every new standalone chat.
3. Prefer to decide later? Click **Use system home** (or the close button) to start in your operating system home directory.

You can update your default chat folder anytime inside **Settings → Account**.

---

## 2. Connecting Model API Keys or Local Ollama

Zeto does not bundle or hardcode remote model subscriptions. You connect the providers you choose under **Settings → Model API Keys**:

### Cloud API Providers
1. Open **Settings** (`Ctrl+,` / `Cmd+,` or the Settings button in the left sidebar).
2. Select **Model API Keys**.
3. Edit one of the pre-seeded slots (**Anthropic Claude API**, **OpenAI API**, **Google Gemini API**, **DeepSeek API**, **xAI Grok API**) or click to add a custom provider entry.
4. Enter your **API Key** (and customize the endpoint URL if needed). Keys are encrypted immediately using your OS credential store (Windows DPAPI, macOS Keychain, or Linux Secret Service).
5. Click **Fetch Models** to pull the live list of available models directly from that provider's endpoint, select the ones you want to use, and save.
6. Run **Test** to verify connectivity and latency.

### Local Models (Ollama / OpenAI-Compatible)
1. Start Ollama (or any OpenAI-compatible local server) on your machine.
2. In **Settings → Model API Keys**, locate the **Local** provider slot (defaults to `http://127.0.0.1:11434/v1`). No API key is required.
3. Click **Fetch Models** to detect your locally installed models and select them for chat, coding, or automation tasks.

> **Tip:** Once providers are connected, pick your preferred model and reasoning effort directly in the chat composer or assign default models for the Head Agent, coding, vision, and fallback roles. See [MODELS.md](./MODELS.md) for published benchmarks, pricing, tokens/sec, and local VRAM tiers.

---

## 3. Chats, Execution Modes & Groupies

### Navigating Chats
- **Assistant (Head Agent):** Your persistent personal assistant thread with profile/preference memory, voice call mode, and cross-workspace awareness.
- **Standalone Chats:** Quick conversations started in your Default Chat Folder. Pin favorites or organize them into Groupies later.
- **Popup Chat Windows:** Pop any agent/chat thread into its own independent desktop window so you can keep working even when the main Zeto window is minimized.
- **Search & Fork:** Search across past session history or fork any conversation to explore an alternative direction without altering the original thread.
- **Archived Chats:** Clean up old threads via archive and restore or permanently delete them in **Settings → Archived**.

### Execution Modes & Permissions
Inside each chat, choose:
- **Mode:** `Task` (step-by-step todos for multi-item requests), `Plan` (drafts an approval plan before making changes), `Goal` (autonomous multi-turn goal execution with verification), or `Compact` (concise, summarized responses).
- **Permission Level:**
  - **Sandbox** — Read-only inside the active workspace; safe for inspection and planning.
  - **Standard** — Full file, shell, git, document, and browser access inside the active workspace; blocks out-of-workspace mutations and desktop mouse/keyboard control.
  - **Full access** — Unrestricted local file, shell, browser, and desktop control.

### Project Instructions
Put `ZETO.md` or `AGENTS.md` in your workspace folder to tell Zeto how to work in that project. You can use both: where they disagree `ZETO.md` wins, and if a size limit forces a cut, `AGENTS.md` is cut first. Root files apply to every turn and to sub-agents; a file in a subfolder is picked up once the agent works there. Files are limited to 32 KB each (64 KB per turn; longer content is cut with a note), must be UTF-8 text, and can never change the permission level or approve anything. Nothing is loaded when no workspace is selected, or when the workspace is your whole home folder or a drive root. The Main Assistant only coordinates and does not load them itself; its sub-agents do.

### Long Turns, Retries and Stopping
- A turn stops after 60 tool rounds (30 for sub-agents, 8 on voice calls) with a closing summary; send another message to continue. The limits can be changed with the `maxToolRounds` and `maxSubAgentToolRounds` settings (4–200).
- If the model keeps repeating the same call with the same result, Zeto warns it and then ends the tool loop.
- A busy or rate-limited provider is retried automatically (you will see a step such as "Rate limited, retrying in 4s (2/4)").
- **Stop** ends the turn before the next tool or round.
- If something fails part-way through, the reply so far and the steps already run are kept, with the reason at the end. Send another message to carry on from there.
- A very long turn that outgrows the model's context has its older tool output trimmed and is retried once. If it still does not fit, compact or start a new chat.
- A reply marked **Cut off** reached the model's output limit; ask it to continue.

### Groupies (Project Workspaces)
**Groupies** group related chats around a single project folder:
1. Click **New Groupie** in the left sidebar (or from the title bar menu).
2. Give the Groupie a name, description, and **Workspace Path** on disk.
3. Configure **Memory Mode**:
   - **Default** — Shares memories across all chats in the Groupie.
   - **Individual** — Keeps each chat's memory isolated while still sharing workspace instructions and source files.
4. Add **Agent Instructions**, **Shared Memories**, and **Source Files** to give every chat inside that project consistent context.
5. Drag or move standalone chats into a Groupie, or pin frequently used Groupies to the top of the sidebar.

---

## 4. Right Workbench Tabs

Toggle the Right Workbench anytime with `Ctrl+J` / `Cmd+J`, maximize it for focused inspection, or click **+** to open a new tab. Workbench tabs are persisted per chat thread:

- **Diff:** Reviews Git changes or **Shadow Vault** tracked changes (for non-Git folders), with per-file staging (Git), revert controls, and inline comment-to-chat feedback.
- **Files:** Browse directories and read or edit files inside the active workspace.
- **Shell (PowerShell / POSIX):** Persistent terminal tabs (`pwsh.exe` / `powershell.exe` on Windows, `$SHELL` / `zsh` / `bash` / `sh` on macOS & Linux) with clear/create/close tab controls and permission enforcement.
- **Browser:** Native embedded in-app browser webview with address bar, back/forward/reload, and multi-tab browsing. When an agent takes control, a glowing lock frame and animated pointer show live actions; click to take back control anytime.
- **Canvas:** Interactive preview and code editor for generated artifacts (HTML, SVG, Markdown, code, PDF, DOCX, XLSX, CSV, PPTX, and visual exports).
- **Sub-Agent Inspector:** Inspect live progress, steps, messages, and compact completion summaries for delegated sub-agents.
- **Work Item Inspector:** View and edit linked **Goals**, **Plans** (including Approve / Request Changes), **Tasks**, and **Schedules** without leaving your chat.

---

## 5. Using the Diff Viewer & Shadow Vault History

Whether your folder uses Git or not, the **Diff** tab keeps edits transparent:

- **Inline & Word-Level Highlighting:** Changed blocks display syntax-highlighted lines with added/removed segments emphasized at the word level. Unchanged stretches fold automatically into expandable gaps (`⋯ N unchanged lines omitted ⋯`).
- **Send Comment to Chat:** Leave feedback on any changed file directly from the viewer to send targeted revision instructions back into the active conversation.
- **Git Workspaces:** View staged/unstaged status, switch branches, stage/unstage files, and commit directly from the panel.
- **Non-Git Workspaces (Shadow Vault):** Zeto automatically tracks edits and saves checkpoints after turns and shell commands. In the **Shadow Vault** history list:
  - Click **Snapshot** to create a manual named checkpoint.
  - Click **Restore** once to run a safe **dry-run preview** showing how many files will be restored or removed, then click **Confirm** (Zeto automatically saves a safety backup first).
  - See [SHADOW-VAULT.md](./SHADOW-VAULT.md) for full technical details.

---

## 6. Voice Typing & Call Mode

- **Voice Typing:** Use the microphone control in the composer to dictate prompts directly into any chat input.
- **Assistant Call Mode:** Open the Head Assistant and launch **Call Mode** for a live, hands-free voice conversation:
  - Zeto opens a dedicated call session seeded with recent conversation context.
  - Speak naturally — utterances stream directly to the assistant while live captions and spoken replies play back using the local text-to-speech engine (install/check voices anytime via the voice status controls).
  - Mute/unmute your microphone, toggle the live **Transcript** panel, or interrupt and end the call at any time; the call cleanly preserves its context with the main assistant thread.

---

## 7. My Org & WGO (What's Going On)

### My Org
Build and supervise a structured virtual organization of AI employees and workers across five tabs:

- **Org Chart:** Visual hierarchy rooted at a **CEO** node with departments, managers, specialists, workers, and reviewers. Click any node to edit employee name, title, role, tier, model, reasoning effort, permissions (**Sandbox** or **Standard** only — **Full** is disallowed inside My Org), responsibilities, and Plugins / MCP access (see [MODELS.md](./MODELS.md) for model benchmarks, pricing, speed, and `my_org_model_pricing_v1` setup).
- **CEO Chat:** One continuous unnamed conversation with the CEO using sliding context compaction configured by **Default context setup** in **My Org → Settings**. Pending approval requests appear inline as clickable cards matching **WGO**; click any card to open the full review popup with employee details, rationale, decision note, and **Approve** / **Reject** actions.
- **Rules & Rule Book:** Displays CEO oversight pillars, approval categories, and the editable **Rule Book** (`RULEBOOK.md`) alongside each employee's isolated record folder path.
- **Plugins / MCP:** Choose which installed Plugins and MCP servers are included in the My Org pool. Top-down hierarchy delegation is enforced automatically:
  - The **CEO** receives the full included pool.
  - Each lower role may only hold a subset of items granted to its **direct manager** (e.g., if the CEO holds 10 and grants 8 to a Manager, that Manager can delegate only from those 8 to direct reports).
  - Revoking access from a parent cascades downward to every descendant automatically.
  - **Runtime enforcement:** MCP tool calls (`list_mcp_servers`, `list_mcp_tools`, `call_mcp_tool`) are strictly filtered/blocked in My Org chats against each role's effective allowlist; creating or deleting MCP servers from inside My Org is blocked. Plugins share the same pool and delegation tree (plugin execution itself remains a metadata registry).
- **Settings:**
  - **Workspace name** & **Default folder** (`Browse` opens the OS folder dialog where you can select an existing folder or create a new one). Together they define `<Default folder>/<Workspace name>/`.
  - **Default context setup** (`64k`–`1M` tokens) for sliding context compaction in CEO Chat.
  - **Auto-approve: Recruit new employee** and **Auto-approve: Fire employee** toggles (when enabled, recruit/fire requests apply automatically; deleting the root CEO is always blocked).

### Record-Keeping & Hierarchical Folder Isolation
When **Default folder** is configured, Zeto creates `<Workspace Root>/RULEBOOK.md` and `employees/<role-id>/RECORDS.md` for every role (existing files are never overwritten):
- **CEO:** Can read everything under the workspace root and write to its own folder and `RULEBOOK.md`.
- **Managers:** Can read `RULEBOOK.md`, their own folder, and all descendant workers' folders beneath them; write to their own folder only.
- **Workers / Specialists / Reviewers:** Can read `RULEBOOK.md` and read/write only their own folder. Sibling, parent, `../` traversal, and prefix-collision (`wrk-1` vs `wrk-10`) access are blocked, and raw shell/PTY tools (`run_powershell`, `pty_*`) are disabled inside My Org to prevent bypassing folder isolation.

### Prompts, Browser & Tool Separation
- **Role-scoped slim prompts:** Every My Org role receives a minimal default prompt with only role-relevant org tool cues:
  - **CEO:** `org_get_status` (includes pending Manager hire reports), `org_review_employee_request` (approves `low`/`medium` roles directly, escalates `high`/`critical` roles to the operator, or rejects with feedback), `org_get_finance` (read-only), `org_propose_action`, `org_delegate_plugin_mcp`, and `list_available_models` for selecting models (`modelGuideUrl`).
  - **Finance / Accountant:** `org_get_finance` and `org_record_finance` (ledger writes are restricted strictly to Finance / Accountant roles).
  - **Managers:** `org_get_status`, `org_request_employee` (submits a complete evidence-backed hire report to the CEO inbox; direct operator `agent_addition` proposals are blocked for Managers), `org_delegate_plugin_mcp`, `org_propose_action` (non-hiring actions), and `list_available_models`.
  - **Other roles:** Their role instructions, assigned Plugins / MCP, and isolated folder paths.
- **Manager → CEO → Operator Hiring Escalation:** Managers must provide `justification` (≥20 chars), `currentWorkload`, `expectedDeliverables`, `alternativesConsidered` (≥15 chars each), `estimatedCost`, `duration`, `importance` (`low`/`medium`/`high`/`critical`), and the full `node` spec. Server-side minimum importance floors prevent downgrading sensitive roles (`executive`/`manager`/`reviewer`/`specialist` tiers, legal/finance/security/compliance/payment domains, or cost ≥`$100` → **`high`**; cost ≥`$25` or Plugins/MCP access → **`medium`**). The CEO may approve `low`/`medium` roles directly (recorded in the audit log) and **must** escalate `high`/`critical` roles to operator approval (unless **Auto-approve: Recruit new employee** is enabled), where the full Manager report and CEO note appear inside the review popup.
- **Browser access:** Allowed inside My Org when enabled in **Settings → Skills**.
- **Normal-chat separation:** Ad-hoc sub-agent spawning, normal-chat agent messaging, desktop control, memory tools, voice calls, `ask_user`, and inline UI preview tools are blocked inside My Org. Complete recruit proposals require `parentId`, `employeeName`, `title`, `role`, `tier`, `modelId`, `reasoning`, `permissionLevel` (`sandbox` or `standard`), and `responsibilities` in `payload.node`, plus optional top-level `estimated_cost`.
- **Main Assistant (MA):** Continues to support Inline Visuals (`zeto-ui`, interactive `widget`, `svg`, `html`, and `orkas` motion).

### WGO (What's Going On)
The **WGO** view gives you a real-time executive dashboard (refreshed automatically every 4 seconds):
- **Activities:** Org-only conversations plus the **CEO Approval Queue** (click any pending or decided card to inspect full details in the popup modal and approve or reject).
- **Running:** Active org employees and the tasks they are executing, with quick navigation to CEO Chat.
- **All Employees:** Roster directory with employee name, role, tier, reporting line, model, status, token/cost totals, and direct CEO chat access (non-CEO employees report via CEO).
- **Salary:** Weekly/monthly stacked cost chart combining tracked API/compute spend and Accountant payroll entries per employee.
- **Revenue:** Profit/loss overview, category spend breakdown, and Accountant ledger controls with custom categories.

---

## 8. Messenger Connectors (Free Only)

Connect Zeto to external chat apps and mobile devices from the **Messenger** view in the left sidebar. Every connector in the catalog is free (see [CONNECTORS.md](./CONNECTORS.md) for full step-by-step and AI-readable setup guides):

1. Click any platform card to open the setup popup modal:
   - **Polling (no public URL needed):** Telegram, Matrix (unencrypted rooms), Zulip, Signal (via local `signal-cli-rest-api`).
   - **Webhook (signed HTTP callbacks):** Discord (bot + relay), Slack (Events API), LINE (free `replyToken` Reply API), Mattermost (outgoing webhook).
   - **Mobile App (Android / iOS):** Generates a one-time encrypted pairing payload for remote companion control over LAN or free Tailscale.
2. Fill in the required tokens/secrets — all secret fields are encrypted inside your OS credential vault.
3. Restrict **Allowed Senders** (user IDs, usernames, or phone numbers) to lock down who can send commands.
4. Click **Create Connector**, then **Start** to begin listening or **Test** to verify connectivity. Webhook URLs are shown on saved rows and inside the Edit popup.

---

## 9. Settings Reference

Open **Settings** with `Ctrl+,` / `Cmd+,`. Toggle the left sidebar anytime with `Ctrl+B` / `Cmd+B`, and the right workbench with `Ctrl+J` / `Cmd+J`.

| Tab | What You Configure |
| --- | --- |
| **Account** | Optional local profile, unique nickname validation, **Default Chat Folder**, logout / delete account options |
| **Skills** | Toggle **Computer Use** and **Browser** skills, manage installed skills and safety settings |
| **Model API Keys** | Add, edit, delete, test, and fetch models for cloud API providers and local Ollama / OpenAI-compatible endpoints |
| **Notifications** | Enable/disable notifications on task completion or approval requests, toggle sound alerts, and configure auto-archive / auto-delete retention windows |
| **Archived** | Browse archived chats, **Restore** them to the sidebar, or permanently **Delete** them |
| **Updates & Diagnostics** | Check app version, check for signed updates, view download/install progress and restart when ready; configure local **Crash Reporting** (on/off, auto-send, custom HTTPS receiver URL), expand/inspect redacted local reports, send pending reports, or clear stored logs |

> **Need to halt everything immediately?** Use **Emergency Pause** to freeze active autonomous runs and scheduled triggers globally until you click **Resume**. See [FEATURES.md](./FEATURES.md) for the complete capability breakdown.
