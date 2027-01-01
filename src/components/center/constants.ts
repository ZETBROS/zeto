import type { ExecutionMode, PermissionLevel } from "../../types";
import type { SlashEntry } from "./types";

export const MODES: readonly {
  readonly id: ExecutionMode;
  readonly label: string;
  readonly slash: string;
  readonly description: string;
}[] = [
  { id: "goal", label: "Goal", slash: "/goal", description: "Autonomous end-to-end execution with verification." },
  { id: "plan", label: "Plan", slash: "/plan", description: "Design step-by-step plan before touching files." },
  { id: "compact", label: "Compact", slash: "/compact", description: "Summarize thread context to stay lean and fast." },
  { id: "task", label: "Task", slash: "/task", description: "Direct single-turn or focused coding execution." },
];

export const SLASH_ENTRIES: readonly SlashEntry[] = [
  ...MODES.map((m) => ({ kind: "mode" as const, ...m })),
  {
    kind: "action" as const,
    id: "canvas",
    label: "Canvas",
    slash: "/canvas",
    description: "Open an inline canvas beside the composer.",
  },
  {
    kind: "command" as const,
    id: "schedule",
    label: "Schedule",
    slash: "/schedule",
    description: "Set a timer with an alert message or a recurring schedule (e.g. /schedule in 1 min stretch).",
  },
  {
    kind: "command" as const,
    id: "btw",
    label: "BTW",
    slash: "/btw",
    description: "Ask an instant side question without affecting chat history.",
  },
];

export const NEW_CHAT_GREETINGS: readonly {
  readonly headline: string;
  readonly subline: string;
}[] = [
  { headline: "The workbench is hot.", subline: "Point me at the problem." },
  { headline: "All terminals green.", subline: "What are we shipping today?" },
  { headline: "Fresh canvas, zero noise.", subline: "Drop a prompt and let's cook." },
  { headline: "Shells open. Engines idling.", subline: "Give me the target." },
  { headline: "Ready when you are.", subline: "Big build or quick surgical fix?" },
  { headline: "Clean branch, sharp focus.", subline: "Tell me what needs to exist." },
  { headline: "Tools primed and listening.", subline: "Say the word and we move." },
  { headline: "Everything's wired in.", subline: "Where do we start?" },
  { headline: "Quiet room, loud ideas.", subline: "Lay out the mission." },
  { headline: "Loaded and standing by.", subline: "What's first on the board?" },
];

export const PERMISSION_LEVELS: readonly {
  readonly id: PermissionLevel;
  readonly label: string;
  readonly description: string;
}[] = [
  {
    id: "sandbox",
    label: "Sandbox",
    description: "Read-only workspace and browser. No edits or actions.",
  },
  {
    id: "standard",
    label: "Standard",
    description: "Edit workspace, full browser, read-only desktop.",
  },
  {
    id: "full",
    label: "Full access",
    description: "Unrestricted PC, shell, browser, and desktop control.",
  },
];

export const ENV_OPTIONS = [
  {
    value: "local",
    label: "Local",
    description: "Run directly inside your active Groupie folder.",
  },
  {
    value: "worktree",
    label: "Worktree",
    description: "Run inside an isolated Git worktree without touching main.",
  },
] as const;

export const MCP_TRANSPORT_OPTIONS = [
  { value: "stdio", label: "stdio (Local Process)", description: "Spawn a local command over JSON-RPC 2.0 stdin/stdout." },
  { value: "http", label: "Streamable HTTP", description: "Connect to a remote or local HTTP JSON-RPC MCP endpoint." },
  { value: "sse", label: "HTTP + SSE", description: "Connect to a legacy Server-Sent Events MCP endpoint." },
] as const;

export const PLUGIN_INSTALL_MODES = [
  { value: "scaffold", label: "Create Starter Plugin", description: "Scaffold a signed zet-plugin.json + index.mjs inside plugins/." },
  { value: "local", label: "Install Local Folder", description: "Register an existing plugin directory from disk." },
  { value: "npm", label: "NPM Metadata", description: "Register an npm package entry safely without running scripts." },
] as const;

export const ISOLATION_OPTIONS = [
  { value: "isolated", label: "Isolated (Child Process)", description: "Runs plugin code in a sandboxed Node child process." },
  { value: "in-process", label: "In-process", description: "Runs directly inside the local operator runtime." },
] as const;

export const DEFAULT_CAPABILITIES_CATALOG = [
  "fs:read",
  "fs:write",
  "network:https",
  "process:exec",
  "browser",
  "desktop",
] as const;

export const MCP_IMPORT_PLACEHOLDER = `{
  "mcpServers": {
    "filesystem": {
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-filesystem", "/path/to/workspace"]
    }
  }
}`;

export const INITIAL_EXPANDED_TRACES: Readonly<Record<string, boolean>> = {
  "m-2": true,
  "m-init-1": false,
};
