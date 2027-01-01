import { useCallback, useEffect, useRef, useState } from "react";
import type { Dispatch, MouseEvent as ReactMouseEvent, MutableRefObject, SetStateAction } from "react";
import { api } from "../../lib/api";
import {
  applyAppearanceToRoot,
  DEFAULT_APPEARANCE,
  getWallpaperTheme,
  loadAppearance,
  saveAppearance,
  selectWallpaperPreset,
  syncWallpaperForModeToggle,
  type AppearanceSettings,
  type WallpaperThemeId,
} from "../../lib/appearance";
import {
  inferNotificationTone,
  type AppNotificationItem,
  type AppNotificationTone,
} from "../../components/AppNotificationStack";
import { initDesktopBridge, isTauriRuntime } from "../../lib/desktop-bridge";
import type {
  CanvasArtifact,
  ChatItem,
  GroupieProject,
  PowerShellTab,
  PrimarySection,
  RightDeckMode,
  ThemeMode,
  WorkItemInspectorRequest,
} from "../../types";
import {
  getMaxRightWidth,
  type BrowserCursorRequest,
  type BrowserRefreshRequest,
  type OpenCommandRequest,
  type OpenFileRequest,
  type OpenSubAgentRequest,
} from "../helpers";

export interface UseLayoutAndPanelsParams {
  readonly isPopupWindow: boolean;
  readonly popupAgentChat: ChatItem | null;
  readonly section: PrimarySection;
  readonly sectionRef: MutableRefObject<PrimarySection>;
  readonly setSection: Dispatch<SetStateAction<PrimarySection>>;
  readonly chats: readonly ChatItem[];
  readonly chatsRef: MutableRefObject<readonly ChatItem[]>;
  readonly groupies: readonly GroupieProject[];
  readonly homeDir: string;
  readonly psTabs: readonly PowerShellTab[];
  readonly setPsTabs: Dispatch<SetStateAction<readonly PowerShellTab[]>>;
  readonly backendOnline: boolean;
  readonly sendingChatId: string | null;
  readonly assistantSending: boolean;
}

export function useLayoutAndPanels({
  isPopupWindow,
  popupAgentChat,
  section,
  sectionRef,
  setSection,
  chats,
  chatsRef,
  groupies,
  homeDir,
  psTabs,
  setPsTabs,
  backendOnline,
  sendingChatId,
  assistantSending,
}: UseLayoutAndPanelsParams) {
  const [appearance, setAppearance] = useState<AppearanceSettings>(() =>
    typeof window !== "undefined" ? loadAppearance() : DEFAULT_APPEARANCE,
  );
  const [theme, setTheme] = useState<ThemeMode>(() => {
    if (typeof window === "undefined") return "dark";
    const loaded = loadAppearance();
    return loaded.wallpaperId === "classic" ? "dark" : getWallpaperTheme(loaded.wallpaperId).mode;
  });
  const [leftWidth, setLeftWidth] = useState(264);
  const [rightWidth, setRightWidth] = useState(() => Math.min(540, getMaxRightWidth()));
  const [browserRatio, setBrowserRatio] = useState(0.56);
  const [rightDeckMode, setRightDeckMode] = useState<RightDeckMode>("diff");
  const [deckOpenSeq, setDeckOpenSeq] = useState(0);
  const [openWorkItemRequest, setOpenWorkItemRequest] = useState<WorkItemInspectorRequest | null>(
    null,
  );
  const [leftCollapsed, setLeftCollapsed] = useState(() => isPopupWindow);
  const [dragging, setDragging] = useState<"left" | "right" | null>(null);

  // Right panel open/maximized state is scoped per chat/section so switching chats never leaks another chat's right panel
  const activeRightKey =
    section.kind === "chat"
      ? section.chatId
      : section.kind === "groupie"
        ? `groupie:${section.groupieId}`
        : section.kind;
  const activeRightKeyRef = useRef(activeRightKey);
  activeRightKeyRef.current = activeRightKey;
  const [rightOpenByThread, setRightOpenByThread] = useState<Readonly<Record<string, boolean>>>({});
  const [rightMaximizedByThread, setRightMaximizedByThread] = useState<
    Readonly<Record<string, boolean>>
  >({});
  const assistantPanelManuallyClosedRef = useRef(false);

  const rightCollapsed =
    activeRightKey === "assistant"
      ? rightOpenByThread.assistant === false
      : !rightOpenByThread[activeRightKey];
  const rightMaximized = Boolean(rightMaximizedByThread[activeRightKey]);

  const setRightCollapsed = useCallback(
    (next: boolean | ((prev: boolean) => boolean)) => {
      const key = activeRightKeyRef.current;
      setRightOpenByThread((prev) => {
        const curCollapsed = key === "assistant" ? prev.assistant === false : !prev[key];
        const nextCollapsed = typeof next === "function" ? next(curCollapsed) : next;
        if (key === "assistant") {
          assistantPanelManuallyClosedRef.current = nextCollapsed;
        }
        return { ...prev, [key]: !nextCollapsed };
      });
    },
    [],
  );

  const setRightMaximized = useCallback(
    (next: boolean | ((prev: boolean) => boolean)) => {
      const key = activeRightKeyRef.current;
      setRightMaximizedByThread((prev) => {
        const curMax = Boolean(prev[key]);
        const nextMax = typeof next === "function" ? next(curMax) : next;
        return { ...prev, [key]: nextMax };
      });
    },
    [],
  );

  const [notifications, setNotifications] = useState<readonly AppNotificationItem[]>([]);
  const toastTimersRef = useRef<Map<string, number>>(new Map());

  const dismissNotification = useCallback((id: string) => {
    const t = toastTimersRef.current.get(id);
    if (t !== undefined) {
      window.clearTimeout(t);
      toastTimersRef.current.delete(id);
    }
    setNotifications((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const showToast = useCallback(
    (msg: string, tone?: AppNotificationTone) => {
      const clean = msg.trim();
      if (!clean) return;
      const id = `n-${Date.now()}-${Math.random().toString(16).slice(2, 6)}`;
      const resolvedTone = tone ?? inferNotificationTone(clean);
      setNotifications((prev) => [...prev.slice(-3), { id, message: clean, tone: resolvedTone }]);
      const timer = window.setTimeout(() => {
        toastTimersRef.current.delete(id);
        setNotifications((prev) => prev.filter((item) => item.id !== id));
      }, 4200);
      toastTimersRef.current.set(id, timer);
    },
    [],
  );
  const statusToast = notifications.length > 0 ? notifications[notifications.length - 1].message : null;

  useEffect(() => {
    applyAppearanceToRoot(appearance, theme);
  }, [appearance, theme]);

  useEffect(() => {
    const onResize = () => {
      const maxW = getMaxRightWidth();
      setRightWidth((prev) => (prev > maxW ? maxW : prev));
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  useEffect(() => {
    if (!isPopupWindow) return;
    const title = popupAgentChat?.title || popupAgentChat?.agentName || "Agent";
    document.title = `${title} — Zeto`;
  }, [isPopupWindow, popupAgentChat?.title, popupAgentChat?.agentName]);

  // Smooth rAF-throttled vertical pane resizing by dragging
  const activeDragCleanupRef = useRef<(() => void) | null>(null);
  useEffect(() => {
    return () => {
      activeDragCleanupRef.current?.();
      activeDragCleanupRef.current = null;
      for (const timer of toastTimersRef.current.values()) {
        window.clearTimeout(timer);
      }
      toastTimersRef.current.clear();
    };
  }, []);

  function startDragLeft(event: ReactMouseEvent<HTMLDivElement>) {
    event.preventDefault();
    activeDragCleanupRef.current?.();
    setDragging("left");
    const startX = event.clientX;
    const startW = leftWidth;
    let rafId = 0;
    let latestX = startX;
    function onMove(moveEvent: MouseEvent) {
      latestX = moveEvent.clientX;
      if (rafId) return;
      rafId = window.requestAnimationFrame(() => {
        rafId = 0;
        const next = Math.min(430, Math.max(210, startW + (latestX - startX)));
        setLeftWidth(next);
      });
    }
    function cleanup() {
      if (rafId) window.cancelAnimationFrame(rafId);
      rafId = 0;
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      if (activeDragCleanupRef.current === cleanup) activeDragCleanupRef.current = null;
    }
    function onUp() {
      cleanup();
      setDragging(null);
    }
    activeDragCleanupRef.current = cleanup;
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }

  function startDragRight(event: ReactMouseEvent<HTMLDivElement>) {
    event.preventDefault();
    activeDragCleanupRef.current?.();
    setDragging("right");
    const startX = event.clientX;
    const startW = rightWidth;
    let rafId = 0;
    let latestX = startX;
    function onMove(moveEvent: MouseEvent) {
      latestX = moveEvent.clientX;
      if (rafId) return;
      rafId = window.requestAnimationFrame(() => {
        rafId = 0;
        const next = Math.min(getMaxRightWidth(), Math.max(320, startW - (latestX - startX)));
        setRightWidth(next);
      });
    }
    function cleanup() {
      if (rafId) window.cancelAnimationFrame(rafId);
      rafId = 0;
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      if (activeDragCleanupRef.current === cleanup) activeDragCleanupRef.current = null;
    }
    function onUp() {
      cleanup();
      setDragging(null);
    }
    activeDragCleanupRef.current = cleanup;
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }

  function flashFreeThemeApply(nextMode: ThemeMode, nextAppearance: AppearanceSettings) {
    const root = document.documentElement;
    root.classList.add("zbThemeSwitching");
    applyAppearanceToRoot(nextAppearance, nextMode);
    void root.offsetHeight;
    setTheme(nextMode);
    setAppearance(nextAppearance);
    saveAppearance(nextAppearance);
    window.requestAnimationFrame(() => {
      window.requestAnimationFrame(() => {
        root.classList.remove("zbThemeSwitching");
      });
    });
    if (backendOnline) {
      void api.settings.update({ theme: nextMode }).catch(() => undefined);
    }
  }

  function persistTheme(next: ThemeMode) {
    const synced = syncWallpaperForModeToggle(appearance, next);
    flashFreeThemeApply(next, synced);
  }

  function selectWallpaper(presetId: WallpaperThemeId) {
    const { appearance: nextApp, nextMode } = selectWallpaperPreset(appearance, presetId, theme);
    flashFreeThemeApply(nextMode, nextApp);
  }

  function updateAppearance(patch: Partial<AppearanceSettings>) {
    setAppearance((prev) => {
      const next = { ...prev, ...patch };
      saveAppearance(next);
      applyAppearanceToRoot(next, theme);
      return next;
    });
  }

  function handleOpenRightPanel(mode?: RightDeckMode) {
    setRightCollapsed(false);
    if (mode) {
      setRightDeckMode(mode);
      setDeckOpenSeq((s) => s + 1);
    }
  }

  const handlePopoutAgentChat = useCallback(
    (chatId: string, name: string) => {
      if (!chatId.trim()) return;
      if (isTauriRuntime()) {
        initDesktopBridge();
      }
      const w = window as unknown as {
        zetbrosWindow?: { openAgentPopup?: (cid: string, title: string) => Promise<boolean> };
      };
      if (w.zetbrosWindow?.openAgentPopup) {
        void w.zetbrosWindow.openAgentPopup(chatId, name).catch((err) => {
          showToast(err instanceof Error ? err.message : "Could not open popup window");
        });
        return;
      }
      const url = `${window.location.origin}${window.location.pathname}?popupChat=${encodeURIComponent(chatId)}`;
      window.open(url, `zeto-agent-${chatId}`, "popup,width=520,height=680,resizable=yes");
    },
    [showToast],
  );

  // ── Right panel requests (canvas, sub-agent, file, command, live browser) ──
  const [canvasArtifact, setCanvasArtifact] = useState<CanvasArtifact | null>(null);
  const canvasArtifactRef = useRef<CanvasArtifact | null>(null);
  canvasArtifactRef.current = canvasArtifact;
  const [canvasOpenSeq, setCanvasOpenSeq] = useState(0);

  const [openSubAgentRequest, setOpenSubAgentRequest] = useState<OpenSubAgentRequest | null>(null);
  const [openFileRequest, setOpenFileRequest] = useState<OpenFileRequest | null>(null);
  const [openCommandRequest, setOpenCommandRequest] = useState<OpenCommandRequest | null>(null);

  const [browserRefreshReq, setBrowserRefreshReq] = useState<BrowserRefreshRequest | null>(null);
  const browserRefreshSeqRef = useRef(0);
  const navNewTabOpenedRef = useRef(false);
  const [agentBrowserByThread, setAgentBrowserByThread] = useState<
    Readonly<Record<string, boolean>>
  >({});
  const [browserCursorReq, setBrowserCursorReq] = useState<BrowserCursorRequest | null>(null);
  const browserCursorSeqRef = useRef(0);

  const releaseBrowserForThread = useCallback((...keys: readonly (string | null | undefined)[]) => {
    const valid = keys.filter((k): k is string => Boolean(k));
    if (valid.length > 0) {
      setAgentBrowserByThread((prev) => {
        let changed = false;
        const copy = { ...prev };
        for (const k of valid) {
          if (copy[k]) {
            copy[k] = false;
            changed = true;
          }
        }
        return changed ? copy : prev;
      });
    }
    setBrowserCursorReq(null);
    navNewTabOpenedRef.current = false;
    const snapSeq = browserRefreshSeqRef.current;
    if (snapSeq > 0) {
      window.setTimeout(() => {
        setBrowserRefreshReq((cur) => (cur?.seq === snapSeq ? null : cur));
      }, 150);
    }
  }, []);

  const agentBrowserControlling =
    Boolean(agentBrowserByThread[activeRightKey]) &&
    (sendingChatId === activeRightKey ||
      (activeRightKey === "assistant" && assistantSending));

  const handleOpenCanvas = useCallback(
    (artifact: CanvasArtifact) => {
      if (sectionRef.current.kind === "assistant") return;
      setCanvasArtifact(artifact);
      canvasArtifactRef.current = artifact;
      setCanvasOpenSeq((n) => n + 1);
      setRightCollapsed(false);
      setRightDeckMode("canvas");
    },
    [sectionRef, setRightCollapsed],
  );

  const handleOpenSubAgent = useCallback(
    (subAgentId: string, name: string, agentChatId?: string | null) => {
      const norm = subAgentId.trim().toLowerCase();
      const matched = chatsRef.current.find(
        (c) =>
          (c.isAgentChat || c.id.startsWith("agent-")) &&
          ((agentChatId && c.id === agentChatId) ||
            c.id === subAgentId ||
            c.agentId?.trim().toLowerCase() === norm),
      );
      if (matched) {
        setSection({ kind: "chat", chatId: matched.id });
        return;
      }
      if (sectionRef.current.kind === "assistant") {
        showToast("That agent chat is no longer available.");
        return;
      }
      setRightCollapsed(false);
      setRightDeckMode("subagent");
      setOpenSubAgentRequest((prev) => ({ subAgentId, name, seq: (prev?.seq ?? 0) + 1 }));
    },
    [chatsRef, sectionRef, setRightCollapsed, setSection, showToast],
  );

  const handleSyncCanvasContent = useCallback((nextContent: string) => {
    setCanvasArtifact((prev) => {
      const updated = prev ? { ...prev, content: nextContent } : prev;
      canvasArtifactRef.current = updated;
      return updated;
    });
  }, []);

  const handleOpenFileInRightPanel = useCallback(
    (rawPath: string, mode: "file" | "diff" = "file") => {
      if (sectionRef.current.kind === "assistant") return;
      const trimmed = rawPath.trim().replace(/^["'`]|["'`]$/g, "");
      if (!trimmed) return;
      const isAbs =
        /^[A-Za-z]:[\\/]/.test(trimmed) || trimmed.startsWith("/") || trimmed.startsWith("\\\\");
      const base = (
        (section.kind === "chat"
          ? chats.find((c) => c.id === section.chatId)?.workspacePath
          : section.kind === "groupie"
            ? groupies.find((g) => g.id === section.groupieId)?.workspacePath
            : undefined) ||
        homeDir ||
        groupies[0]?.workspacePath ||
        psTabs[0]?.cwd ||
        ""
      ).replace(/[\\/]+$/, "");
      const isWinPath = /^[A-Za-z]:[\\/]/.test(base) || base.startsWith("\\\\");
      const sep = isWinPath ? "\\" : "/";
      const relNorm = trimmed.replace(/^\.[\\/]/, "").replace(/[\\/]+/g, sep);
      const rawResolved = isAbs || !base ? trimmed : `${base}${sep}${relNorm}`;
      const segs: string[] = [];
      for (const s of rawResolved.replace(/\\/g, "/").split("/")) {
        if (!s || s === ".") continue;
        if (s === ".." && segs.length > 0 && !/^[A-Za-z]:$/.test(segs[segs.length - 1])) segs.pop();
        else if (s !== "..") segs.push(s);
      }
      const resolved = rawResolved.startsWith("/") ? `/${segs.join(sep)}` : segs.join(sep);
      setRightCollapsed(false);
      if (mode === "diff") {
        setRightDeckMode("diff");
        setDeckOpenSeq((s) => s + 1);
      }
      setOpenFileRequest((prev) => ({ path: resolved, mode, seq: (prev?.seq ?? 0) + 1 }));
    },
    [section, sectionRef, chats, groupies, homeDir, psTabs, setRightCollapsed],
  );

  const handleOpenCommandInRightPanel = useCallback(
    (command?: string, cwd?: string, running?: boolean, output?: string) => {
      if (sectionRef.current.kind === "assistant") return;
      setRightCollapsed(false);
      setRightDeckMode("powershell");
      setOpenCommandRequest((prev) => ({
        command,
        cwd,
        running,
        output,
        seq: (prev?.seq ?? 0) + 1,
      }));
      if (backendOnline) {
        void api.powershell
          .listTabs()
          .then((res) => {
            if (Array.isArray(res.tabs) && res.tabs.length > 0) {
              setPsTabs(res.tabs);
            }
          })
          .catch(() => undefined);
      }
    },
    [backendOnline, sectionRef, setPsTabs, setRightCollapsed],
  );

  const handleOpenWorkItem = useCallback(
    (kind: WorkItemInspectorRequest["kind"], id: string) => {
      if (sectionRef.current.kind === "assistant") return;
      setRightCollapsed(false);
      setRightDeckMode("work");
      setOpenWorkItemRequest((prev) => ({ kind, id, seq: (prev?.seq ?? 0) + 1 }));
    },
    [sectionRef, setRightCollapsed],
  );

  return {
    theme,
    setTheme,
    persistTheme,
    appearance,
    selectWallpaper,
    updateAppearance,
    leftWidth,
    setLeftWidth,
    rightWidth,
    setRightWidth,
    browserRatio,
    setBrowserRatio,
    rightDeckMode,
    setRightDeckMode,
    openWorkItemRequest,
    handleOpenWorkItem,
    leftCollapsed,
    setLeftCollapsed,
    dragging,
    startDragLeft,
    startDragRight,
    activeRightKey,
    rightOpenByThread,
    setRightOpenByThread,
    rightMaximizedByThread,
    setRightMaximizedByThread,
    assistantPanelManuallyClosedRef,
    rightCollapsed,
    rightMaximized,
    deckOpenSeq,
    setRightCollapsed,
    setRightMaximized,
    handleOpenRightPanel,
    notifications,
    dismissNotification,
    statusToast,
    showToast,
    handlePopoutAgentChat,
    canvasArtifact,
    canvasArtifactRef,
    canvasOpenSeq,
    openSubAgentRequest,
    openFileRequest,
    openCommandRequest,
    browserRefreshReq,
    setBrowserRefreshReq,
    browserRefreshSeqRef,
    navNewTabOpenedRef,
    agentBrowserByThread,
    setAgentBrowserByThread,
    browserCursorReq,
    setBrowserCursorReq,
    browserCursorSeqRef,
    releaseBrowserForThread,
    agentBrowserControlling,
    handleOpenCanvas,
    handleOpenSubAgent,
    handleSyncCanvasContent,
    handleOpenFileInRightPanel,
    handleOpenCommandInRightPanel,
  };
}
