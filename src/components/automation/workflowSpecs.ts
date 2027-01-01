import {
  Bell,
  Bot,
  Clock,
  Code2,
  Cpu,
  FileInput,
  FileOutput,
  GitBranch,
  GitMerge,
  Globe,
  Layers,
  Play,
  Plug,
  Radio,
  Repeat,
  Split,
  Terminal,
  Webhook,
  Zap,
} from "lucide-react";
import type { WorkflowNode, WorkflowRecord } from "../../lib/api";

export type LiveNodeStateMap = Readonly<Record<string, Readonly<Record<string, {
  readonly status: "running" | "success" | "error" | "cancelled";
  readonly durationMs?: number;
  readonly error?: string;
}>>>>;

export type DragState =
  | { kind: "node"; nodeId: string; startX: number; startY: number; origX: number; origY: number }
  | { kind: "pan"; startX: number; startY: number; origPanX: number; origPanY: number }
  | { kind: "wire"; sourceId: string; sourcePort: PortKind; curX: number; curY: number }
  | null;

export interface WirePreviewState {
  sourceId: string;
  sourcePort: PortKind;
  curX: number;
  curY: number;
}

export type NodeCategory = "trigger" | "ai" | "action" | "logic";

export interface NodeSpec {
  readonly type: WorkflowNode["type"];
  readonly label: string;
  readonly short: string;
  readonly category: NodeCategory;
  readonly icon: typeof Zap;
  readonly accent: string;
  readonly defaultConfig: Readonly<Record<string, unknown>>;
}

export const NODE_W = 228;
export const NODE_H = 74;

export const NODE_SPECS: readonly NodeSpec[] = [
  {
    type: "trigger_manual",
    label: "Manual Trigger",
    short: "Run on demand",
    category: "trigger",
    icon: Play,
    accent: "#f59e0b",
    defaultConfig: {},
  },
  {
    type: "trigger_schedule",
    label: "Schedule Trigger",
    short: "Cron or interval",
    category: "trigger",
    icon: Clock,
    accent: "#f59e0b",
    defaultConfig: { schedule: "Daily at 09:00" },
  },
  {
    type: "trigger_webhook",
    label: "Webhook Trigger",
    short: "Local HTTP POST/GET",
    category: "trigger",
    icon: Webhook,
    accent: "#f97316",
    defaultConfig: {},
  },
  {
    type: "ai_agent",
    label: "AI Agent",
    short: "Run LLM prompt",
    category: "ai",
    icon: Cpu,
    accent: "#a855f7",
    defaultConfig: {
      modelId: "",
      systemPrompt: "You are a concise automation assistant.",
      prompt: "Summarize the following input:\n{{output}}",
    },
  },
  {
    type: "http_request",
    label: "HTTP Request",
    short: "GET / POST API call",
    category: "action",
    icon: Globe,
    accent: "#0ea5e9",
    defaultConfig: {
      method: "GET",
      url: "https://httpbin.org/get",
      headersJson: "",
      body: "",
      timeoutMs: 20000,
    },
  },
  {
    type: "powershell",
    label: "PowerShell",
    short: "Execute command",
    category: "action",
    icon: Terminal,
    accent: "#14b8a6",
    defaultConfig: {
      command: "Get-Date -Format 'yyyy-MM-dd HH:mm:ss'",
      cwd: "",
      permissionLevel: "full",
    },
  },
  {
    type: "if_condition",
    label: "IF Condition",
    short: "Branch true / false",
    category: "logic",
    icon: GitBranch,
    accent: "#10b981",
    defaultConfig: {
      field: "output",
      operator: "contains",
      value: "",
    },
  },
  {
    type: "set_transform",
    label: "Set / Transform",
    short: "Map fields or text",
    category: "logic",
    icon: Layers,
    accent: "#6366f1",
    defaultConfig: {
      outputKey: "output",
      template: "{{output}}",
      fieldsJson: "",
    },
  },
  {
    type: "notify",
    label: "Notify",
    short: "Toast or wake MA",
    category: "action",
    icon: Bell,
    accent: "#ec4899",
    defaultConfig: {
      title: "Automation Update",
      message: "{{output}}",
      wakeAssistant: false,
    },
  },
  {
    type: "delay",
    label: "Wait / Delay",
    short: "Pause execution",
    category: "logic",
    icon: Clock,
    accent: "#64748b",
    defaultConfig: { seconds: 3 },
  },
  {
    type: "file_read",
    label: "Read File",
    short: "Load local file",
    category: "action",
    icon: FileInput,
    accent: "#0284c7",
    defaultConfig: { path: "" },
  },
  {
    type: "file_write",
    label: "Write File",
    short: "Save or append file",
    category: "action",
    icon: FileOutput,
    accent: "#059669",
    defaultConfig: { path: "", content: "{{output}}", append: false },
  },
  {
    type: "switch",
    label: "Switch",
    short: "Route 3 cases + default",
    category: "logic",
    icon: Split,
    accent: "#8b5cf6",
    defaultConfig: {
      field: "output",
      case1Op: "contains",
      case1Value: "",
      case2Op: "contains",
      case2Value: "",
      case3Op: "contains",
      case3Value: "",
    },
  },
  {
    type: "for_each",
    label: "For Each",
    short: "Loop array or lines",
    category: "logic",
    icon: Repeat,
    accent: "#06b6d4",
    defaultConfig: {
      arrayField: "items",
      maxItems: 25,
    },
  },
  {
    type: "merge",
    label: "Merge",
    short: "Combine upstream steps",
    category: "logic",
    icon: GitMerge,
    accent: "#14b8a6",
    defaultConfig: {},
  },
  {
    type: "code",
    label: "Code",
    short: "PowerShell / Node / Python",
    category: "action",
    icon: Code2,
    accent: "#eab308",
    defaultConfig: {
      runtime: "powershell",
      script: "$data = $env:ZETO_INPUT_JSON | ConvertFrom-Json\n@{ output = \"Processed: $($data.output)\" } | ConvertTo-Json -Compress",
      timeoutSeconds: 20,
    },
  },
  {
    type: "trigger_app_event",
    label: "App Event Trigger",
    short: "Chat, memory, hook, flow",
    category: "trigger",
    icon: Radio,
    accent: "#f97316",
    defaultConfig: {
      event: "chat_completed",
    },
  },
  {
    type: "browser_action",
    label: "Browser Action",
    short: "Navigate, read, click, type",
    category: "action",
    icon: Globe,
    accent: "#38bdf8",
    defaultConfig: {
      action: "navigate",
      url: "https://example.com",
      selector: "",
      text: "",
    },
  },
  {
    type: "run_agent",
    label: "Run Agent",
    short: "Dispatch to Zeto agent",
    category: "ai",
    icon: Bot,
    accent: "#c084fc",
    defaultConfig: {
      chatId: "head-assistant",
      prompt: "Analyze this input:\n{{output}}",
      permissionLevel: "sandbox",
    },
  },
  {
    type: "mcp_tool",
    label: "MCP Tool",
    short: "Call configured MCP server",
    category: "action",
    icon: Plug,
    accent: "#2dd4bf",
    defaultConfig: {
      serverId: "",
      toolName: "",
      argsJson: "{}",
    },
  },
];

export const SPEC_MAP = new Map<WorkflowNode["type"], NodeSpec>(
  NODE_SPECS.map((s) => [s.type, s]),
);

export const SCHEDULE_PRESETS = [
  "Every 5 minutes",
  "Every 15 minutes",
  "Hourly",
  "Daily at 09:00",
  "0 9 * * 1-5",
] as const;

export const IF_OPERATORS = [
  { value: "contains", label: "Contains" },
  { value: "not_contains", label: "Does not contain" },
  { value: "starts_with", label: "Starts with" },
  { value: "ends_with", label: "Ends with" },
  { value: "equals", label: "Equals" },
  { value: "not_equals", label: "Not equals" },
  { value: "regex", label: "Matches regex" },
  { value: "gt", label: "Greater than (>)" },
  { value: "lt", label: "Less than (<)" },
  { value: "not_empty", label: "Is not empty" },
  { value: "is_empty", label: "Is empty" },
] as const;

export function uid(prefix: string): string {
  return `${prefix}-${Date.now().toString(36)}-${Math.random().toString(16).slice(2, 6)}`;
}

export function makeTemplateWorkflow(kind: "blank" | "web_check" | "webhook_ai" | "sys_health"): WorkflowRecord {
  const id = uid("wf");
  if (kind === "web_check") {
    const t = uid("n");
    const h = uid("n");
    const c = uid("n");
    const n1 = uid("n");
    return {
      id,
      name: "Scheduled Web Check",
      description: "Fetch a URL on a schedule, check response, and notify.",
      active: false,
      nodes: [
        { id: t, type: "trigger_schedule", label: "Every 15 min", x: 60, y: 180, config: { schedule: "Every 15 minutes" } },
        { id: h, type: "http_request", label: "Check Endpoint", x: 350, y: 180, config: { method: "GET", url: "https://httpbin.org/status/200", headersJson: "", body: "", timeoutMs: 15000 } },
        { id: c, type: "if_condition", label: "Status is 200?", x: 640, y: 180, config: { field: "status", operator: "equals", value: "200" } },
        { id: n1, type: "notify", label: "Send Alert", x: 940, y: 110, config: { title: "Endpoint OK", message: "HTTP {{status}} from {{url}}", wakeAssistant: false } },
      ],
      edges: [
        { id: uid("e"), source: t, sourcePort: "out", target: h },
        { id: uid("e"), source: h, sourcePort: "out", target: c },
        { id: uid("e"), source: c, sourcePort: "true", target: n1 },
      ],
    };
  }
  if (kind === "webhook_ai") {
    const t = uid("n");
    const ai = uid("n");
    const nt = uid("n");
    return {
      id,
      name: "Webhook → AI Triage → Notify",
      description: "Receive webhook JSON, summarize with AI, and send a notification.",
      active: false,
      nodes: [
        { id: t, type: "trigger_webhook", label: "Incoming Webhook", x: 60, y: 170, config: {} },
        { id: ai, type: "ai_agent", label: "Summarize Payload", x: 360, y: 170, config: { modelId: "", systemPrompt: "Summarize the incoming webhook into a single actionable message.", prompt: "Payload:\n{{json}}" } },
        { id: nt, type: "notify", label: "Notify", x: 660, y: 170, config: { title: "Webhook triage summary", message: "{{output}}", wakeAssistant: false } },
      ],
      edges: [
        { id: uid("e"), source: t, sourcePort: "out", target: ai },
        { id: uid("e"), source: ai, sourcePort: "out", target: nt },
      ],
    };
  }
  if (kind === "sys_health") {
    const t = uid("n");
    const ps = uid("n");
    const tr = uid("n");
    const nt = uid("n");
    return {
      id,
      name: "System Health Check",
      description: "Run a PowerShell disk/memory snapshot and notify.",
      active: false,
      nodes: [
        { id: t, type: "trigger_manual", label: "Manual Run", x: 60, y: 170, config: {} },
        { id: ps, type: "powershell", label: "Check Disk & OS", x: 350, y: 170, config: { command: "Get-PSDrive -PSProvider FileSystem | Select-Object Name,@{N='FreeGB';E={[math]::Round($_.Free/1GB,1)}} | Format-Table -AutoSize", cwd: "", permissionLevel: "sandbox" } },
        { id: tr, type: "set_transform", label: "Format Report", x: 640, y: 170, config: { outputKey: "output", template: "System snapshot:\n{{output}}", fieldsJson: "" } },
        { id: nt, type: "notify", label: "Notify Result", x: 930, y: 170, config: { title: "System Health", message: "{{output}}", wakeAssistant: false } },
      ],
      edges: [
        { id: uid("e"), source: t, sourcePort: "out", target: ps },
        { id: uid("e"), source: ps, sourcePort: "out", target: tr },
        { id: uid("e"), source: tr, sourcePort: "out", target: nt },
      ],
    };
  }
  const t = uid("n");
  return {
    id,
    name: "Untitled Workflow",
    description: "",
    active: false,
    nodes: [
      { id: t, type: "trigger_manual", label: "Manual Trigger", x: 100, y: 180, config: {} },
    ],
    edges: [],
  };
}

export function summarizeNode(node: WorkflowNode): string {
  const c = node.config ?? {};
  const str = (k: string) => (typeof c[k] === "string" ? (c[k] as string).trim() : "");
  switch (node.type) {
    case "trigger_manual":
      return "Click Execute to run";
    case "trigger_schedule":
      return str("schedule") || "Set schedule";
    case "trigger_webhook":
      return "POST /api/webhooks/…";
    case "http_request":
      return `${str("method") || "GET"} ${str("url") || "No URL"}`.slice(0, 38);
    case "ai_agent":
      return (str("modelId") || "Auto model") + " · " + (str("prompt").slice(0, 22) || "Prompt");
    case "powershell":
      return str("command").slice(0, 36) || "PowerShell command";
    case "if_condition":
      return `${str("field") || "output"} ${str("operator") || "contains"} ${str("value")}`.trim().slice(0, 36);
    case "set_transform":
      return `${str("outputKey") || "output"} = ${str("template").slice(0, 22) || "map"}`;
    case "notify":
      return c.wakeAssistant ? `Wake MA · ${str("title") || "Notify"}` : str("title") || "Toast alert";
    case "delay":
      return `Wait ${Number(c.seconds ?? 3)}s`;
    case "file_read":
      return str("path").split(/[\\/]/).pop() || "Select path";
    case "file_write":
      return str("path").split(/[\\/]/).pop() || "Select path";
    case "switch":
      return `on ${str("field") || "output"} (3 cases)`;
    case "for_each":
      return `each in ${str("arrayField") || "items"} (max ${Number(c.maxItems ?? 25)})`;
    case "merge":
      return "Combine upstream outputs";
    case "code":
      return `${str("runtime") || "powershell"} script`;
    case "trigger_app_event":
      return `On ${str("event") || "chat_completed"}`;
    case "browser_action":
      return `${str("action") || "read_dom"} ${str("url") || str("selector")}`.trim().slice(0, 34);
    case "run_agent":
      return `${str("chatId") === "head-assistant" ? "Zeto" : "Agent"} · ${str("prompt").slice(0, 18)}`;
    case "mcp_tool":
      return `${str("serverId") || "MCP"}:${str("toolName") || "tool"}`.slice(0, 34);
    default:
      return "";
  }
}

export function bezierPath(x1: number, y1: number, x2: number, y2: number): string {
  const dx = Math.max(56, Math.abs(x2 - x1) * 0.5);
  return `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
}

export type PortKind = "out" | "true" | "false" | "error" | "case1" | "case2" | "case3" | "default";

export function portCoords(
  node: WorkflowNode,
  side: "in" | "out",
  port: PortKind = "out",
) {
  if (side === "in") {
    return { x: node.x, y: node.y + NODE_H / 2 };
  }
  if (node.type === "switch") {
    const pct =
      port === "case1"
        ? 0.2
        : port === "case2"
          ? 0.4
          : port === "case3"
            ? 0.6
            : 0.8;
    return { x: node.x + NODE_W, y: node.y + NODE_H * pct };
  }
  if (port === "error") {
    return { x: node.x + NODE_W, y: node.y + NODE_H * 0.82 };
  }
  if (node.type === "if_condition") {
    return {
      x: node.x + NODE_W,
      y: port === "true" ? node.y + NODE_H * 0.34 : node.y + NODE_H * 0.68,
    };
  }
  const hasErrPort = !node.type.startsWith("trigger_") && node.config?.onError === "branch";
  return { x: node.x + NODE_W, y: hasErrPort ? node.y + NODE_H * 0.38 : node.y + NODE_H / 2 };
}

