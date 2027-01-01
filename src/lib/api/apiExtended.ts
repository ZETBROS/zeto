import {
  apiFetch,
  getApiAuthHeaders,
  resolveApiUrl,
  resolveAuthenticatedUrl,
  type PowerShellRunResponse,
  type MessagingConnectorRecord,
  type MessagingConnectorUpsertPayload,
  type CredentialPublicRecord,
  type CredentialUpsertPayload,
  type WorkflowRecord,
  type WorkflowExecutionRecord,
} from "./apiClient";
import type {
  ApiProviderItem,
  AutomationItem,
  BrowserAxSnapshot,
  BrowserDiscoverResponse,
  BrowserDomSnapshot,
  BrowserNetworkResponse,
  BrowserState,
  ComputerAuditEntry,
  ComputerPlanResponse,
  ComputerScreenshot,
  ComputerState,
  ComputerWindowInfo,
  FsListResponse,
  FsReadResponse,
  GitBranchesResponse,
  GitStatusResponse,
  GoalItem,
  McpServerItem,
  McpToolCallResult,
  ModelRoutingConfig,
  OAuthConnectionItem,
  OAuthStartResult,
  PermissionLevel,
  PlanItem,
  PluginItem,
  PowerShellTab,
  ProviderTestResult,
  TaskItem,
  UiSettings,
} from "../../types";

export const extendedApi = {
  // Automations
  automations: {
    list: () =>
      apiFetch<{ readonly ok: boolean; readonly automations: readonly AutomationItem[] }>(
        "/api/automations",
      ),
    create: (payload: {
      readonly name: string;
      readonly schedule: string;
      readonly prompt?: string;
      readonly summary?: string;
      readonly targetGroupie?: string;
      readonly enabled?: boolean;
    }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly automation: AutomationItem;
        readonly automations: readonly AutomationItem[];
      }>("/api/automations", { method: "POST", body: payload }),
    update: (id: string, patch: Partial<AutomationItem>) =>
      apiFetch<{
        readonly ok: boolean;
        readonly automation: AutomationItem;
        readonly automations?: readonly AutomationItem[];
      }>(`/api/automations/${encodeURIComponent(id)}`, { method: "PATCH", body: patch }),
    delete: (id: string) =>
      apiFetch<{ readonly ok: boolean; readonly automations: readonly AutomationItem[] }>(
        `/api/automations/${encodeURIComponent(id)}`,
        { method: "DELETE" },
      ),
    run: (id: string) =>
      apiFetch<{ readonly ok: boolean; readonly automation: AutomationItem }>(
        `/api/automations/${encodeURIComponent(id)}/run`,
        { method: "POST", body: {} },
      ),
  },

  goals: {
    list: () =>
      apiFetch<{ readonly ok: boolean; readonly goals: readonly GoalItem[] }>("/api/goals"),
    create: (payload: {
      readonly title: string;
      readonly description?: string;
      readonly status?: GoalItem["status"];
      readonly targetDate?: string;
    }) =>
      apiFetch<{ readonly ok: boolean; readonly goal: GoalItem; readonly goals: readonly GoalItem[] }>(
        "/api/goals",
        { method: "POST", body: payload },
      ),
    update: (id: string, patch: Partial<GoalItem>) =>
      apiFetch<{ readonly ok: boolean; readonly goal: GoalItem; readonly goals: readonly GoalItem[] }>(
        `/api/goals/${encodeURIComponent(id)}`,
        { method: "PATCH", body: patch },
      ),
    delete: (id: string) =>
      apiFetch<{ readonly ok: boolean; readonly goals: readonly GoalItem[] }>(
        `/api/goals/${encodeURIComponent(id)}`,
        { method: "DELETE" },
      ),
  },

  plans: {
    list: () =>
      apiFetch<{ readonly ok: boolean; readonly plans: readonly PlanItem[] }>("/api/plans"),
    create: (payload: {
      readonly title: string;
      readonly summary?: string;
      readonly status?: PlanItem["status"];
      readonly steps: PlanItem["steps"];
      readonly goalId?: string;
    }) =>
      apiFetch<{ readonly ok: boolean; readonly plan: PlanItem; readonly plans: readonly PlanItem[] }>(
        "/api/plans",
        { method: "POST", body: payload },
      ),
    update: (id: string, patch: Partial<PlanItem>) =>
      apiFetch<{ readonly ok: boolean; readonly plan: PlanItem; readonly plans: readonly PlanItem[] }>(
        `/api/plans/${encodeURIComponent(id)}`,
        { method: "PATCH", body: patch },
      ),
    delete: (id: string) =>
      apiFetch<{ readonly ok: boolean; readonly plans: readonly PlanItem[] }>(
        `/api/plans/${encodeURIComponent(id)}`,
        { method: "DELETE" },
      ),
  },

  tasks: {
    list: () =>
      apiFetch<{ readonly ok: boolean; readonly tasks: readonly TaskItem[] }>("/api/tasks"),
    create: (payload: {
      readonly title: string;
      readonly description?: string;
      readonly priority?: TaskItem["priority"];
      readonly status?: TaskItem["status"];
      readonly dueDate?: string;
      readonly goalId?: string;
      readonly planId?: string;
    }) =>
      apiFetch<{ readonly ok: boolean; readonly task: TaskItem; readonly tasks: readonly TaskItem[] }>(
        "/api/tasks",
        { method: "POST", body: payload },
      ),
    update: (id: string, patch: Partial<TaskItem>) =>
      apiFetch<{ readonly ok: boolean; readonly task: TaskItem; readonly tasks: readonly TaskItem[] }>(
        `/api/tasks/${encodeURIComponent(id)}`,
        { method: "PATCH", body: patch },
      ),
    delete: (id: string) =>
      apiFetch<{ readonly ok: boolean; readonly tasks: readonly TaskItem[] }>(
        `/api/tasks/${encodeURIComponent(id)}`,
        { method: "DELETE" },
      ),
  },

  // Settings, API Providers & OAuth
  settings: {
    update: (patch: UiSettings & { readonly routing?: Partial<ModelRoutingConfig> }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly settings: UiSettings;
        readonly routing: ModelRoutingConfig;
      }>("/api/settings", { method: "PATCH", body: patch }),
    createProvider: (payload: {
      readonly name: string;
      readonly provider: ApiProviderItem["provider"];
      readonly endpoint: string;
      readonly apiKey: string;
      readonly models?: readonly string[];
    }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly provider: ApiProviderItem;
        readonly providers: readonly ApiProviderItem[];
      }>("/api/settings/providers", { method: "POST", body: payload }),
    updateProvider: (
      id: string,
      patch: {
        readonly name?: string;
        readonly endpoint?: string;
        readonly apiKey?: string;
        readonly models?: readonly string[];
      },
    ) =>
      apiFetch<{
        readonly ok: boolean;
        readonly provider: ApiProviderItem;
        readonly providers: readonly ApiProviderItem[];
      }>(`/api/settings/providers/${encodeURIComponent(id)}`, {
        method: "PATCH",
        body: patch,
      }),
    deleteProvider: (id: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly deleted: boolean;
        readonly providers: readonly ApiProviderItem[];
      }>(`/api/settings/providers/${encodeURIComponent(id)}`, { method: "DELETE" }),
    testProvider: (id: string) =>
      apiFetch<ProviderTestResult>(
        `/api/settings/providers/${encodeURIComponent(id)}/test`,
        { method: "POST", body: {}, timeoutMs: 15_000 },
      ),
    fetchProviderModels: (
      id: string,
      payload?: { readonly apiKey?: string; readonly endpoint?: string },
    ) =>
      apiFetch<{
        readonly ok: boolean;
        readonly models: readonly { readonly id: string; readonly label: string }[];
        readonly detail: string;
      }>(`/api/settings/providers/${encodeURIComponent(id)}/fetch-models`, {
        method: "POST",
        body: payload ?? {},
        timeoutMs: 20_000,
      }),
  },

  oauth: {
    list: () =>
      apiFetch<{ readonly ok: boolean; readonly connections: readonly OAuthConnectionItem[] }>(
        "/api/oauth/connections",
      ),
    start: (id: string) =>
      apiFetch<OAuthStartResult>(`/api/oauth/${encodeURIComponent(id)}/start`, {
        method: "POST",
        body: {},
      }),
    disconnect: (id: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly connection: OAuthConnectionItem;
        readonly connections: readonly OAuthConnectionItem[];
      }>(`/api/oauth/${encodeURIComponent(id)}/disconnect`, {
        method: "POST",
        body: {},
      }),
    completeManual: (id: string, payload: { readonly accessToken: string; readonly handle?: string }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly connection: OAuthConnectionItem;
        readonly connections: readonly OAuthConnectionItem[];
      }>(`/api/oauth/${encodeURIComponent(id)}/complete`, {
        method: "POST",
        body: payload,
      }),
  },

  // Git
  git: {
    status: (workspacePath: string) =>
      apiFetch<GitStatusResponse>(
        `/api/git/status?workspacePath=${encodeURIComponent(workspacePath)}`,
        { timeoutMs: 15_000 },
      ),
    branches: (workspacePath: string) =>
      apiFetch<GitBranchesResponse>(
        `/api/git/branches?workspacePath=${encodeURIComponent(workspacePath)}`,
        { timeoutMs: 10_000 },
      ),
    checkout: (workspacePath: string, branch: string, create = false) =>
      apiFetch<GitStatusResponse>("/api/git/checkout", {
        method: "POST",
        body: { workspacePath, branch, create },
      }),
    stage: (workspacePath: string, filePath: string, staged: boolean) =>
      apiFetch<GitStatusResponse>("/api/git/stage", {
        method: "POST",
        body: { workspacePath, filePath, staged },
      }),
    clearTracked: (workspacePath: string) =>
      apiFetch<GitStatusResponse>("/api/git/tracked/clear", {
        method: "POST",
        body: { workspacePath },
      }),
    commit: (workspacePath: string, message: string, chatId?: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly commitHash: string;
        readonly summary: string;
        readonly status: GitStatusResponse;
      }>("/api/git/commit", {
        method: "POST",
        body: { workspacePath, message, chatId },
      }),
    worktree: (workspacePath: string, branchName: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly workspacePath: string;
        readonly worktreePath: string;
        readonly branchName: string;
      }>("/api/git/worktree", {
        method: "POST",
        body: { workspacePath, branchName },
      }),
    openExternal: (workspacePath: string, app: "vscode" | "explorer") =>
      apiFetch<{
        readonly ok: boolean;
        readonly app: string;
        readonly workspacePath: string;
        readonly message: string;
      }>("/api/git/open-external", {
        method: "POST",
        body: { workspacePath, app },
      }),
  },

  // PowerShell
  powershell: {
    listTabs: () =>
      apiFetch<{ readonly ok: boolean; readonly tabs: readonly PowerShellTab[] }>(
        "/api/powershell/tabs",
      ),
    createTab: (payload: { readonly title?: string; readonly cwd?: string }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly tab: PowerShellTab;
        readonly tabs: readonly PowerShellTab[];
      }>("/api/powershell/tabs", { method: "POST", body: payload }),
    deleteTab: (id: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly deleted: boolean;
        readonly tabs: readonly PowerShellTab[];
      }>(`/api/powershell/tabs/${encodeURIComponent(id)}`, { method: "DELETE" }),
    clearTab: (id: string) =>
      apiFetch<{ readonly ok: boolean; readonly tab: PowerShellTab }>(
        `/api/powershell/tabs/${encodeURIComponent(id)}/clear`,
        { method: "POST", body: {} },
      ),
    run: (payload: {
      readonly tabId?: string;
      readonly command: string;
      readonly cwd?: string;
      readonly permissionLevel?: PermissionLevel;
      readonly workspacePath?: string;
      readonly interactiveTab?: boolean;
    }) =>
      apiFetch<PowerShellRunResponse>("/api/powershell/run", {
        method: "POST",
        body: payload,
        timeoutMs: 60_000,
      }),
  },

  // Universal Any-MCP Servers
  mcp: {
    listServers: () =>
      apiFetch<{ readonly ok: boolean; readonly servers: readonly McpServerItem[] }>(
        "/api/mcp/servers",
      ),
    createServer: (payload: {
      readonly name: string;
      readonly transport: "stdio" | "http" | "sse";
      readonly command?: string;
      readonly args?: readonly string[];
      readonly env?: Readonly<Record<string, string>>;
      readonly cwd?: string;
      readonly url?: string;
      readonly headers?: Readonly<Record<string, string>>;
      readonly description?: string;
      readonly enabled?: boolean;
      readonly autoConnect?: boolean;
    }) =>
      apiFetch<{ readonly ok: boolean; readonly server: McpServerItem }>("/api/mcp/servers", {
        method: "POST",
        body: payload,
        timeoutMs: 30_000,
      }),
    updateServer: (id: string, patch: Partial<McpServerItem>) =>
      apiFetch<{ readonly ok: boolean; readonly server: McpServerItem }>(
        `/api/mcp/servers/${encodeURIComponent(id)}`,
        { method: "PUT", body: patch },
      ),
    deleteServer: (id: string) =>
      apiFetch<{ readonly ok: boolean; readonly deletedId: string }>(
        `/api/mcp/servers/${encodeURIComponent(id)}`,
        { method: "DELETE" },
      ),
    importJson: (payload: {
      readonly json?: string;
      readonly mcpServers?: Record<string, unknown>;
      readonly replace?: boolean;
      readonly autoConnect?: boolean;
    }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly importedCount: number;
        readonly imported: readonly McpServerItem[];
        readonly skipped: readonly { readonly name?: string; readonly reason?: string }[];
        readonly servers: readonly McpServerItem[];
      }>("/api/mcp/import", { method: "POST", body: payload, timeoutMs: 30_000 }),
    connectServer: (id: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly connected: boolean;
        readonly latencyMs?: number;
        readonly tools?: readonly McpServerItem["tools"][number][];
        readonly server: McpServerItem;
      }>(`/api/mcp/servers/${encodeURIComponent(id)}/connect`, {
        method: "POST",
        body: {},
        timeoutMs: 30_000,
      }),
    disconnectServer: (id: string) =>
      apiFetch<{ readonly ok: boolean; readonly server: McpServerItem }>(
        `/api/mcp/servers/${encodeURIComponent(id)}/disconnect`,
        { method: "POST", body: {} },
      ),
    callTool: (id: string, toolName: string, args: Record<string, unknown>) =>
      apiFetch<McpToolCallResult>(`/api/mcp/servers/${encodeURIComponent(id)}/call`, {
        method: "POST",
        body: { toolName, args },
        timeoutMs: 30_000,
      }),
  },

  // Plugins & Skills
  plugins: {
    list: () =>
      apiFetch<{
        readonly ok: boolean;
        readonly plugins: readonly PluginItem[];
        readonly capabilitiesCatalog: readonly string[];
        readonly discoveryRoots?: readonly string[];
      }>("/api/plugins"),
    install: (payload: {
      readonly mode: "local" | "scaffold" | "npm";
      readonly localPath?: string;
      readonly copy?: boolean;
      readonly name?: string;
      readonly id?: string;
      readonly description?: string;
      readonly npmPackage?: string;
      readonly capabilities?: readonly string[];
      readonly isolationTier?: "isolated" | "in-process";
      readonly enabled?: boolean;
    }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly plugin: PluginItem;
        readonly plugins: readonly PluginItem[];
      }>("/api/plugins/install", { method: "POST", body: payload }),
    update: (
      id: string,
      patch: {
        readonly enabled?: boolean;
        readonly isolationTier?: "isolated" | "in-process";
        readonly grantedCapabilities?: readonly string[];
        readonly toggleCapability?: { readonly capability: string; readonly granted?: boolean };
        readonly name?: string;
        readonly description?: string;
      },
    ) =>
      apiFetch<{ readonly ok: boolean; readonly plugin: PluginItem }>(
        `/api/plugins/${encodeURIComponent(id)}`,
        { method: "PATCH", body: patch },
      ),
    remove: (id: string) =>
      apiFetch<{ readonly ok: boolean; readonly deletedId: string }>(
        `/api/plugins/${encodeURIComponent(id)}`,
        { method: "DELETE" },
      ),
    call: (id: string, toolName?: string, args?: Record<string, unknown>) =>
      apiFetch<Record<string, unknown>>(`/api/plugins/${encodeURIComponent(id)}/call`, {
        method: "POST",
        body: { toolName, args: args ?? {} },
        timeoutMs: 25_000,
      }),
  },

  // Real Browser Skills
  browser: {
    state: (tabId?: string) =>
      apiFetch<BrowserState>(
        tabId ? `/api/browser/state?tabId=${encodeURIComponent(tabId)}` : "/api/browser/state",
        { timeoutMs: 10_000 },
      ),
    streamUrl: (tabId?: string, fps = 10) => {
      const qs = new URLSearchParams();
      if (tabId) qs.set("tabId", tabId);
      qs.set("fps", String(Math.max(1, Math.min(15, fps))));
      return resolveAuthenticatedUrl(`/api/browser/stream?${qs.toString()}`);
    },
    navigate: (url: string, headless?: boolean, tabId?: string) =>
      apiFetch<BrowserState & { readonly status?: number; readonly timingMs?: number; readonly finalUrl?: string }>(
        "/api/browser/navigate",
        {
          method: "POST",
          body: {
            url,
            ...(headless !== undefined ? { headless } : {}),
            ...(tabId ? { tabId } : {}),
          },
          timeoutMs: 40_000,
        },
      ),
    action: (payload: {
      readonly tabId?: string;
      readonly source?: "user" | "agent";
      readonly action:
        | "click"
        | "type"
        | "press"
        | "key"
        | "pointer"
        | "select"
        | "drag"
        | "wait"
        | "scroll"
        | "back"
        | "forward"
        | "reload"
        | "screenshot"
        | "clearLogs";
      readonly kind?: "down" | "up" | "move" | "wheel";
      readonly ref?: string;
      readonly selector?: string;
      readonly x?: number;
      readonly y?: number;
      readonly toX?: number;
      readonly toY?: number;
      readonly toSelector?: string;
      readonly normalized?: boolean;
      readonly button?: "left" | "right" | "middle";
      readonly clickCount?: number;
      readonly text?: string;
      readonly value?: string;
      readonly submit?: boolean;
      readonly pressEnter?: boolean;
      readonly clear?: boolean;
      readonly key?: string;
      readonly code?: string;
      readonly shiftKey?: boolean;
      readonly ctrlKey?: boolean;
      readonly altKey?: boolean;
      readonly metaKey?: boolean;
      readonly dx?: number;
      readonly dy?: number;
      readonly deltaX?: number;
      readonly deltaY?: number;
      readonly ms?: number;
    }) =>
      apiFetch<BrowserState>("/api/browser/action", {
        method: "POST",
        body: payload,
        timeoutMs: 30_000,
      }),
    dom: (maxElements = 40, tabId?: string) =>
      apiFetch<BrowserDomSnapshot>(
        `/api/browser/dom?maxElements=${maxElements}${tabId ? `&tabId=${encodeURIComponent(tabId)}` : ""}`,
        {
          timeoutMs: 15_000,
        },
      ),
    snapshot: (maxRefs = 80, tabId?: string) =>
      apiFetch<BrowserAxSnapshot>(
        `/api/browser/snapshot?maxRefs=${maxRefs}${tabId ? `&tabId=${encodeURIComponent(tabId)}` : ""}`,
        {
          timeoutMs: 15_000,
        },
      ),
    network: (limit = 120, tabId?: string) =>
      apiFetch<BrowserNetworkResponse>(
        `/api/browser/network?limit=${limit}${tabId ? `&tabId=${encodeURIComponent(tabId)}` : ""}`,
        {
          timeoutMs: 10_000,
        },
      ),
    discover: () =>
      apiFetch<BrowserDiscoverResponse>("/api/browser/discover", {
        timeoutMs: 10_000,
      }),
    launchLocal: (payload?: {
      readonly browser?: string;
      readonly port?: number;
      readonly url?: string;
      readonly autoAttach?: boolean;
    }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly launched?: boolean;
        readonly pid?: number;
        readonly port?: number;
        readonly cdpUrl?: string;
        readonly executablePath?: string;
        readonly state?: BrowserState;
      }>("/api/browser/launch-local", {
        method: "POST",
        body: payload ?? { browser: "chrome", port: 9222, autoAttach: true },
        timeoutMs: 25_000,
      }),
    config: (patch: {
      readonly headless?: boolean;
      readonly agentControl?: boolean;
      readonly mode?: "internal" | "cdp";
      readonly cdpUrl?: string;
      readonly cdpPort?: number;
      readonly activeUrl?: string;
    }) =>
      apiFetch<BrowserState>("/api/browser/config", {
        method: "POST",
        body: patch,
        timeoutMs: 30_000,
      }),
    close: (tabId?: string) =>
      apiFetch<{ readonly ok: boolean; readonly closed?: boolean; readonly state?: BrowserState }>(
        "/api/browser/close",
        { method: "POST", body: tabId ? { tabId } : {} },
      ),
  },

  uploads: {
    uploadImage: (dataUrl: string, filename?: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly filename: string;
        readonly filePath: string;
        readonly url: string;
        readonly sizeBytes: number;
      }>("/api/uploads", {
        method: "POST",
        body: { dataUrl, ...(filename ? { filename } : {}) },
        timeoutMs: 20_000,
      }),
    resolveUrl: (path: string) => resolveAuthenticatedUrl(path),
  },

  // Real Windows Computer Skills (ScreenAgent)
  computer: {
    state: () => apiFetch<ComputerState>("/api/computer/state", { timeoutMs: 25_000 }),
    arm: (armed: boolean, taskLabel?: string) =>
      apiFetch<ComputerState>("/api/computer/arm", {
        method: "POST",
        body: { armed, taskLabel },
      }),
    emergencyStop: (reason?: string) =>
      apiFetch<ComputerState>("/api/computer/emergency-stop", {
        method: "POST",
        body: { reason: reason ?? "Operator Emergency Stop" },
      }),
    screenshot: (payload?: { readonly maxWidth?: number; readonly format?: "jpeg" | "png" }) =>
      apiFetch<{ readonly ok: boolean } & ComputerScreenshot>("/api/computer/screenshot", {
        method: "POST",
        body: payload ?? { maxWidth: 1280, format: "jpeg" },
        timeoutMs: 30_000,
      }),
    windows: () =>
      apiFetch<{
        readonly ok: boolean;
        readonly windows: readonly ComputerWindowInfo[];
        readonly count: number;
        readonly interactiveDesktop?: boolean;
        readonly note?: string;
        readonly screenResolution?: ComputerState["screenResolution"];
      }>("/api/computer/windows", { timeoutMs: 25_000 }),
    action: (payload: {
      readonly action: "focus_window" | "click" | "type_text" | "hotkey" | "key" | "sleep";
      readonly dryRun?: boolean;
      readonly hwnd?: string;
      readonly titleContains?: string;
      readonly x?: number;
      readonly y?: number;
      readonly normalized?: boolean;
      readonly button?: "left" | "right" | "double";
      readonly text?: string;
      readonly pressEnter?: boolean;
      readonly keys?: readonly string[] | string;
      readonly key?: string;
      readonly seconds?: number;
    }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly action: string;
        readonly armed: boolean;
        readonly result: Record<string, unknown>;
        readonly recentActions: readonly ComputerAuditEntry[];
      }>("/api/computer/action", { method: "POST", body: payload, timeoutMs: 25_000 }),
    runPlan: (steps: readonly unknown[] | string, dryRun: boolean) =>
      apiFetch<ComputerPlanResponse>("/api/computer/run-plan", {
        method: "POST",
        body: { steps, dryRun },
        timeoutMs: 60_000,
      }),
    clearAudit: () =>
      apiFetch<{ readonly ok: boolean; readonly recentActions: readonly ComputerAuditEntry[] }>(
        "/api/computer/audit/clear",
        { method: "POST", body: {} },
      ),
  },

  account: {
    checkNickname: (nickname: string, email: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly available: boolean;
        readonly normalized?: string;
        readonly reason?: string;
      }>(
        `/api/account/check-nickname?nickname=${encodeURIComponent(nickname)}&email=${encodeURIComponent(email)}`,
      ),
    updateNickname: (nickname: string, email: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly nickname?: string;
        readonly account?: { readonly nickname?: string; readonly email?: string; readonly signedIn?: boolean };
      }>("/api/account/nickname", {
        method: "PATCH",
        body: { nickname, email },
      }),
    deleteAccount: (email: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly deletedEmail: string;
        readonly settings: UiSettings;
      }>("/api/account/delete", {
        method: "POST",
        body: { email },
      }),
  },

  docs: {
    getInstructions: () =>
      apiFetch<{ readonly ok: boolean; readonly path: string; readonly instructions: string }>(
        "/api/harness/instructions",
      ),
    create: (payload: Record<string, unknown>) =>
      apiFetch<{
        readonly ok: boolean;
        readonly artifact: Record<string, unknown>;
        readonly artifactBlock: string;
      }>("/api/docs/create", { method: "POST", body: payload }),
  },

  fs: {
    list: (dirPath: string, workspacePath?: string) =>
      apiFetch<FsListResponse>(
        `/api/fs/list?path=${encodeURIComponent(dirPath)}${workspacePath ? `&workspacePath=${encodeURIComponent(workspacePath)}` : ""}`,
      ),
    read: (filePath: string, workspacePath?: string) =>
      apiFetch<FsReadResponse>(
        `/api/fs/read?path=${encodeURIComponent(filePath)}${workspacePath ? `&workspacePath=${encodeURIComponent(workspacePath)}` : ""}`,
      ),
    write: (payload: {
      readonly path: string;
      readonly content: string;
      readonly permissionLevel: PermissionLevel;
      readonly workspacePath: string;
      readonly expectedVersion?: string;
      readonly force?: boolean;
    }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly path: string;
        readonly saved: boolean;
        readonly version?: string;
      }>("/api/fs/write", { method: "POST", body: payload }),
  },

  workflows: {
    list: () =>
      apiFetch<{
        readonly ok: boolean;
        readonly workflows: readonly WorkflowRecord[];
        readonly executions: readonly WorkflowExecutionRecord[];
        readonly runningIds?: readonly string[];
      }>("/api/workflows"),
    stop: (id: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly stopped: boolean;
        readonly runningIds?: readonly string[];
      }>(`/api/workflows/${encodeURIComponent(id)}/stop`, { method: "POST", body: {} }),
    create: (payload: Partial<WorkflowRecord>) =>
      apiFetch<{
        readonly ok: boolean;
        readonly workflow: WorkflowRecord;
        readonly workflows: readonly WorkflowRecord[];
      }>("/api/workflows", { method: "POST", body: payload }),
    save: (id: string, payload: WorkflowRecord) =>
      apiFetch<{
        readonly ok: boolean;
        readonly workflow: WorkflowRecord;
        readonly workflows: readonly WorkflowRecord[];
      }>(`/api/workflows/${encodeURIComponent(id)}`, { method: "PUT", body: payload }),
    delete: (id: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly workflows: readonly WorkflowRecord[];
      }>(`/api/workflows/${encodeURIComponent(id)}`, { method: "DELETE" }),
    run: (id: string, payload?: Record<string, unknown>) =>
      apiFetch<{
        readonly ok: boolean;
        readonly execution: WorkflowExecutionRecord;
        readonly workflows: readonly WorkflowRecord[];
        readonly executions: readonly WorkflowExecutionRecord[];
      }>(`/api/workflows/${encodeURIComponent(id)}/run`, {
        method: "POST",
        body: payload ?? {},
        timeoutMs: 120_000,
      }),
    executions: (id: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly executions: readonly WorkflowExecutionRecord[];
      }>(`/api/workflows/${encodeURIComponent(id)}/executions`),
    clearExecutions: (id: string) =>
      apiFetch<{ readonly ok: boolean; readonly executions: readonly WorkflowExecutionRecord[] }>(
        `/api/workflows/${encodeURIComponent(id)}/executions`,
        { method: "DELETE" },
      ),
    schedulePreview: (expr: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly expr: string;
        readonly timezone: string;
        readonly nextRuns: readonly string[];
      }>(`/api/workflows/schedule-preview?expr=${encodeURIComponent(expr)}`),
  },

  credentials: {
    list: () =>
      apiFetch<{
        readonly ok: boolean;
        readonly credentials: readonly CredentialPublicRecord[];
      }>("/api/credentials"),
    create: (payload: CredentialUpsertPayload) =>
      apiFetch<{
        readonly ok: boolean;
        readonly credential: CredentialPublicRecord;
        readonly credentials: readonly CredentialPublicRecord[];
      }>("/api/credentials", { method: "POST", body: payload }),
    update: (id: string, payload: CredentialUpsertPayload) =>
      apiFetch<{
        readonly ok: boolean;
        readonly credential: CredentialPublicRecord;
        readonly credentials: readonly CredentialPublicRecord[];
      }>(`/api/credentials/${encodeURIComponent(id)}`, { method: "PUT", body: payload }),
    delete: (id: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly credentials: readonly CredentialPublicRecord[];
      }>(`/api/credentials/${encodeURIComponent(id)}`, { method: "DELETE" }),
  },

  connectors: {
    list: () =>
      apiFetch<{
        readonly ok: boolean;
        readonly connectors: readonly MessagingConnectorRecord[];
        readonly apiPort?: number;
      }>("/api/connectors"),
    create: (payload: MessagingConnectorUpsertPayload) =>
      apiFetch<{
        readonly ok: boolean;
        readonly connector: MessagingConnectorRecord;
        readonly pairingPayload?: Readonly<Record<string, unknown>> | null;
        readonly connectors: readonly MessagingConnectorRecord[];
      }>("/api/connectors", { method: "POST", body: payload }),
    update: (id: string, payload: MessagingConnectorUpsertPayload) =>
      apiFetch<{
        readonly ok: boolean;
        readonly connector: MessagingConnectorRecord;
        readonly pairingPayload?: Readonly<Record<string, unknown>> | null;
        readonly connectors: readonly MessagingConnectorRecord[];
      }>(`/api/connectors/${encodeURIComponent(id)}`, { method: "PUT", body: payload }),
    delete: (id: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly connectors: readonly MessagingConnectorRecord[];
      }>(`/api/connectors/${encodeURIComponent(id)}`, { method: "DELETE" }),
    start: (id: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly connector: MessagingConnectorRecord;
        readonly connectors: readonly MessagingConnectorRecord[];
      }>(`/api/connectors/${encodeURIComponent(id)}/start`, { method: "POST", body: {} }),
    stop: (id: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly connectors: readonly MessagingConnectorRecord[];
      }>(`/api/connectors/${encodeURIComponent(id)}/stop`, { method: "POST", body: {} }),
    test: (id: string) =>
      apiFetch<{ readonly ok: boolean; readonly detail?: string; readonly error?: string }>(
        `/api/connectors/${encodeURIComponent(id)}/test`,
        { method: "POST", body: {}, timeoutMs: 20_000 },
      ),
  },

  learnMode: {
    getOverview: () =>
      apiFetch<{
        readonly ok: boolean;
        readonly settings: {
          readonly enabled: boolean;
          readonly idleMinutes: number;
          readonly minMessages: number;
        };
        readonly state: {
          readonly running: boolean;
          readonly idleSecs: number;
          readonly lastRunAt: string | null;
          readonly pendingReviewCount: number;
        };
        readonly reviews: readonly {
          readonly id: string;
          readonly name: string;
          readonly description: string;
          readonly skillPath: string;
          readonly customSkillId?: string;
          readonly content: string;
          readonly status: "pending_review" | "approved" | "rejected";
          readonly createdAt: string;
        }[];
      }>("/api/learn-mode"),
    saveSettings: (patch: {
      readonly enabled?: boolean;
      readonly idleMinutes?: number;
      readonly minMessages?: number;
    }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly settings: {
          readonly enabled: boolean;
          readonly idleMinutes: number;
          readonly minMessages: number;
        };
      }>("/api/learn-mode/settings", { method: "PUT", body: patch }),
    runNow: () =>
      apiFetch<{
        readonly ok: boolean;
        readonly created?: number;
        readonly skipped?: boolean;
        readonly message?: string;
        readonly reason?: string;
      }>("/api/learn-mode/run", { method: "POST", body: {}, timeoutMs: 60_000 }),
    approveReview: (
      id: string,
      patch?: { readonly name?: string; readonly description?: string; readonly content?: string },
    ) =>
      apiFetch<{ readonly ok: boolean }>(`/api/learn-mode/reviews/${encodeURIComponent(id)}/approve`, {
        method: "POST",
        body: patch ?? {},
      }),
    rejectReview: (id: string) =>
      apiFetch<{ readonly ok: boolean }>(`/api/learn-mode/reviews/${encodeURIComponent(id)}/reject`, {
        method: "POST",
        body: {},
      }),
  },

  tts: {
    status: () => apiFetch<import("../../types").TtsStatusResponse>("/api/assistant/tts/status"),
    install: () =>
      apiFetch<import("../../types").TtsStatusResponse>("/api/assistant/tts/install", {
        method: "POST",
        body: {},
      }),
    speak: async (text: string, voiceId?: string, speed?: number): Promise<Blob> => {
      const url = resolveApiUrl("/api/assistant/tts/speak");
      const resp = await fetch(url, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          ...getApiAuthHeaders(),
        },
        body: JSON.stringify({ text, ...(voiceId ? { voiceId } : {}), ...(speed ? { speed } : {}) }),
      });
      if (!resp.ok) {
        let code = "TTS_ERROR";
        let message = `Speech synthesis failed (${resp.status})`;
        try {
          const data = (await resp.json()) as { error?: { code?: string; message?: string }; code?: string; message?: string };
          code = data.error?.code ?? data.code ?? code;
          message = data.error?.message ?? data.message ?? message;
        } catch {
          // ignore
        }
        const err = new Error(message) as Error & { code?: string };
        err.code = code;
        throw err;
      }
      return resp.blob();
    },
  },
};
