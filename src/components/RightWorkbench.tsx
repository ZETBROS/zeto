import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { api } from "../lib/api";
import type {
  AutomationItem,
  CanvasArtifact,
  DiffFile,
  GitStatusResponse,
  GoalItem,
  PermissionLevel,
  PlanItem,
  PowerShellTab,
  RightDeckMode,
  SubAgentRecord,
  TaskItem,
  WorkItemInspectorRequest,
} from "../types";
import {
  WORKBENCH_STORE_BY_THREAD,
  defaultThreadWorkbench,
  useBrowserTabController,
  type WorkbenchTab,
} from "./workbench/useBrowserTabController";
import { WorkbenchCoreTabs, type WorkbenchFileDoc, type WorkbenchFsCacheEntry } from "./workbench/WorkbenchCoreTabs";
import { matchDiffFileByPath } from "./workbench/DiffCodeViewer";
import { useOpenFileDocs } from "./workbench/useOpenFileDocs";
import { WorkbenchBrowserAndCanvasTabs } from "./workbench/WorkbenchBrowserAndCanvasTabs";
import { WorkItemInspectorTab } from "./workbench/WorkItemInspectorTab";
import { WorkbenchTabBar } from "./workbench/WorkbenchTabBar";

const LAST_OPEN_FILE_SEQ_BY_THREAD = new Map<string, number>();

export function RightWorkbench({
  threadKey = "default",
  width,
  maximized = false,
  overlayBlocked = false,
  onToggleMaximize,
  deckMode,
  deckOpenSeq = 0,
  onChangeDeckMode,
  onCollapseRight,
  workspacePath,
  changedFiles,
  gitStatus,
  gitLoading,
  activeBranch,
  availableBranches,
  onRefreshGit,
  onCheckoutBranch,
  onToggleStageFile,
  onClearTrackedDiffs,
  onCommitChanges,
  onSendDiffComment,
  activePermissionLevel,
  psTabs,
  psRunning,
  onSelectPsTab,
  onCreatePsTab,
  onClosePsTab,
  onClearPsTab,
  onRunPsCommand,
  canvasArtifact,
  canvasOpenSeq,
  onUpdateCanvasArtifact,
  onSyncCanvasContent,
  openFileRequest,
  openCommandRequest,
  liveAgentCommand,
  subAgents = [],
  openSubAgentRequest,
  browserRefreshReq,
  agentBrowserControlling = false,
  browserCursorReq,
  onTakeBrowserControl,
  goals = [],
  plans = [],
  tasks = [],
  automations = [],
  openWorkItemRequest,
  onUpdateGoal,
  onDeleteGoal,
  onUpdatePlan,
  onApprovePlan, onRequestPlanChanges,
  onDeletePlan,
  onUpdateTask,
  onDeleteTask,
  onToggleAutomation,
  onDeleteAutomation,
}: {
  readonly threadKey?: string;
  readonly width: number;
  readonly maximized?: boolean;
  readonly overlayBlocked?: boolean;
  readonly onToggleMaximize?: () => void;
  readonly deckMode: RightDeckMode;
  readonly deckOpenSeq?: number;
  readonly onChangeDeckMode: (next: RightDeckMode) => void;
  readonly browserRatio?: number;
  readonly onBrowserRatioChange?: (nextRatio: number) => void;
  readonly onCollapseRight: () => void;
  readonly workspacePath: string;
  readonly changedFiles: readonly DiffFile[];
  readonly gitStatus: GitStatusResponse | null;
  readonly gitLoading: boolean;
  readonly activeBranch: string;
  readonly availableBranches: readonly string[];
  readonly onRefreshGit: () => void;
  readonly onCheckoutBranch: (branch: string) => void;
  readonly onToggleStageFile: (fileId: string, filePath: string, nextStaged: boolean) => void;
  readonly onClearTrackedDiffs?: () => void;
  readonly onCommitChanges: (message?: string) => void;
  readonly onOpenExternal?: (app: "vscode" | "explorer") => void;
  readonly onSendDiffComment: (filePath: string, comment: string) => void;
  readonly browserHeadless: boolean;
  readonly onBrowserHeadlessChange: (headless: boolean) => void;
  readonly activePermissionLevel: PermissionLevel;
  readonly psTabs: readonly PowerShellTab[];
  readonly activePsId?: string;
  readonly psRunning: boolean;
  readonly onSelectPsTab: (id: string) => void;
  readonly onCreatePsTab: () => Promise<PowerShellTab>;
  readonly onClosePsTab: (id: string) => void;
  readonly onClearPsTab: (id: string) => void;
  readonly onRunPsCommand: (tabId: string, command: string) => void;
  readonly canvasArtifact: CanvasArtifact | null;
  readonly canvasOpenSeq: number;
  readonly onUpdateCanvasArtifact: (artifact: CanvasArtifact) => void;
  readonly onSyncCanvasContent?: (content: string) => void;
  readonly openFileRequest?: { readonly path: string; readonly mode?: "file" | "diff"; readonly seq: number } | null;
  readonly openCommandRequest?: {
    readonly command?: string;
    readonly cwd?: string;
    readonly running?: boolean;
    readonly output?: string;
    readonly seq: number;
  } | null;
  readonly liveAgentCommand?: {
    readonly command: string;
    readonly cwd?: string;
  } | null;
  readonly subAgents?: readonly SubAgentRecord[];
  readonly openSubAgentRequest?: { readonly subAgentId: string; readonly name: string; readonly seq: number } | null;
  readonly browserRefreshReq?: {
    readonly seq: number;
    readonly newTab?: boolean;
    readonly url?: string;
    readonly closeBrowser?: boolean;
    readonly allTabs?: boolean;
  } | null;
  readonly agentBrowserControlling?: boolean;
  readonly browserCursorReq?: {
    readonly seq: number;
    readonly x?: number | null;
    readonly y?: number | null;
    readonly selector?: string | null;
    readonly text?: string | null;
    readonly label?: string | null;
    readonly clicking?: boolean;
    readonly performClick?: boolean;
  } | null;
  readonly onTakeBrowserControl?: () => void;
  readonly goals?: readonly GoalItem[];
  readonly plans?: readonly PlanItem[];
  readonly tasks?: readonly TaskItem[];
  readonly automations?: readonly AutomationItem[];
  readonly openWorkItemRequest?: WorkItemInspectorRequest | null;
  readonly onUpdateGoal?: (
    id: string,
    patch: Partial<Pick<GoalItem, "title" | "description" | "status" | "targetDate">>,
  ) => void;
  readonly onDeleteGoal?: (id: string) => void;
  readonly onUpdatePlan?: (
    id: string,
    patch: Partial<Pick<PlanItem, "title" | "summary" | "status" | "steps">>,
  ) => void;
  readonly onApprovePlan?: (plan: PlanItem) => void;
  readonly onRequestPlanChanges?: (plan: PlanItem, feedback: string) => void;
  readonly onDeletePlan?: (id: string) => void;
  readonly onUpdateTask?: (
    id: string,
    patch: Partial<Pick<TaskItem, "title" | "description" | "status" | "priority" | "dueDate">>,
  ) => void;
  readonly onDeleteTask?: (id: string) => void;
  readonly onToggleAutomation?: (id: string) => void;
  readonly onDeleteAutomation?: (id: string) => void;
}) {
  // ── BROWSER-STYLE UNIFIED TOP TAB STRIP (PERSISTED PER CHAT THREAD) ──────
  const initialSaved = WORKBENCH_STORE_BY_THREAD.get(threadKey) ?? defaultThreadWorkbench();
  const [tabs, setTabs] = useState<readonly WorkbenchTab[]>(() => initialSaved.tabs);
  const tabsRef = useRef<readonly WorkbenchTab[]>(tabs);
  tabsRef.current = tabs;
  const [activeTabId, setActiveTabId] = useState<string>(() => initialSaved.activeTabId);
  const [omniQuery, setOmniQuery] = useState("");
  const [creatingPs, setCreatingPs] = useState(false);
  const [canvasViewMode, setCanvasViewMode] = useState<"preview" | "code">("preview");
  const [canvasDraftCode, setCanvasDraftCode] = useState("");
  const [canvasCopied, setCanvasCopied] = useState(false);
  const [canvasSlideIdx, setCanvasSlideIdx] = useState(0);
  const [canvasCreatingDoc, setCanvasCreatingDoc] = useState<string | null>(null);

  // Sync external Canvas open requests from chat code boxes / visuals / documents
  const prevCanvasSeqRef = useRef(0);
  useEffect(() => {
    if (!canvasArtifact) return;
    setCanvasDraftCode(canvasArtifact.content || "");
    setCanvasSlideIdx(0);
    setCanvasViewMode(canvasArtifact.kind === "code" ? "code" : "preview");
    if (canvasOpenSeq > prevCanvasSeqRef.current) {
      prevCanvasSeqRef.current = canvasOpenSeq;
      const label = canvasArtifact.title.slice(0, 22) || "Canvas";
      const cur = tabsRef.current;
      const existing = cur.find((t) => t.kind === "canvas");
      if (existing) {
        setTabs(cur.map((t) => (t.id === existing.id ? { ...t, title: label } : t)));
        setActiveTabId(existing.id);
      } else {
        const id = `tab-canvas-${Date.now()}`;
        setTabs([...cur, { id, kind: "canvas", title: label }]);
        setActiveTabId(id);
      }
    }
  }, [canvasArtifact, canvasOpenSeq]);

  // Sync external work-item open requests (Goal / Plan / Task / Schedule)
  const prevWorkReqSeqRef = useRef(0);
  useEffect(() => {
    if (!openWorkItemRequest || openWorkItemRequest.seq <= prevWorkReqSeqRef.current) return;
    prevWorkReqSeqRef.current = openWorkItemRequest.seq;
    const { kind, id } = openWorkItemRequest;
    const label =
      kind === "goal"
        ? goals.find((g) => g.id === id)?.title || "Goal"
        : kind === "plan"
          ? plans.find((p) => p.id === id)?.title || "Plan"
          : kind === "task"
            ? tasks.find((t) => t.id === id)?.title || "Task"
            : automations.find((a) => a.id === id)?.name || "Schedule";
    const shortTitle = label.slice(0, 22);
    const cur = tabsRef.current;
    const existing = cur.find((t) => t.kind === "work" && t.itemKind === kind && t.itemId === id);
    if (existing) {
      setTabs(cur.map((t) => (t.id === existing.id ? { ...t, title: shortTitle } : t)));
      setActiveTabId(existing.id);
    } else {
      const tabId = `tab-work-${kind}-${id}`;
      setTabs([...cur, { id: tabId, kind: "work", itemKind: kind, itemId: id, title: shortTitle }]);
      setActiveTabId(tabId);
    }
  }, [openWorkItemRequest, goals, plans, tasks, automations]);

  // Keep default Files tabs synced when active workspace changes
  const prevWorkspaceRef = useRef<string>(workspacePath);
  useEffect(() => {
    const prevWs = prevWorkspaceRef.current;
    if (prevWs === workspacePath) return;
    prevWorkspaceRef.current = workspacePath;
    setTabs((prev) =>
      prev.map((t) =>
        t.kind === "files" && t.dirPath === prevWs ? { ...t, dirPath: workspacePath } : t,
      ),
    );
  }, [workspacePath]);

  // Keep PowerShell tab titles synced cleanly (only re-render if a title actually changed)
  useEffect(() => {
    setTabs((prev) => {
      let changed = false;
      const next = prev.map((t) => {
        if (t.kind !== "powershell") return t;
        const match = psTabs.find((p) => p.id === t.psTabId);
        if (match && match.title !== t.title) {
          changed = true;
          return { ...t, title: match.title };
        }
        return t;
      });
      return changed ? next : prev;
    });
  }, [psTabs]);

  // Sync external deckMode triggers (including repeated clicks via deckOpenSeq)
  const prevDeckModeRef = useRef<RightDeckMode>(deckMode);
  const prevDeckOpenSeqRef = useRef<number>(deckOpenSeq);
  useEffect(() => {
    const modeChanged = prevDeckModeRef.current !== deckMode;
    const seqChanged = prevDeckOpenSeqRef.current !== deckOpenSeq;
    if (!modeChanged && !seqChanged) return;
    prevDeckModeRef.current = deckMode;
    prevDeckOpenSeqRef.current = deckOpenSeq;
    const cur = tabsRef.current;
    const match = cur.find((t) => t.kind === deckMode);
    if (match) {
      setActiveTabId(match.id);
      return;
    }
    if (deckMode === "diff") {
      const id = `tab-changes-${Date.now()}`;
      setTabs([...cur, { id, kind: "diff", title: "Changes" }]);
      setActiveTabId(id);
    } else if (deckMode === "browser") {
      const id = `tab-browser-${Date.now()}`;
      setTabs([...cur, { id, kind: "browser", title: "Browser" }]);
      setActiveTabId(id);
    } else if (deckMode === "files") {
      const id = `tab-files-${Date.now()}`;
      const folderName = workspacePath.split(/[\\/]/).filter(Boolean).pop() || "Files";
      setTabs([...cur, { id, kind: "files", dirPath: workspacePath, title: folderName }]);
      setActiveTabId(id);
    } else if (deckMode === "powershell") {
      const targetPs = psTabs[0];
      if (targetPs) {
        const existingPs = cur.find((t) => t.kind === "powershell");
        if (existingPs) {
          setActiveTabId(existingPs.id);
          onSelectPsTab(existingPs.psTabId);
        } else {
          const id = `tab-ps-${targetPs.id}`;
          setTabs([...cur, { id, kind: "powershell", psTabId: targetPs.id, title: targetPs.title }]);
          setActiveTabId(id);
          onSelectPsTab(targetPs.id);
        }
      }
    }
  }, [deckMode, deckOpenSeq, workspacePath, psTabs, onSelectPsTab]);

  const activeTab = tabs.find((t) => t.id === activeTabId) ?? tabs[0];

  const {
    isTauriDesktop,
    nativeViewportRef,
    browserImgRef,
    browserBusy,
    browserErr,
    activeBrowserTabId,
    browserState,
    urlInput,
    setUrlInput,
    activeLoadedUrl,
    webviewTabKey,
    handleBrowserNavigate,
    handleBrowserAction,
    setUrlInputsByTab,
    setLoadedUrlsByTab,
    setBrowserStatesByTab,
    nativeCdpAttachedRef,
  } = useBrowserTabController({
    threadKey,
    initialSaved,
    tabs,
    tabsRef,
    activeTab,
    activeTabId,
    setTabs,
    setActiveTabId,
    width,
    maximized,
    overlayBlocked,
    agentBrowserControlling,
    browserRefreshReq,
    browserCursorReq,
    onCollapseRight,
  });

  function openBlankNewTab() {
    const existingNew = tabs.find((t) => t.kind === "newtab");
    if (existingNew) {
      setActiveTabId(existingNew.id);
      setOmniQuery("");
      return;
    }
    const id = `tab-new-${Date.now()}-${Math.random().toString(16).slice(2, 5)}`;
    setTabs((prev) => [...prev, { id, kind: "newtab", title: "New tab" }]);
    setActiveTabId(id);
    setOmniQuery("");
  }

  async function transformTabTo(
    tabId: string,
    target: "powershell" | "diff" | "files" | "browser" | "canvas",
    initialUrl?: string,
  ) {
    // For singleton tabs (Changes, Files, Canvas), focus existing tab instead of duplicating.
    // Terminal and Browser allow multiple independent tabs!
    if (target !== "powershell" && target !== "browser") {
      const existing = tabs.find((t) => t.kind === target && t.id !== tabId);
      if (existing) {
        setTabs((prev) => prev.filter((t) => t.id !== tabId));
        setActiveTabId(existing.id);
        onChangeDeckMode(target);
        return;
      }
    }
    if (target === "canvas") {
      setTabs((prev) =>
        prev.map((t) =>
          t.id === tabId
            ? { id: tabId, kind: "canvas", title: canvasArtifact?.title.slice(0, 22) || "Canvas" }
            : t,
        ),
      );
      onChangeDeckMode("canvas");
      return;
    }
    if (target === "powershell") {
      if (creatingPs) return;
      setCreatingPs(true);
      try {
        const created = await onCreatePsTab();
        setTabs((prev) =>
          prev.map((t) =>
            t.id === tabId
              ? { id: tabId, kind: "powershell", psTabId: created.id, title: created.title }
              : t,
          ),
        );
        onSelectPsTab(created.id);
        onChangeDeckMode("powershell");
      } finally {
        setCreatingPs(false);
      }
      return;
    }
    if (target === "diff") {
      setTabs((prev) =>
        prev.map((t) => (t.id === tabId ? { id: tabId, kind: "diff", title: "Changes" } : t)),
      );
      onChangeDeckMode("diff");
      return;
    }
    if (target === "files") {
      const folderName = workspacePath.split(/[\\/]/).filter(Boolean).pop() || "Files";
      setTabs((prev) =>
        prev.map((t) =>
          t.id === tabId ? { id: tabId, kind: "files", dirPath: workspacePath, title: folderName } : t,
        ),
      );
      onChangeDeckMode("files");
      return;
    }
    const browserCount = tabs.filter((t) => t.kind === "browser").length;
    const browserLabel = `Tab ${browserCount + 1}`;
    setTabs((prev) =>
      prev.map((t) => (t.id === tabId ? { id: tabId, kind: "browser", title: browserLabel } : t)),
    );
    setUrlInputsByTab((prev) => ({ ...prev, [tabId]: initialUrl ?? "" }));
    onChangeDeckMode("browser");
    if (initialUrl) {
      void handleBrowserNavigate(initialUrl, tabId);
    }
  }

  function closeTab(tab: WorkbenchTab) {
    if (tab.kind === "powershell" && psTabs.length > 1) {
      onClosePsTab(tab.psTabId);
    }
    if (tab.kind === "browser") {
      if (isTauriDesktop) {
        void invoke("inapp_browser_close", { tabId: `${threadKey}__${tab.id}` }).catch(() => undefined);
      }
      void api.browser.close(tab.id).catch(() => undefined);
      setBrowserStatesByTab((prev) => {
        const copy = { ...prev };
        delete copy[tab.id];
        return copy;
      });
      setUrlInputsByTab((prev) => {
        const copy = { ...prev };
        delete copy[tab.id];
        return copy;
      });
      setLoadedUrlsByTab((prev) => {
        const copy = { ...prev };
        delete copy[tab.id];
        return copy;
      });
      if (!tabs.some((t) => t.kind === "browser" && t.id !== tab.id)) {
        nativeCdpAttachedRef.current = false;
      }
    }
    if (tabs.length <= 1) {
      // Closing the last tab closes the right panel and resets to a fresh blank tab for next open.
      const id = `tab-new-${Date.now()}`;
      setTabs([{ id, kind: "newtab", title: "New tab" }]);
      setActiveTabId(id);
      onCollapseRight();
      return;
    }
    setTabs((prev) => {
      const idx = prev.findIndex((t) => t.id === tab.id);
      const next = prev.filter((t) => t.id !== tab.id);
      if (activeTabId === tab.id && next.length > 0) {
        setActiveTabId(next[Math.max(0, idx - 1)].id);
      }
      return next;
    });
  }

  function openFileInTab(filePath: string, fileName: string, replaceTabId?: string) {
    const existing = tabs.find((t) => t.kind === "file" && t.filePath === filePath);
    if (existing) {
      setActiveTabId(existing.id);
      return;
    }
    if (replaceTabId) {
      setTabs((prev) =>
        prev.map((t) =>
          t.id === replaceTabId ? { id: replaceTabId, kind: "file", filePath, title: fileName } : t,
        ),
      );
      setActiveTabId(replaceTabId);
      return;
    }
    const id = `tab-file-${Date.now()}-${Math.random().toString(16).slice(2, 6)}`;
    setTabs((prev) => [...prev, { id, kind: "file", filePath, title: fileName }]);
    setActiveTabId(id);
  }

  // ── CHANGES / DIFF TAB STATE (MATCHING SCREENSHOT 2!) ────────────────────
  const [selectedDiffId, setSelectedDiffId] = useState<string>("");
  const [diffFilter, setDiffFilter] = useState("");
  const [diffComment, setDiffComment] = useState("");
  const [commitOpen, setCommitOpen] = useState(false);
  const [commitMsg, setCommitMsg] = useState("");

  const filteredChangedFiles = useMemo(() => {
    const q = diffFilter.trim().toLowerCase();
    if (!q) return changedFiles;
    return changedFiles.filter((f) => f.path.toLowerCase().includes(q));
  }, [changedFiles, diffFilter]);

  const activeDiffFile =
    filteredChangedFiles.find((f) => f.id === selectedDiffId) ??
    changedFiles.find((f) => f.id === selectedDiffId) ??
    filteredChangedFiles[0] ??
    changedFiles[0];

  const totalAdd = changedFiles.reduce((sum, f) => sum + f.added, 0);
  const totalDel = changedFiles.reduce((sum, f) => sum + f.removed, 0);

  const branchOptions = useMemo(() => {
    const base = Array.isArray(availableBranches) && availableBranches.length > 0 ? availableBranches : [activeBranch || "main"];
    const unique = Array.from(new Set([activeBranch, ...base].filter(Boolean)));
    return unique.map((b) => ({ value: b, label: b }));
  }, [availableBranches, activeBranch]);

  // ── FILES & FOLDERS EXPLORER + FILE EDITOR STATE ─────────────────────────
  const [fsCache, setFsCache] = useState<Readonly<Record<string, WorkbenchFsCacheEntry>>>({});
  const [fsFilter, setFsFilter] = useState("");
  const [fileDocs, setFileDocs] = useState<Readonly<Record<string, WorkbenchFileDoc>>>({});

  const { loadDirectory, loadFile, syncOpenFile, saveActiveFile } = useOpenFileDocs({
    workspacePath,
    activePermissionLevel,
    tabsRef,
    changedFiles,
    onRefreshGit,
    setFsCache,
    fileDocs,
    setFileDocs,
  });

  const pendingDiffPathRef = useRef<string | null>(null);
  useEffect(() => {
    pendingDiffPathRef.current = null;
    setSelectedDiffId("");
    setDiffFilter("");
    setDiffComment("");
    setCommitOpen(false);
    setCommitMsg("");
  }, [threadKey]);
  useEffect(() => {
    if (!openFileRequest) return;
    const prevSeq = LAST_OPEN_FILE_SEQ_BY_THREAD.get(threadKey) ?? 0;
    if (openFileRequest.seq <= prevSeq) return;
    LAST_OPEN_FILE_SEQ_BY_THREAD.set(threadKey, openFileRequest.seq);
    const fp = openFileRequest.path;
    const cur = tabsRef.current;
    if (openFileRequest.mode === "diff") {
      const dt = cur.find((t) => t.kind === "diff");
      if (dt) {
        setActiveTabId(dt.id);
      } else {
        const id = `tab-diff-${Date.now()}`;
        setTabs([...cur, { id, kind: "diff", title: "Changes" }]);
        setActiveTabId(id);
      }
      onChangeDeckMode("diff");
      const m = matchDiffFileByPath(fp, changedFiles);
      if (m) { setSelectedDiffId(m.id); pendingDiffPathRef.current = null; } else { pendingDiffPathRef.current = fp; }
      onRefreshGit();
      return;
    }
    pendingDiffPathRef.current = null;
    const fileName = fp.split(/[\\/]/).filter(Boolean).pop() || fp;
    const existing = cur.find((t) => t.kind === "file" && t.filePath.toLowerCase() === fp.toLowerCase());
    if (existing) {
      setActiveTabId(existing.id);
    } else {
      const id = `tab-file-${Date.now()}-${Math.random().toString(16).slice(2, 6)}`;
      setTabs([...cur, { id, kind: "file", filePath: fp, title: fileName }]);
      setActiveTabId(id);
    }
    void loadFile(fp);
  }, [openFileRequest, threadKey, loadFile, changedFiles, onChangeDeckMode, onRefreshGit]);
  useEffect(() => {
    const pend = pendingDiffPathRef.current;
    if (!pend || changedFiles.length === 0) return;
    const m = matchDiffFileByPath(pend, changedFiles);
    if (m) { setSelectedDiffId(m.id); pendingDiffPathRef.current = null; }
  }, [changedFiles]);

  // Open or focus the PowerShell tab when requested from a live command pill or command step in chat
  const prevOpenCommandSeqRef = useRef(0);
  useEffect(() => {
    if (!openCommandRequest || openCommandRequest.seq <= prevOpenCommandSeqRef.current) return;
    prevOpenCommandSeqRef.current = openCommandRequest.seq;
    const targetPs = psTabs[0];
    if (!targetPs) return;
    const existingPs = tabs.find((t) => t.kind === "powershell");
    if (existingPs) {
      setActiveTabId(existingPs.id);
      onSelectPsTab(existingPs.psTabId);
      return;
    }
    const id = `tab-ps-${targetPs.id}`;
    setTabs((prev) =>
      prev.some((t) => t.kind === "powershell")
        ? prev
        : [...prev, { id, kind: "powershell", psTabId: targetPs.id, title: targetPs.title }],
    );
    setActiveTabId(id);
    onSelectPsTab(targetPs.id);
  }, [openCommandRequest, psTabs, tabs, onSelectPsTab]);

  // Open or focus a specific sub-agent chat tab when requested from the main chat
  const prevOpenSubAgentSeqRef = useRef(0);
  useEffect(() => {
    if (!openSubAgentRequest || openSubAgentRequest.seq <= prevOpenSubAgentSeqRef.current) return;
    prevOpenSubAgentSeqRef.current = openSubAgentRequest.seq;
    const { subAgentId, name } = openSubAgentRequest;
    const cur = tabsRef.current;
    const existing = cur.find((t) => t.kind === "subagent" && t.subAgentId === subAgentId);
    if (existing) {
      setActiveTabId(existing.id);
    } else {
      const id = `tab-sa-${encodeURIComponent(subAgentId)}`;
      setTabs([...cur, { id, kind: "subagent", subAgentId, title: (name || subAgentId || "Sub-agent").slice(0, 26) }]);
      setActiveTabId(id);
    }
  }, [openSubAgentRequest]);

  // Load directory / file automatically when switching to a Files, File, or New Tab page
  useEffect(() => {
    if (!activeTab) return;
    if (activeTab.kind === "newtab") {
      if (!fsCache[workspacePath]) {
        void loadDirectory(workspacePath);
      }
    } else if (activeTab.kind === "files") {
      if (!fsCache[activeTab.dirPath]) {
        void loadDirectory(activeTab.dirPath);
      }
    } else if (activeTab.kind === "file") {
      if (!fileDocs[activeTab.filePath]) {
        void loadFile(activeTab.filePath);
      } else {
        void syncOpenFile(activeTab.filePath, false);
      }
    }
  }, [activeTab?.id, workspacePath]);

  // ── POWERSHELL INPUT STATE ───────────────────────────────────────────────
  const [psInput, setPsInput] = useState("");
  const [liveCmdCopied, setLiveCmdCopied] = useState(false);
  const psOutputRef = useRef<HTMLDivElement>(null);

  const activePsTab =
    activeTab?.kind === "powershell"
      ? psTabs.find((t) => t.id === activeTab.psTabId) ?? psTabs[0]
      : undefined;

  useEffect(() => {
    if (psOutputRef.current) {
      psOutputRef.current.scrollTop = psOutputRef.current.scrollHeight;
    }
  }, [activePsTab?.lines?.length, liveAgentCommand?.command, openCommandRequest?.seq]);

  return (
    <aside
      className="zbRightPane"
      style={maximized ? { width: "100%", flex: "1 1 auto" } : { width, maxWidth: "50vw" }}
      aria-label="Tabbed developer workbench"
    >
      <WorkbenchTabBar
        tabs={tabs}
        activeTab={activeTab}
        changedFilesCount={changedFiles.length}
        subAgents={subAgents}
        maximized={maximized}
        onSelectTab={setActiveTabId}
        onCloseTab={closeTab}
        onOpenBlankNewTab={openBlankNewTab}
        onToggleMaximize={onToggleMaximize}
        onCollapseRight={onCollapseRight}
        onSelectPsTab={onSelectPsTab}
        onChangeDeckMode={onChangeDeckMode}
      />

      {/* ── ACTIVE TAB BODY (100% FULL HEIGHT — ZERO NESTED SPLIT BARS!) ─── */}
      <div className="zbTabBody">
        <WorkbenchCoreTabs
          activeTab={activeTab}
          workspacePath={workspacePath}
          omniQuery={omniQuery}
          setOmniQuery={setOmniQuery}
          creatingPs={creatingPs}
          transformTabTo={transformTabTo}
          activePsTab={activePsTab}
          psTabs={psTabs}
          psRunning={psRunning}
          psInput={psInput}
          setPsInput={setPsInput}
          psOutputRef={psOutputRef}
          liveAgentCommand={liveAgentCommand} openCommandRequest={openCommandRequest}
          liveCmdCopied={liveCmdCopied}
          setLiveCmdCopied={setLiveCmdCopied}
          activePermissionLevel={activePermissionLevel}
          onClearPsTab={onClearPsTab}
          onRunPsCommand={onRunPsCommand}
          activeBranch={activeBranch}
          branchOptions={branchOptions}
          gitLoading={gitLoading}
          gitStatus={gitStatus}
          changedFiles={changedFiles}
          filteredChangedFiles={filteredChangedFiles}
          totalAdd={totalAdd}
          totalDel={totalDel}
          activeDiffFile={activeDiffFile}
          setSelectedDiffId={(val) => {
            pendingDiffPathRef.current = null;
            setSelectedDiffId(val);
          }}
          diffFilter={diffFilter}
          setDiffFilter={setDiffFilter}
          diffComment={diffComment}
          setDiffComment={setDiffComment}
          commitOpen={commitOpen}
          setCommitOpen={setCommitOpen}
          commitMsg={commitMsg}
          setCommitMsg={setCommitMsg}
          onRefreshGit={onRefreshGit}
          onCheckoutBranch={onCheckoutBranch}
          onToggleStageFile={onToggleStageFile}
          onClearTrackedDiffs={onClearTrackedDiffs}
          onCommitChanges={onCommitChanges}
          onSendDiffComment={onSendDiffComment}
          fsCache={fsCache}
          fsFilter={fsFilter}
          setFsFilter={setFsFilter}
          loadDirectory={loadDirectory}
          openFileInTab={openFileInTab}
          setTabs={setTabs}
          fileDocs={fileDocs}
          setFileDocs={setFileDocs}
          saveActiveFile={saveActiveFile}
          onReloadFile={syncOpenFile}
        />

        <WorkbenchBrowserAndCanvasTabs
          activeTab={activeTab}
          isTauriDesktop={isTauriDesktop}
          activeBrowserTabId={activeBrowserTabId}
          activeLoadedUrl={activeLoadedUrl}
          agentBrowserControlling={agentBrowserControlling}
          browserBusy={browserBusy}
          browserErr={browserErr}
          browserState={browserState}
          browserImgRef={browserImgRef}
          nativeViewportRef={nativeViewportRef}
          urlInput={urlInput}
          setUrlInput={setUrlInput}
          webviewTabKey={webviewTabKey}
          handleBrowserNavigate={handleBrowserNavigate}
          handleBrowserAction={handleBrowserAction}
          onTakeBrowserControl={onTakeBrowserControl}
          canvasArtifact={canvasArtifact}
          canvasViewMode={canvasViewMode}
          setCanvasViewMode={setCanvasViewMode}
          canvasDraftCode={canvasDraftCode}
          setCanvasDraftCode={setCanvasDraftCode}
          canvasCopied={canvasCopied}
          setCanvasCopied={setCanvasCopied}
          canvasSlideIdx={canvasSlideIdx}
          setCanvasSlideIdx={setCanvasSlideIdx}
          canvasCreatingDoc={canvasCreatingDoc}
          setCanvasCreatingDoc={setCanvasCreatingDoc}
          onUpdateCanvasArtifact={onUpdateCanvasArtifact}
          onSyncCanvasContent={onSyncCanvasContent}
          subAgents={subAgents}
          openFileInTab={openFileInTab}
        />

        {activeTab?.kind === "work" ? (
          <WorkItemInspectorTab
            itemRef={{ kind: activeTab.itemKind, id: activeTab.itemId }}
            goals={goals}
            plans={plans}
            tasks={tasks}
            automations={automations}
            onSelectItem={(kind, id) => {
              const lbl =
                kind === "goal" ? goals.find((g) => g.id === id)?.title : kind === "plan" ? plans.find((p) => p.id === id)?.title : kind === "task" ? tasks.find((t) => t.id === id)?.title : automations.find((a) => a.id === id)?.name;
              const tabId = `tab-work-${kind}-${id}`;
              setTabs((prev) => prev.some((t) => t.id === tabId) ? prev : [...prev, { id: tabId, kind: "work", itemKind: kind, itemId: id, title: (lbl || kind).slice(0, 22) }]);
              setActiveTabId(tabId);
            }}
            onUpdateGoal={onUpdateGoal}
            onDeleteGoal={onDeleteGoal}
            onUpdatePlan={onUpdatePlan}
            onApprovePlan={onApprovePlan} onRequestPlanChanges={onRequestPlanChanges}
            onDeletePlan={onDeletePlan}
            onUpdateTask={onUpdateTask}
            onDeleteTask={onDeleteTask}
            onToggleAutomation={onToggleAutomation}
            onDeleteAutomation={onDeleteAutomation}
          />
        ) : null}
      </div>
    </aside>
  );
}
