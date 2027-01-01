import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  KeyRound,
  Loader2,
  Play,
  Plus,
  Save,
  Square,
  Webhook,
  Workflow,
} from "lucide-react";
import {
  api,
  resolveApiUrl,
  type CredentialPublicRecord,
  type WorkflowEdge,
  type WorkflowExecutionRecord,
  type WorkflowLiveEvent,
  type WorkflowNode,
  type WorkflowNodeRun,
  type WorkflowRecord,
} from "../lib/api";
import type {
  ApiProviderItem,
  ChatItem,
  McpServerItem,
  ModelCapabilityItem,
} from "../types";
import {
  NODE_H,
  NODE_SPECS,
  NODE_W,
  makeTemplateWorkflow,
  uid,
  type DragState,
  type LiveNodeStateMap,
  type NodeSpec,
  type WirePreviewState,
} from "./automation/workflowSpecs";
import { WorkflowCanvas } from "./automation/WorkflowCanvas";
import { NodeInspectorPanel } from "./automation/NodeInspectorPanel";
import {
  CredentialVaultModal,
  WorkflowExecutionsView,
  WorkflowLeftRail,
  useCredentialVaultState,
} from "./automation/WorkflowRailAndModals";

export function AutomationStudio({
  backendOnline = true,
  apiProviders = [],
  modelCapabilities = [],
  syncSeq = 0,
  liveEvent = null,
  onNotify,
}: {
  readonly backendOnline?: boolean;
  readonly apiProviders?: readonly ApiProviderItem[];
  readonly modelCapabilities?: readonly ModelCapabilityItem[];
  readonly syncSeq?: number;
  readonly liveEvent?: WorkflowLiveEvent | null;
  readonly onNotify?: (msg: string) => void;
}) {
  const [workflows, setWorkflows] = useState<readonly WorkflowRecord[]>([]);
  const [executions, setExecutions] = useState<readonly WorkflowExecutionRecord[]>([]);
  const [liveRunningIds, setLiveRunningIds] = useState<ReadonlySet<string>>(() => new Set());
  const [liveNodeStates, setLiveNodeStates] = useState<LiveNodeStateMap>({});
  const [stopping, setStopping] = useState(false);
  const [credentials, setCredentials] = useState<readonly CredentialPublicRecord[]>([]);
  const [mcpServers, setMcpServers] = useState<readonly McpServerItem[]>([]);
  const [agentChats, setAgentChats] = useState<readonly ChatItem[]>([]);
  const [schedulePreview, setSchedulePreview] = useState<{
    readonly expr: string;
    readonly timezone: string;
    readonly nextRuns: readonly string[];
  } | null>(null);
  const undoStackRef = useRef<WorkflowRecord[]>([]);
  const redoStackRef = useRef<WorkflowRecord[]>([]);
  const clipboardNodeRef = useRef<WorkflowNode | null>(null);
  const [, setHistoryTick] = useState(0);
  const vault = useCredentialVaultState({ setCredentials, onNotify });
  const { setCredModalOpen, resetCredForm } = vault;
  const [selectedWfId, setSelectedWfId] = useState<string | null>(null);
  const [draft, setDraft] = useState<WorkflowRecord | null>(null);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [running, setRunning] = useState(false);
  const [loading, setLoading] = useState(true);
  const [searchQuery, setSearchQuery] = useState("");
  const [studioTab, setStudioTab] = useState<"editor" | "executions">("editor");
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [paletteQuery, setPaletteQuery] = useState("");
  const [expandedExecId, setExpandedExecId] = useState<string | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);

  // Canvas pan / zoom / drag state
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 32, y: 32 });
  const canvasRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<DragState>(null);
  const [wirePreview, setWirePreview] = useState<WirePreviewState | null>(null);

  const modelOptions = useMemo(() => {
    const capById = new Map(modelCapabilities.map((m) => [m.id.toLowerCase(), m]));
    const seen = new Set<string>();
    const opts: { value: string; label: string; hint?: string }[] = [
      { value: "", label: "Auto (first configured)", hint: "Dynamic" },
    ];
    for (const p of apiProviders) {
      if (p.status !== "verified" && p.status !== "local") continue;
      const pLabel = p.name.replace(/\s+API$/i, "").trim();
      for (const rawId of p.models) {
        const id = String(rawId || "").trim();
        if (!id || seen.has(id.toLowerCase())) continue;
        seen.add(id.toLowerCase());
        const cap = capById.get(id.toLowerCase());
        opts.push({ value: id, label: cap?.label || id, hint: cap?.hint || pLabel });
      }
    }
    return opts;
  }, [apiProviders, modelCapabilities]);

  const loadAll = useCallback(async () => {
    if (!backendOnline) {
      setLoading(false);
      return;
    }
    try {
      const [res, credRes, mcpRes, chatRes] = await Promise.all([
        api.workflows.list(),
        api.credentials.list().catch(() => null),
        api.mcp.listServers().catch(() => null),
        api.chats.list().catch(() => null),
      ]);
      setWorkflows(res.workflows);
      setExecutions(res.executions);
      if (Array.isArray(res.runningIds)) {
        setLiveRunningIds(new Set(res.runningIds));
      }
      if (credRes) {
        setCredentials(credRes.credentials);
      }
      if (mcpRes && Array.isArray(mcpRes.servers)) {
        setMcpServers(mcpRes.servers);
      }
      if (chatRes && Array.isArray(chatRes.chats)) {
        setAgentChats(chatRes.chats);
      }
      if (res.workflows.length === 0) {
        setSelectedWfId(null);
        setDraft(null);
        setSelectedNodeId(null);
        setDirty(false);
      } else if (!selectedWfId || !res.workflows.some((w) => w.id === selectedWfId)) {
        setSelectedWfId(res.workflows[0].id);
        setDraft(res.workflows[0]);
        setSelectedNodeId(null);
        setDirty(false);
      }
    } catch {
      // keep current state
    } finally {
      setLoading(false);
    }
  }, [backendOnline, selectedWfId]);

  useEffect(() => {
    void loadAll();
  }, [backendOnline, syncSeq]);

  useEffect(() => {
    if (!liveEvent) return;
    if (liveEvent.kind === "run") {
      setLiveRunningIds((prev) => {
        const next = new Set(prev);
        if (liveEvent.running) {
          next.add(liveEvent.workflowId);
        } else {
          next.delete(liveEvent.workflowId);
        }
        return next;
      });
      if (liveEvent.running) {
        setLiveNodeStates((prev) => ({ ...prev, [liveEvent.workflowId]: {} }));
      }
      return;
    }
    setLiveNodeStates((prev) => {
      const curWf = prev[liveEvent.workflowId] ?? {};
      return {
        ...prev,
        [liveEvent.workflowId]: {
          ...curWf,
          [liveEvent.nodeId]: {
            status: liveEvent.status,
            durationMs: liveEvent.durationMs,
            error: liveEvent.error,
          },
        },
      };
    });
  }, [liveEvent]);

  async function handleStopWorkflow() {
    if (!draft || stopping) return;
    setStopping(true);
    try {
      await api.workflows.stop(draft.id);
      onNotify?.(`Stopping "${draft.name}"…`);
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to stop workflow.");
    } finally {
      setStopping(false);
    }
  }

  useEffect(() => {
    if (!selectedWfId) return;
    const found = workflows.find((w) => w.id === selectedWfId);
    if (found && !dirty) {
      setDraft(found);
    }
  }, [selectedWfId, workflows, dirty]);

  const activeExecs = useMemo(
    () => (draft ? executions.filter((e) => e.workflowId === draft.id) : []),
    [draft, executions],
  );

  const lastRunByNode = useMemo(() => {
    const map = new Map<string, WorkflowNodeRun>();
    const latest = activeExecs[0];
    if (latest) {
      for (const nr of latest.nodeRuns) {
        map.set(nr.nodeId, nr);
      }
    }
    return map;
  }, [activeExecs]);

  const selectedNode = useMemo(
    () => draft?.nodes.find((n) => n.id === selectedNodeId) ?? null,
    [draft, selectedNodeId],
  );

  const filteredWorkflows = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return workflows;
    return workflows.filter(
      (w) =>
        w.name.toLowerCase().includes(q) ||
        w.description.toLowerCase().includes(q),
    );
  }, [workflows, searchQuery]);

  const filteredPaletteSpecs = useMemo(() => {
    const q = paletteQuery.trim().toLowerCase();
    if (!q) return NODE_SPECS;
    return NODE_SPECS.filter(
      (s) =>
        s.label.toLowerCase().includes(q) ||
        s.short.toLowerCase().includes(q) ||
        s.category.toLowerCase().includes(q),
    );
  }, [paletteQuery]);

  function updateDraft(fn: (cur: WorkflowRecord) => WorkflowRecord) {
    setDraft((prev) => {
      if (!prev) return prev;
      undoStackRef.current.push(prev);
      if (undoStackRef.current.length > 40) undoStackRef.current.shift();
      redoStackRef.current = [];
      setHistoryTick((t) => t + 1);
      return fn(prev);
    });
    setDirty(true);
  }

  const handleUndo = useCallback(() => {
    setDraft((cur) => {
      const prev = undoStackRef.current.pop();
      if (!prev || !cur) return cur;
      redoStackRef.current.push(cur);
      setHistoryTick((t) => t + 1);
      setDirty(true);
      return prev;
    });
  }, []);

  const handleRedo = useCallback(() => {
    setDraft((cur) => {
      const next = redoStackRef.current.pop();
      if (!next || !cur) return cur;
      undoStackRef.current.push(cur);
      setHistoryTick((t) => t + 1);
      setDirty(true);
      return next;
    });
  }, []);

  const handleAutoLayout = useCallback(() => {
    updateDraft((cur) => {
      const inDeg = new Map<string, number>();
      const outMap = new Map<string, string[]>();
      for (const n of cur.nodes) {
        inDeg.set(n.id, 0);
        outMap.set(n.id, []);
      }
      for (const e of cur.edges) {
        if (inDeg.has(e.target) && outMap.has(e.source)) {
          inDeg.set(e.target, (inDeg.get(e.target) ?? 0) + 1);
          outMap.get(e.source)!.push(e.target);
        }
      }
      const depth = new Map<string, number>();
      const queue: string[] = [];
      for (const n of cur.nodes) {
        if ((inDeg.get(n.id) ?? 0) === 0 || n.type.startsWith("trigger_")) {
          depth.set(n.id, 0);
          queue.push(n.id);
        }
      }
      let head = 0;
      while (head < queue.length) {
        const id = queue[head++];
        const d = depth.get(id) ?? 0;
        for (const nxt of outMap.get(id) ?? []) {
          if (!depth.has(nxt) || (depth.get(nxt) ?? 0) < d + 1) {
            if (d + 1 <= 24) {
              depth.set(nxt, d + 1);
              queue.push(nxt);
            }
          }
        }
      }
      const colRows = new Map<number, number>();
      const nodes = cur.nodes.map((n) => {
        const col = depth.get(n.id) ?? 0;
        const row = colRows.get(col) ?? 0;
        colRows.set(col, row + 1);
        return { ...n, x: 60 + col * 290, y: 90 + row * 114 };
      });
      return { ...cur, nodes };
    });
    onNotify?.("Auto-arranged workflow nodes.");
  }, [onNotify]);

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      const target = e.target as HTMLElement | null;
      const isField =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);
      if (isField) return;
      if ((e.key === "Delete" || e.key === "Backspace") && selectedNodeId && draft) {
        e.preventDefault();
        updateDraft((cur) => ({
          ...cur,
          nodes: cur.nodes.filter((n) => n.id !== selectedNodeId),
          edges: cur.edges.filter(
            (edge) => edge.source !== selectedNodeId && edge.target !== selectedNodeId,
          ),
        }));
        setSelectedNodeId(null);
        return;
      }
      if (!e.ctrlKey && !e.metaKey) return;
      const k = e.key.toLowerCase();
      if (k === "z" && !e.shiftKey) {
        e.preventDefault();
        handleUndo();
      } else if ((k === "z" && e.shiftKey) || k === "y") {
        e.preventDefault();
        handleRedo();
      } else if (k === "c" && selectedNodeId && draft) {
        const found = draft.nodes.find((n) => n.id === selectedNodeId);
        if (found) {
          clipboardNodeRef.current = found;
          onNotify?.(`Copied node "${found.label}".`);
        }
      } else if (k === "v" && clipboardNodeRef.current && draft) {
        e.preventDefault();
        const src = clipboardNodeRef.current;
        const nid = `n-${Math.random().toString(36).slice(2, 9)}`;
        const copy: WorkflowNode = {
          ...src,
          id: nid,
          label: `${src.label} (copy)`,
          x: src.x + 36,
          y: src.y + 36,
          config: { ...(src.config ?? {}) },
        };
        clipboardNodeRef.current = copy;
        updateDraft((cur) => ({ ...cur, nodes: [...cur.nodes, copy] }));
        setSelectedNodeId(nid);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [draft, handleRedo, handleUndo, onNotify, selectedNodeId]);

  useEffect(() => {
    if (!selectedNode || selectedNode.type !== "trigger_schedule" || !backendOnline) {
      setSchedulePreview(null);
      return;
    }
    const expr =
      typeof selectedNode.config?.schedule === "string"
        ? selectedNode.config.schedule.trim()
        : "";
    if (!expr) {
      setSchedulePreview(null);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void api.workflows
        .schedulePreview(expr)
        .then((res) => {
          if (!cancelled) {
            setSchedulePreview({ expr, timezone: res.timezone, nextRuns: res.nextRuns });
          }
        })
        .catch(() => {
          if (!cancelled) setSchedulePreview(null);
        });
    }, 240);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [backendOnline, selectedNode]);

  function selectWorkflow(wf: WorkflowRecord) {
    if (dirty && draft && wf.id !== draft.id) {
      const ok = window.confirm(
        `Discard unsaved changes to "${draft.name}" and switch to "${wf.name}"?`,
      );
      if (!ok) return;
    }
    undoStackRef.current = [];
    redoStackRef.current = [];
    setHistoryTick((t) => t + 1);
    setSelectedWfId(wf.id);
    setDraft(wf);
    setDirty(false);
    setSelectedNodeId(null);
    setPaletteOpen(false);
    setStudioTab("editor");
  }

  async function handleCreateWorkflow(kind: "blank" | "web_check" | "webhook_ai" | "sys_health") {
    const tpl = makeTemplateWorkflow(kind);
    if (!backendOnline) {
      setWorkflows((prev) => [tpl, ...prev]);
      selectWorkflow(tpl);
      return;
    }
    try {
      const res = await api.workflows.create(tpl);
      setWorkflows(res.workflows);
      selectWorkflow(res.workflow);
      onNotify?.(`Created workflow "${res.workflow.name}"`);
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to create workflow");
    }
  }

  async function handleSave(override?: WorkflowRecord): Promise<WorkflowRecord | null> {
    const target = override ?? draft;
    if (!target) return null;
    if (!backendOnline) {
      setWorkflows((prev) => prev.map((w) => (w.id === target.id ? target : w)));
      setDirty(false);
      return target;
    }
    setSaving(true);
    try {
      const res = await api.workflows.save(target.id, target);
      setWorkflows(res.workflows);
      setDraft(res.workflow);
      setDirty(false);
      onNotify?.(`Saved "${res.workflow.name}"`);
      return res.workflow;
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to save workflow");
      return null;
    } finally {
      setSaving(false);
    }
  }

  async function handleToggleActive() {
    if (!draft) return;
    const next = { ...draft, active: !draft.active };
    setDraft(next);
    await handleSave(next);
  }

  async function handleDeleteWorkflow(wf: WorkflowRecord) {
    if (!backendOnline) {
      const next = workflows.filter((w) => w.id !== wf.id);
      setWorkflows(next);
      if (selectedWfId === wf.id) {
        setSelectedWfId(next[0]?.id ?? null);
        setDraft(next[0] ?? null);
        setSelectedNodeId(null);
      }
      return;
    }
    try {
      const res = await api.workflows.delete(wf.id);
      setWorkflows(res.workflows);
      setExecutions((prev) => prev.filter((e) => e.workflowId !== wf.id));
      if (selectedWfId === wf.id) {
        setSelectedWfId(res.workflows[0]?.id ?? null);
        setDraft(res.workflows[0] ?? null);
        setSelectedNodeId(null);
        setDirty(false);
      }
      onNotify?.(`Deleted "${wf.name}"`);
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to delete workflow");
    }
  }

  async function handleDuplicateWorkflow(wf: WorkflowRecord) {
    const copy: WorkflowRecord = {
      ...wf,
      id: uid("wf"),
      name: `${wf.name} (copy)`,
      active: false,
      lastRunAt: undefined,
      lastStatus: undefined,
    };
    if (!backendOnline) {
      setWorkflows((prev) => [copy, ...prev]);
      selectWorkflow(copy);
      return;
    }
    try {
      const res = await api.workflows.create(copy);
      setWorkflows(res.workflows);
      selectWorkflow(res.workflow);
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to duplicate workflow");
    }
  }

  async function handleExecute() {
    if (!draft || running) return;
    setRunning(true);
    try {
      if (dirty) {
        await handleSave(draft);
      }
      const res = await api.workflows.run(draft.id, { manual: true });
      setWorkflows(res.workflows);
      setExecutions((prev) => [
        res.execution,
        ...prev.filter((e) => e.id !== res.execution.id),
      ]);
      const updated = res.workflows.find((w) => w.id === draft.id);
      if (updated) {
        setDraft(updated);
      }
      onNotify?.(
        res.execution.status === "success"
          ? `Workflow succeeded (${res.execution.durationMs}ms)`
          : `Workflow finished with error`,
      );
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Execution failed");
    } finally {
      setRunning(false);
    }
  }

  async function handleClearExecutions() {
    if (!draft) return;
    try {
      await api.workflows.clearExecutions(draft.id);
      setExecutions((prev) => prev.filter((e) => e.workflowId !== draft.id));
      onNotify?.("Execution history cleared");
    } catch {
      onNotify?.("Could not clear executions");
    }
  }

  function addNodeFromPalette(spec: NodeSpec) {
    if (!draft) return;
    const baseX = Math.round(((-pan.x + 260) / zoom) / 10) * 10;
    const baseY = Math.round(((-pan.y + 180) / zoom) / 10) * 10;
    const offset = (draft.nodes.length % 5) * 28;
    const newNode: WorkflowNode = {
      id: uid("n"),
      type: spec.type,
      label: spec.label,
      x: Math.max(20, baseX + offset),
      y: Math.max(20, baseY + offset),
      config: { ...spec.defaultConfig },
    };
    updateDraft((cur) => {
      const nextEdges = [...cur.edges];
      if (selectedNodeId && !spec.type.startsWith("trigger_")) {
        const src = cur.nodes.find((n) => n.id === selectedNodeId);
        if (src) {
          const port: WorkflowEdge["sourcePort"] = src.type === "if_condition" ? "true" : "out";
          nextEdges.push({ id: uid("e"), source: src.id, sourcePort: port, target: newNode.id });
        }
      }
      return { ...cur, nodes: [...cur.nodes, newNode], edges: nextEdges };
    });
    setSelectedNodeId(newNode.id);
    setPaletteOpen(false);
    setPaletteQuery("");
  }

  function deleteNode(nodeId: string) {
    updateDraft((cur) => ({
      ...cur,
      nodes: cur.nodes.filter((n) => n.id !== nodeId),
      edges: cur.edges.filter((e) => e.source !== nodeId && e.target !== nodeId),
    }));
    if (selectedNodeId === nodeId) setSelectedNodeId(null);
  }

  function deleteEdge(edgeId: string) {
    updateDraft((cur) => ({
      ...cur,
      edges: cur.edges.filter((e) => e.id !== edgeId),
    }));
  }

  function updateNodeConfig(nodeId: string, key: string, value: unknown) {
    updateDraft((cur) => ({
      ...cur,
      nodes: cur.nodes.map((n) =>
        n.id === nodeId ? { ...n, config: { ...n.config, [key]: value } } : n,
      ),
    }));
  }

  function updateNodeLabel(nodeId: string, label: string) {
    updateDraft((cur) => ({
      ...cur,
      nodes: cur.nodes.map((n) => (n.id === nodeId ? { ...n, label } : n)),
    }));
  }

  function fitCanvas() {
    if (!draft || draft.nodes.length === 0 || !canvasRef.current) {
      setZoom(1);
      setPan({ x: 32, y: 32 });
      return;
    }
    const rect = canvasRef.current.getBoundingClientRect();
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    for (const n of draft.nodes) {
      minX = Math.min(minX, n.x);
      minY = Math.min(minY, n.y);
      maxX = Math.max(maxX, n.x + NODE_W);
      maxY = Math.max(maxY, n.y + NODE_H);
    }
    const contentW = Math.max(200, maxX - minX + 80);
    const contentH = Math.max(160, maxY - minY + 80);
    const nextZoom = Math.min(1.1, Math.max(0.55, Math.min(rect.width / contentW, rect.height / contentH)));
    setZoom(Number(nextZoom.toFixed(2)));
    setPan({
      x: Math.round((rect.width - (maxX - minX) * nextZoom) / 2 - minX * nextZoom),
      y: Math.round((rect.height - (maxY - minY) * nextZoom) / 2 - minY * nextZoom),
    });
  }

  function toCanvasCoords(clientX: number, clientY: number) {
    const rect = canvasRef.current?.getBoundingClientRect();
    if (!rect) return { x: 0, y: 0 };
    return {
      x: (clientX - rect.left - pan.x) / zoom,
      y: (clientY - rect.top - pan.y) / zoom,
    };
  }

  function handleCanvasPointerMove(e: React.PointerEvent) {
    const d = dragRef.current;
    if (!d) return;
    if (d.kind === "node") {
      const dx = (e.clientX - d.startX) / zoom;
      const dy = (e.clientY - d.startY) / zoom;
      const nx = Math.round((d.origX + dx) / 4) * 4;
      const ny = Math.round((d.origY + dy) / 4) * 4;
      setDraft((prev) =>
        prev
          ? {
              ...prev,
              nodes: prev.nodes.map((n) => (n.id === d.nodeId ? { ...n, x: nx, y: ny } : n)),
            }
          : prev,
      );
      setDirty(true);
    } else if (d.kind === "pan") {
      setPan({
        x: d.origPanX + (e.clientX - d.startX),
        y: d.origPanY + (e.clientY - d.startY),
      });
    } else if (d.kind === "wire") {
      const pt = toCanvasCoords(e.clientX, e.clientY);
      d.curX = pt.x;
      d.curY = pt.y;
      setWirePreview({ sourceId: d.sourceId, sourcePort: d.sourcePort, curX: pt.x, curY: pt.y });
    }
  }

  function handleCanvasPointerUp() {
    if (dragRef.current?.kind === "wire") {
      setWirePreview(null);
    }
    dragRef.current = null;
  }

  function finishWireTo(targetId: string) {
    const d = dragRef.current;
    if (!d || d.kind !== "wire") return;
    if (d.sourceId !== targetId) {
      updateDraft((cur) => {
        const exists = cur.edges.some(
          (e) =>
            e.source === d.sourceId &&
            e.sourcePort === d.sourcePort &&
            e.target === targetId,
        );
        if (exists) return cur;
        return {
          ...cur,
          edges: [
            ...cur.edges,
            { id: uid("e"), source: d.sourceId, sourcePort: d.sourcePort, target: targetId },
          ],
        };
      });
    }
    dragRef.current = null;
    setWirePreview(null);
  }

  function copyText(id: string, val: string) {
    void navigator.clipboard.writeText(val).then(() => {
      setCopiedId(id);
      window.setTimeout(() => setCopiedId((c) => (c === id ? null : c)), 1400);
    });
  }

  const credOptions = useMemo(() => {
    return [
      { value: "", label: "None", hint: "No auth" },
      ...credentials.map((cr) => ({
        value: cr.id,
        label: cr.name,
        hint: cr.kind.replace(/_/g, " "),
      })),
    ];
  }, [credentials]);

  const webhookUrl = draft ? resolveApiUrl(`/api/webhooks/${draft.id}`) : "";

  return (
    <div className="zbFlowShell">
      <WorkflowLeftRail
        filteredWorkflows={filteredWorkflows}
        draft={draft}
        loading={loading}
        liveRunningIds={liveRunningIds}
        searchQuery={searchQuery}
        setSearchQuery={setSearchQuery}
        credentials={credentials}
        selectWorkflow={selectWorkflow}
        handleCreateWorkflow={handleCreateWorkflow}
        handleDuplicateWorkflow={handleDuplicateWorkflow}
        handleDeleteWorkflow={handleDeleteWorkflow}
        resetCredForm={resetCredForm}
        setCredModalOpen={setCredModalOpen}
      />

      {/* MAIN AREA */}
      <div className="zbFlowMain">
        {!draft ? (
          <div className="zbFlowEmptyStage">
            <div className="zbFlowEmptyIcon">
              <Workflow size={28} />
            </div>
            <h2>Build real visual automations</h2>
            <p>
              Chain schedules, webhooks, HTTP requests, AI agents, PowerShell scripts, IF branches,
              and notifications locally — or just ask your agent to build one and you&apos;ll see it right here.
            </p>
            <div className="zbFlowEmptyActions">
              <button
                type="button"
                className="zbBtn zbBtn--primary"
                onClick={() => void handleCreateWorkflow("blank")}
              >
                <Plus size={14} /> Create blank workflow
              </button>
              <button
                type="button"
                className="zbBtn"
                onClick={() => void handleCreateWorkflow("webhook_ai")}
              >
                <Webhook size={14} /> Start from Webhook → AI → Notify
              </button>
            </div>
          </div>
        ) : (
          <>
            {/* TOOLBAR */}
            <header className="zbFlowToolbar">
              <div className="zbFlowToolbarLeft">
                <input
                  type="text"
                  className="zbFlowTitleInput"
                  aria-label="Workflow name"
                  value={draft.name}
                  onChange={(e) => updateDraft((c) => ({ ...c, name: e.target.value }))}
                />
                <button
                  type="button"
                  role="switch"
                  aria-checked={draft.active}
                  className={`zbFlowSwitch${draft.active ? " zbFlowSwitch--on" : ""}`}
                  onClick={() => void handleToggleActive()}
                  title={draft.active ? "Deactivate schedule/webhook automation" : "Activate automation"}
                >
                  <span className="zbFlowSwitchThumb" />
                  <span>{draft.active ? "Active" : "Inactive"}</span>
                </button>
              </div>

              <div className="zbFlowSeg" role="tablist" aria-label="Workflow views">
                <button
                  type="button"
                  role="tab"
                  aria-selected={studioTab === "editor"}
                  className={`zbFlowSegBtn${studioTab === "editor" ? " zbFlowSegBtn--active" : ""}`}
                  onClick={() => setStudioTab("editor")}
                >
                  <Workflow size={13} /> Editor
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={studioTab === "executions"}
                  className={`zbFlowSegBtn${studioTab === "executions" ? " zbFlowSegBtn--active" : ""}`}
                  onClick={() => setStudioTab("executions")}
                >
                  <Activity size={13} /> Executions ({activeExecs.length})
                </button>
              </div>

              <div className="zbFlowToolbarRight">
                <button
                  type="button"
                  className="zbBtn"
                  onClick={() => {
                    resetCredForm();
                    setCredModalOpen(true);
                  }}
                  title="Encrypted credential vault (Windows DPAPI)"
                >
                  <KeyRound size={13} />
                  {credentials.length > 0 ? `Credentials (${credentials.length})` : "Credentials"}
                </button>
                {studioTab === "editor" ? (
                  <button
                    type="button"
                    className="zbBtn"
                    onClick={() => setPaletteOpen((v) => !v)}
                  >
                    <Plus size={13.5} /> Add node
                  </button>
                ) : null}
                <button
                  type="button"
                  className={`zbBtn${dirty ? " zbBtn--accentOutline" : ""}`}
                  disabled={saving}
                  onClick={() => void handleSave()}
                  title="Save workflow"
                >
                  {saving ? <Loader2 size={13} className="zbSpin" /> : <Save size={13} />}
                  {dirty ? "Save*" : "Saved"}
                </button>
                {running || liveRunningIds.has(draft.id) ? (
                  <button
                    type="button"
                    className="zbBtn zbFlowStopBtn"
                    disabled={stopping}
                    onClick={() => void handleStopWorkflow()}
                    title="Cancel in-flight workflow run"
                  >
                    {stopping ? <Loader2 size={13} className="zbSpin" /> : <Square size={11.5} fill="currentColor" />}
                    {stopping ? "Stopping…" : "Stop"}
                  </button>
                ) : (
                  <button
                    type="button"
                    className="zbBtn zbBtn--primary"
                    disabled={draft.nodes.length === 0}
                    onClick={() => void handleExecute()}
                  >
                    <Play size={13} fill="currentColor" />
                    Execute
                  </button>
                )}
              </div>
            </header>

            {studioTab === "editor" ? (
              <div className="zbFlowEditorRow">
                <WorkflowCanvas
                  draft={draft}
                  canvasRef={canvasRef}
                  dragRef={dragRef}
                  undoStackRef={undoStackRef}
                  redoStackRef={redoStackRef}
                  handleUndo={handleUndo}
                  handleRedo={handleRedo}
                  handleAutoLayout={handleAutoLayout}
                  handleCanvasPointerMove={handleCanvasPointerMove}
                  handleCanvasPointerUp={handleCanvasPointerUp}
                  toCanvasCoords={toCanvasCoords}
                  finishWireTo={finishWireTo}
                  fitCanvas={fitCanvas}
                  zoom={zoom}
                  setZoom={setZoom}
                  pan={pan}
                  paletteOpen={paletteOpen}
                  setPaletteOpen={setPaletteOpen}
                  paletteQuery={paletteQuery}
                  setPaletteQuery={setPaletteQuery}
                  filteredPaletteSpecs={filteredPaletteSpecs}
                  addNodeFromPalette={addNodeFromPalette}
                  selectedNodeId={selectedNodeId}
                  setSelectedNodeId={setSelectedNodeId}
                  wirePreview={wirePreview}
                  setWirePreview={setWirePreview}
                  deleteEdge={deleteEdge}
                  running={running}
                  liveRunningIds={liveRunningIds}
                  liveNodeStates={liveNodeStates}
                  lastRunByNode={lastRunByNode}
                />

                {selectedNode ? (
                  <NodeInspectorPanel
                    selectedNode={selectedNode}
                    draft={draft}
                    lastRunByNode={lastRunByNode}
                    setSelectedNodeId={setSelectedNodeId}
                    deleteNode={deleteNode}
                    updateNodeLabel={updateNodeLabel}
                    updateNodeConfig={updateNodeConfig}
                    webhookUrl={webhookUrl}
                    copiedId={copiedId}
                    copyText={copyText}
                    schedulePreview={schedulePreview}
                    modelOptions={modelOptions}
                    credOptions={credOptions}
                    credentials={credentials}
                    mcpServers={mcpServers}
                    agentChats={agentChats}
                    resetCredForm={resetCredForm}
                    setCredModalOpen={setCredModalOpen}
                  />
                ) : null}
              </div>
            ) : (
              <WorkflowExecutionsView
                activeExecs={activeExecs}
                expandedExecId={expandedExecId}
                setExpandedExecId={setExpandedExecId}
                handleClearExecutions={handleClearExecutions}
              />
            )}
          </>
        )}
      </div>

      <CredentialVaultModal
        vault={vault}
        credentials={credentials}
        copiedId={copiedId}
        copyText={copyText}
      />
    </div>
  );
}
