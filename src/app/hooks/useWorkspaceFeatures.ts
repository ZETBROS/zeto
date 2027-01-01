import { useCallback, useEffect, useRef } from "react";
import type { Dispatch, SetStateAction } from "react";
import type { PendingPermanentDelete } from "../../components/ConfirmDeleteModal";
import { api } from "../../lib/api";
import type {
  AutomationItem,
  BackgroundRunItem,
  GoalItem,
  HarnessBridgeStatus,
  McpServerItem,
  MemoryEntry,
  OAuthConnectionItem,
  PlanItem,
  PluginItem,
  PrimarySection,
  SettingsTab,
  TaskItem,
} from "../../types";
import { nowLabel, type WorkItemKind } from "../helpers";

export interface UseWorkspaceFeaturesParams {
  readonly sectionKind: PrimarySection["kind"];
  readonly settingsOpen: SettingsTab | null;
  readonly backendOnline: boolean;
  readonly automations: readonly AutomationItem[];
  readonly setAutomations: Dispatch<SetStateAction<readonly AutomationItem[]>>;
  readonly setGoals: Dispatch<SetStateAction<readonly GoalItem[]>>;
  readonly setPlans: Dispatch<SetStateAction<readonly PlanItem[]>>;
  readonly setTasks: Dispatch<SetStateAction<readonly TaskItem[]>>;
  readonly setHeadAgentMemories: Dispatch<SetStateAction<readonly MemoryEntry[]>>;
  readonly setBackgroundRuns: Dispatch<SetStateAction<readonly BackgroundRunItem[]>>;
  readonly plugins: readonly PluginItem[];
  readonly setPlugins: Dispatch<SetStateAction<readonly PluginItem[]>>;
  readonly setCapabilitiesCatalog: Dispatch<SetStateAction<readonly string[]>>;
  readonly mcpServers: readonly McpServerItem[];
  readonly setMcpServers: Dispatch<SetStateAction<readonly McpServerItem[]>>;
  readonly setHarnessBridge: Dispatch<SetStateAction<HarnessBridgeStatus | null>>;
  readonly setOAuthConnections: Dispatch<SetStateAction<readonly OAuthConnectionItem[]>>;
  readonly setDefaultChatSystemPrompt: Dispatch<SetStateAction<string>>;
  readonly setPendingDelete: Dispatch<SetStateAction<PendingPermanentDelete | null>>;
  readonly showToast: (msg: string) => void;
}

export function useWorkspaceFeatures({
  sectionKind,
  settingsOpen,
  backendOnline,
  automations,
  setAutomations,
  setGoals,
  setPlans,
  setTasks,
  setHeadAgentMemories,
  setBackgroundRuns,
  plugins,
  setPlugins,
  setCapabilitiesCatalog,
  mcpServers,
  setMcpServers,
  setHarnessBridge,
  setOAuthConnections,
  setDefaultChatSystemPrompt,
  setPendingDelete,
  showToast,
}: UseWorkspaceFeaturesParams) {
  // ── Automations, Goals, Plans, Tasks & Background Runs ────────────────────
  const workSyncSeqRef = useRef<Partial<Record<WorkItemKind, number>>>({});
  const refreshWorkItems = useCallback(
    async (kind: WorkItemKind) => {
      if (!backendOnline) return;
      const seq = (workSyncSeqRef.current[kind] ?? 0) + 1;
      workSyncSeqRef.current[kind] = seq;
      const isLatest = () => workSyncSeqRef.current[kind] === seq;
      try {
        if (kind === "goals") {
          const r = await api.goals.list();
          if (r.ok && isLatest()) setGoals(r.goals);
        } else if (kind === "plans") {
          const r = await api.plans.list();
          if (r.ok && isLatest()) setPlans(r.plans);
        } else if (kind === "tasks") {
          const r = await api.tasks.list();
          if (r.ok && isLatest()) setTasks(r.tasks);
        } else if (kind === "automations") {
          const r = await api.automations.list();
          if (r.ok && isLatest()) setAutomations(r.automations);
        } else if (kind === "memories") {
          const r = await api.assistant.get();
          if (r.ok && isLatest() && Array.isArray(r.memories)) setHeadAgentMemories(r.memories);
        }
      } catch {
        // ignore transient sync errors
      }
    },
    [backendOnline, setAutomations, setGoals, setHeadAgentMemories, setPlans, setTasks],
  );

  async function handleStopBackgroundRun(runId: string) {
    setBackgroundRuns((prev) =>
      prev.map((r) => (r.id === runId ? { ...r, status: "stopped" } : r)),
    );
    if (backendOnline) {
      try {
        const res = await api.runs.stop(runId);
        if (res.ok && Array.isArray(res.runs)) setBackgroundRuns(res.runs);
      } catch {
        // ignore
      }
    }
    showToast("Stopped background run");
  }

  async function handleCreateAutomation(payload: {
    readonly name: string;
    readonly schedule: string;
    readonly prompt: string;
    readonly targetGroupie: string;
  }) {
    if (backendOnline) {
      const res = await api.automations.create(payload);
      if (res.ok) setAutomations(res.automations);
      return;
    }
    setAutomations((prev) => [
      {
        id: `auto-${Date.now()}`,
        name: payload.name,
        schedule: payload.schedule,
        prompt: payload.prompt,
        summary: payload.prompt,
        targetGroupie: payload.targetGroupie,
        enabled: true,
        lastRun: "Never",
      },
      ...prev,
    ]);
  }

  async function handleDeleteAutomation(id: string) {
    setAutomations((prev) => prev.filter((a) => a.id !== id));
    if (backendOnline) {
      await api.automations.delete(id).catch(() => undefined);
    }
  }

  async function handleToggleAutomation(id: string) {
    const target = automations.find((a) => a.id === id);
    const nextEnabled = target ? !target.enabled : true;
    setAutomations((prev) => prev.map((a) => (a.id === id ? { ...a, enabled: nextEnabled } : a)));
    if (backendOnline) {
      try {
        const res = await api.automations.update(id, { enabled: nextEnabled });
        setAutomations((prev) => prev.map((a) => (a.id === id ? res.automation : a)));
      } catch {
        // ignore
      }
    }
  }

  async function handleRunAutomation(id: string) {
    if (backendOnline) {
      try {
        const res = await api.automations.run(id);
        setAutomations((prev) => prev.map((a) => (a.id === id ? res.automation : a)));
        showToast(`Executed "${res.automation.name}"`);
        return;
      } catch {
        // fallback
      }
    }
    setAutomations((prev) =>
      prev.map((a) => (a.id === id ? { ...a, lastRun: `Just now (${nowLabel()})` } : a)),
    );
  }

  async function handleCreateGoal(payload: {
    readonly title: string;
    readonly description: string;
    readonly targetDate: string;
  }) {
    if (backendOnline) {
      const res = await api.goals.create(payload);
      if (res.ok) setGoals(res.goals);
      return;
    }
    setGoals((prev) => [
      { id: `goal-${Date.now()}`, status: "active", ...payload },
      ...prev,
    ]);
  }

  async function handleUpdateGoal(id: string, patch: Partial<GoalItem>) {
    setGoals((prev) => prev.map((g) => (g.id === id ? { ...g, ...patch } : g)));
    if (backendOnline) {
      await api.goals.update(id, patch).catch(() => undefined);
    }
  }

  async function handleDeleteGoal(id: string) {
    setGoals((prev) => prev.filter((g) => g.id !== id));
    if (backendOnline) {
      await api.goals.delete(id).catch(() => undefined);
    }
  }

  async function handleCreatePlan(payload: {
    readonly title: string;
    readonly summary: string;
    readonly steps: PlanItem["steps"];
  }) {
    if (backendOnline) {
      const res = await api.plans.create(payload);
      if (res.ok) setPlans(res.plans);
      return;
    }
    setPlans((prev) => [
      { id: `plan-${Date.now()}`, status: "draft", ...payload },
      ...prev,
    ]);
  }

  async function handleUpdatePlan(id: string, patch: Partial<PlanItem>) {
    setPlans((prev) => prev.map((p) => (p.id === id ? { ...p, ...patch } : p)));
    if (backendOnline) {
      await api.plans.update(id, patch).catch(() => undefined);
    }
  }

  async function handleDeletePlan(id: string) {
    setPlans((prev) => prev.filter((p) => p.id !== id));
    if (backendOnline) {
      await api.plans.delete(id).catch(() => undefined);
    }
  }

  async function handleCreateTask(payload: {
    readonly title: string;
    readonly description: string;
    readonly priority: TaskItem["priority"];
    readonly dueDate: string;
  }) {
    if (backendOnline) {
      const res = await api.tasks.create(payload);
      if (res.ok) setTasks(res.tasks);
      return;
    }
    setTasks((prev) => [
      { id: `task-${Date.now()}`, status: "todo", ...payload },
      ...prev,
    ]);
  }

  async function handleUpdateTask(id: string, patch: Partial<TaskItem>) {
    setTasks((prev) => prev.map((t) => (t.id === id ? { ...t, ...patch } : t)));
    if (backendOnline) {
      await api.tasks.update(id, patch).catch(() => undefined);
    }
  }

  async function handleDeleteTask(id: string) {
    setTasks((prev) => prev.filter((t) => t.id !== id));
    if (backendOnline) {
      await api.tasks.delete(id).catch(() => undefined);
    }
  }

  // ── Universal Plugins & Any-MCP Server handlers ───────────────────────────
  const handleRefreshPluginsAndMcp = useCallback(async () => {
    const [mcpRes, plgRes] = await Promise.allSettled([
      api.mcp.listServers(),
      api.plugins.list(),
    ]);
    if (mcpRes.status === "fulfilled" && mcpRes.value.ok) {
      setMcpServers(mcpRes.value.servers);
    }
    if (plgRes.status === "fulfilled" && plgRes.value.ok) {
      setPlugins(plgRes.value.plugins);
      if (Array.isArray(plgRes.value.capabilitiesCatalog)) {
        setCapabilitiesCatalog(plgRes.value.capabilitiesCatalog);
      }
    }
  }, [setCapabilitiesCatalog, setMcpServers, setPlugins]);

  useEffect(() => {
    if (sectionKind === "hub" && backendOnline) {
      void handleRefreshPluginsAndMcp();
    }
  }, [sectionKind, backendOnline, handleRefreshPluginsAndMcp]);

  async function handleCreateMcpServer(payload: Parameters<typeof api.mcp.createServer>[0]) {
    const res = await api.mcp.createServer(payload);
    setMcpServers((prev) => [res.server, ...prev.filter((s) => s.id !== res.server.id)]);
  }

  async function handleImportMcpJson(jsonText: string) {
    const res = await api.mcp.importJson({ json: jsonText });
    setMcpServers(res.servers);
    return { importedCount: res.importedCount, skippedCount: res.skipped.length };
  }

  async function handleToggleMcpServer(id: string, enabled: boolean) {
    setMcpServers((prev) => prev.map((s) => (s.id === id ? { ...s, enabled } : s)));
    try {
      const res = await api.mcp.updateServer(id, { enabled });
      if (res.server) {
        setMcpServers((prev) => prev.map((s) => (s.id === id ? res.server : s)));
      }
    } catch {
      // Revert optimistic toggle if the backend rejected or failed to persist.
      setMcpServers((prev) => prev.map((s) => (s.id === id ? { ...s, enabled: !enabled } : s)));
    }
  }

  async function handleConnectMcpServer(id: string) {
    try {
      const res = await api.mcp.connectServer(id);
      if (res.server) {
        setMcpServers((prev) => prev.map((s) => (s.id === id ? res.server : s)));
      }
      return {
        connected: Boolean(res.connected),
        toolCount: res.tools?.length ?? res.server?.tools?.length ?? 0,
        latencyMs: res.latencyMs,
      };
    } catch (err) {
      await handleRefreshPluginsAndMcp().catch(() => undefined);
      return {
        connected: false,
        toolCount: 0,
        error: err instanceof Error ? err.message : "Failed to connect MCP server.",
      };
    }
  }

  async function handleDisconnectMcpServer(id: string) {
    const res = await api.mcp.disconnectServer(id);
    setMcpServers((prev) => prev.map((s) => (s.id === id ? res.server : s)));
  }

  async function handleDeleteMcpServer(id: string) {
    const target = mcpServers.find((s) => s.id === id);
    return new Promise<void>((resolve) => {
      setPendingDelete({
        title: "Permanently delete MCP server?",
        targetName: target?.name ?? id,
        warning:
          "This action cannot be undone. The server configuration and registered tools will be permanently removed.",
        confirmLabel: "Permanently delete",
        onConfirm: async () => {
          await api.mcp.deleteServer(id);
          setMcpServers((prev) => prev.filter((s) => s.id !== id));
          resolve();
        },
      });
    });
  }

  async function handleCallMcpTool(
    serverId: string,
    toolName: string,
    args: Record<string, unknown>,
  ) {
    return api.mcp.callTool(serverId, toolName, args);
  }

  async function handleInstallPlugin(payload: Parameters<typeof api.plugins.install>[0]) {
    const res = await api.plugins.install(payload);
    setPlugins(res.plugins);
  }

  async function handleUpdatePlugin(
    id: string,
    patch: Parameters<typeof api.plugins.update>[1],
  ) {
    const res = await api.plugins.update(id, patch);
    setPlugins((prev) => prev.map((p) => (p.id === id ? res.plugin : p)));
  }

  async function handleDeletePlugin(id: string) {
    const target = plugins.find((p) => p.id === id);
    return new Promise<void>((resolve) => {
      setPendingDelete({
        title: "Permanently delete plugin?",
        targetName: target?.name ?? id,
        warning:
          "This action cannot be undone. This plugin and its capability grants will be permanently removed.",
        confirmLabel: "Permanently delete",
        onConfirm: async () => {
          await api.plugins.remove(id);
          setPlugins((prev) => prev.filter((p) => p.id !== id));
          resolve();
        },
      });
    });
  }

  async function handleCallPlugin(id: string) {
    return api.plugins.call(id);
  }

  // ── Settings bridge, OAuth refresh & default chat prompt ──────────────────
  const handleRefreshHarnessBridge = useCallback(async () => {
    try {
      const status = await api.harnessBridgeStatus();
      setHarnessBridge(status);
    } catch {
      // ignore
    }
  }, [setHarnessBridge]);

  const handleRefreshOAuth = useCallback(async () => {
    try {
      const res = await api.oauth.list();
      if (res.ok) setOAuthConnections(res.connections);
    } catch {
      // ignore
    }
  }, [setOAuthConnections]);

  const bridgeLastCheckedRef = useRef(0);
  useEffect(() => {
    if (settingsOpen === null || !backendOnline) return;
    const now = Date.now();
    if (now - bridgeLastCheckedRef.current > 30_000) {
      bridgeLastCheckedRef.current = now;
      void handleRefreshHarnessBridge();
    }
    if (settingsOpen === "oauth") {
      void handleRefreshOAuth();
    }
  }, [settingsOpen, backendOnline, handleRefreshHarnessBridge, handleRefreshOAuth]);

  function handleSaveDefaultSystemPrompt(nextPrompt: string) {
    setDefaultChatSystemPrompt(nextPrompt);
    if (backendOnline) {
      void api.settings.update({ defaultChatSystemPrompt: nextPrompt }).catch(() => undefined);
    }
    showToast(
      nextPrompt.trim()
        ? "Saved default system prompt for all new chats"
        : "Cleared default system prompt for new chats",
    );
  }

  return {
    refreshWorkItems,
    handleStopBackgroundRun,
    handleCreateAutomation,
    handleDeleteAutomation,
    handleToggleAutomation,
    handleRunAutomation,
    handleCreateGoal,
    handleUpdateGoal,
    handleDeleteGoal,
    handleCreatePlan,
    handleUpdatePlan,
    handleDeletePlan,
    handleCreateTask,
    handleUpdateTask,
    handleDeleteTask,
    handleRefreshPluginsAndMcp,
    handleCreateMcpServer,
    handleImportMcpJson,
    handleToggleMcpServer,
    handleConnectMcpServer,
    handleDisconnectMcpServer,
    handleDeleteMcpServer,
    handleCallMcpTool,
    handleInstallPlugin,
    handleUpdatePlugin,
    handleDeletePlugin,
    handleCallPlugin,
    handleRefreshOAuth,
    handleSaveDefaultSystemPrompt,
  };
}
