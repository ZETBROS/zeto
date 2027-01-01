import { useCallback, useEffect, useRef, useState, type Dispatch, type MutableRefObject, type SetStateAction } from "react";
import { invoke } from "@tauri-apps/api/core";
import { api } from "../../lib/api";
import type { BrowserState } from "../../types";

export type WorkbenchTab =
  | { readonly id: string; readonly kind: "newtab"; readonly title: string }
  | { readonly id: string; readonly kind: "powershell"; readonly psTabId: string; readonly title: string }
  | { readonly id: string; readonly kind: "diff"; readonly title: string }
  | { readonly id: string; readonly kind: "files"; readonly dirPath: string; readonly title: string }
  | { readonly id: string; readonly kind: "file"; readonly filePath: string; readonly title: string }
  | { readonly id: string; readonly kind: "browser"; readonly title: string }
  | { readonly id: string; readonly kind: "canvas"; readonly title: string }
  | { readonly id: string; readonly kind: "subagent"; readonly subAgentId: string; readonly title: string }
  | {
      readonly id: string;
      readonly kind: "work";
      readonly itemKind: "goal" | "plan" | "task" | "schedule";
      readonly itemId: string;
      readonly title: string;
    };

export interface SavedThreadWorkbench {
  readonly tabs: readonly WorkbenchTab[];
  readonly activeTabId: string;
  readonly urlInputsByTab: Readonly<Record<string, string>>;
  readonly loadedUrlsByTab: Readonly<Record<string, string>>;
  readonly browserStatesByTab: Readonly<Record<string, BrowserState>>;
}

export const WORKBENCH_STORE_BY_THREAD = new Map<string, SavedThreadWorkbench>();

export function defaultThreadWorkbench(): SavedThreadWorkbench {
  return {
    tabs: [{ id: "tab-new-initial", kind: "newtab", title: "New tab" }],
    activeTabId: "tab-new-initial",
    urlInputsByTab: {},
    loadedUrlsByTab: {},
    browserStatesByTab: {},
  };
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function useBrowserTabController({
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
}: {
  readonly threadKey: string;
  readonly initialSaved: SavedThreadWorkbench;
  readonly tabs: readonly WorkbenchTab[];
  readonly tabsRef: MutableRefObject<readonly WorkbenchTab[]>;
  readonly activeTab: WorkbenchTab | undefined;
  readonly activeTabId: string;
  readonly setTabs: Dispatch<SetStateAction<readonly WorkbenchTab[]>>;
  readonly setActiveTabId: Dispatch<SetStateAction<string>>;
  readonly width: number;
  readonly maximized: boolean;
  readonly overlayBlocked: boolean;
  readonly agentBrowserControlling: boolean;
  readonly browserRefreshReq?: {
    readonly seq: number;
    readonly newTab?: boolean;
    readonly url?: string;
    readonly closeBrowser?: boolean;
    readonly allTabs?: boolean;
  } | null;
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
  readonly onCollapseRight: () => void;
}) {
  // ── LIVE INTERNAL BROWSER STATE (PER-TAB INDEPENDENT SESSIONS) ──────────
  const isTauriDesktop = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
  const nativeViewportRef = useRef<HTMLDivElement | null>(null);
  const nativeCdpAttachedRef = useRef<boolean>(false);
  const [urlInputsByTab, setUrlInputsByTab] = useState<Readonly<Record<string, string>>>(() => initialSaved.urlInputsByTab);
  const [loadedUrlsByTab, setLoadedUrlsByTab] = useState<Readonly<Record<string, string>>>(() => initialSaved.loadedUrlsByTab);
  const loadedUrlsByTabRef = useRef<Readonly<Record<string, string>>>(loadedUrlsByTab);
  loadedUrlsByTabRef.current = loadedUrlsByTab;
  const [browserStatesByTab, setBrowserStatesByTab] = useState<Readonly<Record<string, BrowserState>>>(() => initialSaved.browserStatesByTab);

  // Save current thread's right-panel state live and swap cleanly when switching chats
  const prevThreadKeyRef = useRef<string>(threadKey);
  useEffect(() => {
    if (prevThreadKeyRef.current !== threadKey) {
      prevThreadKeyRef.current = threadKey;
      const saved = WORKBENCH_STORE_BY_THREAD.get(threadKey) ?? defaultThreadWorkbench();
      setTabs(saved.tabs);
      setActiveTabId(saved.activeTabId);
      setUrlInputsByTab(saved.urlInputsByTab);
      setLoadedUrlsByTab(saved.loadedUrlsByTab);
      setBrowserStatesByTab(saved.browserStatesByTab);
      if (isTauriDesktop) {
        void invoke("inapp_browser_hide_all").catch(() => undefined);
      }
      return;
    }
    WORKBENCH_STORE_BY_THREAD.set(threadKey, {
      tabs,
      activeTabId,
      urlInputsByTab,
      loadedUrlsByTab,
      browserStatesByTab,
    });
  }, [threadKey, tabs, activeTabId, urlInputsByTab, loadedUrlsByTab, browserStatesByTab, isTauriDesktop]);
  const [browserBusy, setBrowserBusy] = useState(false);
  const [browserErr, setBrowserErr] = useState<string | null>(null);
  const browserImgRef = useRef<HTMLImageElement>(null);

  const activeBrowserTabId = activeTab?.kind === "browser" ? activeTab.id : undefined;
  const browserState = activeBrowserTabId ? (browserStatesByTab[activeBrowserTabId] ?? null) : null;
  const urlInput = activeBrowserTabId ? (urlInputsByTab[activeBrowserTabId] ?? "") : "";
  const setUrlInput = useCallback(
    (next: string) => {
      if (!activeBrowserTabId) return;
      setUrlInputsByTab((prev) => ({ ...prev, [activeBrowserTabId]: next }));
    },
    [activeBrowserTabId],
  );

  const fetchBrowserState = useCallback(async (tabId?: string, useDefaultAgentTab = false) => {
    const capturedThread = prevThreadKeyRef.current;
    try {
      const st = await api.browser.state(useDefaultAgentTab ? undefined : tabId);
      if (prevThreadKeyRef.current !== capturedThread) return;
      const key = tabId ?? activeBrowserTabId;
      if (key) {
        setBrowserStatesByTab((prev) => ({ ...prev, [key]: st }));
        if (st.currentUrl && st.currentUrl !== "about:blank") {
          setUrlInputsByTab((prev) => ({ ...prev, [key]: st.currentUrl }));
        }
        if (st.title) {
          setTabs((prev) =>
            prev.map((t) =>
              t.id === key && t.kind === "browser"
                ? { ...t, title: st.title.slice(0, 22) || t.title }
                : t,
            ),
          );
        }
      }
    } catch {
      // ignore
    }
  }, [activeBrowserTabId]);

  useEffect(() => {
    if (activeBrowserTabId) {
      void fetchBrowserState(activeBrowserTabId);
    }
  }, [activeBrowserTabId, fetchBrowserState]);

  const webviewTabKey = useCallback(
    (tid: string) => `${threadKey}__${tid}`,
    [threadKey],
  );

  // Real embedded in-app WebView2 browser (per-tab independent child webview)
  const activeLoadedUrl = activeBrowserTabId ? (loadedUrlsByTab[activeBrowserTabId] ?? "").trim() : "";
  const showInAppWebview =
    isTauriDesktop &&
    activeTab?.kind === "browser" &&
    !overlayBlocked &&
    Boolean(activeBrowserTabId);
  const showInAppWebviewRef = useRef(showInAppWebview);
  showInAppWebviewRef.current = showInAppWebview;

  const lastSyncedCdpKeyRef = useRef<string>("");
  const inAppCdpPortRef = useRef<number | null>(null);
  const resolveInAppCdpPort = useCallback(async (tabId?: string | null): Promise<number | null> => {
    if (inAppCdpPortRef.current) return inAppCdpPortRef.current;
    try {
      const st = await api.browser.state(tabId ?? undefined);
      const port = typeof st.inAppCdpPort === "number" && st.inAppCdpPort > 0 ? st.inAppCdpPort : null;
      if (port) inAppCdpPortRef.current = port;
      return port;
    } catch {
      return null;
    }
  }, []);
  useEffect(() => {
    if (!isTauriDesktop || !activeBrowserTabId) return;
    const url = (loadedUrlsByTab[activeBrowserTabId] ?? "").trim();
    if (!url || url === "about:blank") return;
    const syncKey = `${webviewTabKey(activeBrowserTabId)}::${url}`;
    if (lastSyncedCdpKeyRef.current === syncKey && nativeCdpAttachedRef.current) return;
    lastSyncedCdpKeyRef.current = syncKey;
    const pushConfig = () => {
      void resolveInAppCdpPort(activeBrowserTabId).then((port) => {
        if (!port) return;
        return api.browser
          .config({
            mode: "cdp",
            cdpUrl: `http://127.0.0.1:${port}`,
            cdpPort: port,
            activeUrl: url,
          })
          .then(() => {
            nativeCdpAttachedRef.current = true;
          })
          .catch(() => undefined);
      });
    };
    pushConfig();
    if (!nativeCdpAttachedRef.current) {
      const t = window.setTimeout(pushConfig, 900);
      return () => window.clearTimeout(t);
    }
  }, [isTauriDesktop, activeBrowserTabId, loadedUrlsByTab, webviewTabKey, resolveInAppCdpPort]);

  // Hide all child webviews only when leaving browser view, opening a modal, or unmounting
  useEffect(() => {
    if (!isTauriDesktop) return;
    if (!showInAppWebview) {
      void invoke("inapp_browser_hide_all").catch(() => undefined);
    }
  }, [isTauriDesktop, showInAppWebview]);

  useEffect(() => {
    if (!isTauriDesktop) return;
    return () => {
      void invoke("inapp_browser_hide_all").catch(() => undefined);
    };
  }, [isTauriDesktop]);

  useEffect(() => {
    if (!isTauriDesktop || !showInAppWebview || !activeBrowserTabId) return;

    let cancelled = false;
    let lastKey = "";

    const syncBounds = (explicitUrl?: string | null) => {
      if (cancelled) return;
      const el = nativeViewportRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      const x = Math.round(rect.left);
      const y = Math.round(rect.top);
      const w = Math.round(rect.width);
      const h = Math.round(rect.height);
      if (w < 40 || h < 40) return;
      const key = `${activeBrowserTabId}:${x},${y},${w},${h}:${explicitUrl ?? ""}`;
      if (key === lastKey && !explicitUrl) return;
      lastKey = key;
      void invoke<{ ok: boolean; visible?: boolean; created?: boolean; url?: string }>(
        "inapp_browser_sync",
        {
          tabId: webviewTabKey(activeBrowserTabId),
          visible: true,
          x,
          y,
          width: w,
          height: h,
          url: explicitUrl ?? null,
        },
      )
        .then((res) => {
          if (cancelled || !res?.ok) return;
          setBrowserErr(null);
          if (res.url) {
            setLoadedUrlsByTab((prev) =>
              prev[activeBrowserTabId] === res.url ? prev : { ...prev, [activeBrowserTabId]: res.url! },
            );
            setUrlInputsByTab((prev) =>
              prev[activeBrowserTabId] ? prev : { ...prev, [activeBrowserTabId]: res.url! },
            );
          }
          if (res.created && !nativeCdpAttachedRef.current) {
            window.setTimeout(() => {
              void resolveInAppCdpPort(activeBrowserTabId).then((port) => {
                if (!port) return;
                return api.browser
                  .config({ mode: "cdp", cdpUrl: `http://127.0.0.1:${port}`, cdpPort: port })
                  .then(() => {
                    nativeCdpAttachedRef.current = true;
                  })
                  .catch(() => undefined);
              });
            }, 1200);
          }
        })
        .catch((err) => {
          const msg = String(err);
          if (!cancelled && !msg.includes("already exists")) setBrowserErr(msg);
        });
    };

    const rafId = window.requestAnimationFrame(() =>
      syncBounds((loadedUrlsByTabRef.current[activeBrowserTabId] ?? "").trim() || null),
    );
    const ro = new ResizeObserver(() => syncBounds(null));
    if (nativeViewportRef.current) ro.observe(nativeViewportRef.current);
    const onResize = () => syncBounds(null);
    window.addEventListener("resize", onResize);
    const boundsTimer = window.setInterval(() => syncBounds(null), 250);
    const urlTimer = window.setInterval(() => {
      void invoke<{ ok: boolean; exists?: boolean; url?: string }>("inapp_browser_url", {
        tabId: webviewTabKey(activeBrowserTabId),
      })
        .then((st) => {
          if (cancelled || !st?.exists || !st.url) return;
          setLoadedUrlsByTab((prev) =>
            prev[activeBrowserTabId] === st.url ? prev : { ...prev, [activeBrowserTabId]: st.url! },
          );
          setUrlInputsByTab((prev) => {
            // Only overwrite the URL input if the user isn't currently editing it
            if (document.activeElement?.getAttribute("aria-label") === "Browser URL") return prev;
            return prev[activeBrowserTabId] === st.url ? prev : { ...prev, [activeBrowserTabId]: st.url! };
          });
          try {
            const host = new URL(st.url).hostname.replace(/^www\./, "");
            if (host) {
              setTabs((prev) =>
                prev.map((t) =>
                  t.id === activeBrowserTabId && t.kind === "browser" && t.title !== host
                    ? { ...t, title: host.slice(0, 22) }
                    : t,
                ),
              );
            }
          } catch {
            // ignore non-standard URLs
          }
        })
        .catch(() => undefined);
    }, 900);

    return () => {
      cancelled = true;
      window.cancelAnimationFrame(rafId);
      ro.disconnect();
      window.removeEventListener("resize", onResize);
      window.clearInterval(boundsTimer);
      window.clearInterval(urlTimer);
    };
  }, [isTauriDesktop, showInAppWebview, activeBrowserTabId, width, maximized, webviewTabKey]);

  // Lock/unlock user interaction inside the live WebView2 while the model is controlling it
  useEffect(() => {
    if (!isTauriDesktop || !activeBrowserTabId || !showInAppWebview) return;
    const tid = webviewTabKey(activeBrowserTabId);
    const applyLock = () => {
      void invoke("inapp_browser_set_agent_lock", {
        tabId: tid,
        locked: Boolean(agentBrowserControlling),
      }).catch(() => undefined);
    };
    applyLock();
    if (!agentBrowserControlling) return;
    // Re-apply periodically in case the model navigated to a new page while controlling
    const lockTimer = window.setInterval(applyLock, 500);
    return () => {
      window.clearInterval(lockTimer);
      void invoke("inapp_browser_set_agent_lock", { tabId: tid, locked: false }).catch(() => undefined);
    };
  }, [isTauriDesktop, activeBrowserTabId, showInAppWebview, agentBrowserControlling, webviewTabKey]);

  // Animate the live Zeto agent cursor inside the visible WebView2 whenever the model moves/clicks
  const prevCursorSeqRef = useRef(0);
  useEffect(() => {
    if (
      !isTauriDesktop ||
      !activeBrowserTabId ||
      !browserCursorReq ||
      browserCursorReq.seq <= prevCursorSeqRef.current
    ) {
      return;
    }
    prevCursorSeqRef.current = browserCursorReq.seq;
    void invoke("inapp_browser_move_cursor", {
      tabId: webviewTabKey(activeBrowserTabId),
      x: browserCursorReq.x ?? null,
      y: browserCursorReq.y ?? null,
      selector: browserCursorReq.selector ?? null,
      text: browserCursorReq.text ?? null,
      label: browserCursorReq.label ?? null,
      clicking: Boolean(browserCursorReq.clicking),
      performClick: Boolean(browserCursorReq.performClick),
    }).catch(() => undefined);
  }, [isTauriDesktop, activeBrowserTabId, browserCursorReq, webviewTabKey]);

  useEffect(() => {
    if (!activeBrowserTabId || showInAppWebview) {
      return;
    }
    const streamUrl = api.browser.streamUrl(activeBrowserTabId, 10);
    const es = new EventSource(streamUrl);
    es.onmessage = (ev) => {
      try {
        const st = JSON.parse(ev.data) as BrowserState;
        setBrowserStatesByTab((prev) => ({ ...prev, [activeBrowserTabId]: st }));
        if (st.currentUrl && st.currentUrl !== "about:blank") {
          setUrlInputsByTab((prev) => {
            if (prev[activeBrowserTabId] === st.currentUrl) return prev;
            return { ...prev, [activeBrowserTabId]: st.currentUrl };
          });
        }
        if (st.title) {
          const shortTitle = st.title.slice(0, 22);
          setTabs((prev) => {
            const cur = prev.find((t) => t.id === activeBrowserTabId && t.kind === "browser");
            if (!cur || cur.title === shortTitle) return prev;
            return prev.map((t) =>
              t.id === activeBrowserTabId && t.kind === "browser" ? { ...t, title: shortTitle || t.title } : t,
            );
          });
        }
      } catch {
        // ignore malformed SSE frame
      }
    };
    return () => {
      es.close();
    };
  }, [activeBrowserTabId, showInAppWebview]);

  const prevBrowserRefreshSeqRef = useRef(0);
  useEffect(() => {
    if (!browserRefreshReq || browserRefreshReq.seq <= prevBrowserRefreshSeqRef.current) return;
    prevBrowserRefreshSeqRef.current = browserRefreshReq.seq;

    if (browserRefreshReq.closeBrowser) {
      const currentTabs = tabsRef.current;
      const browserTabs = currentTabs.filter((t) => t.kind === "browser");
      const toClose =
        browserRefreshReq.allTabs === false
          ? (() => {
              const active = browserTabs.find((t) => t.id === activeTabId);
              return active ? [active] : browserTabs.slice(-1);
            })()
          : browserTabs;
      const closeIds = new Set(toClose.map((t) => t.id));
      for (const t of toClose) {
        if (isTauriDesktop) {
          void invoke("inapp_browser_close", { tabId: webviewTabKey(t.id) }).catch(() => undefined);
        }
        void api.browser.close(t.id).catch(() => undefined);
      }
      if (closeIds.size > 0) {
        const omitClosed = <T,>(prev: Readonly<Record<string, T>>) => {
          const copy = { ...prev };
          for (const id of closeIds) delete copy[id];
          return copy;
        };
        setUrlInputsByTab(omitClosed);
        setLoadedUrlsByTab((prev) => {
          const next = omitClosed(prev);
          loadedUrlsByTabRef.current = next;
          return next;
        });
        setBrowserStatesByTab(omitClosed);
      }
      const remaining = currentTabs.filter((t) => !closeIds.has(t.id));
      if (!remaining.some((t) => t.kind === "browser")) {
        nativeCdpAttachedRef.current = false;
        if (isTauriDesktop) {
          void invoke("inapp_browser_hide_all").catch(() => undefined);
        }
      }
      if (remaining.length === 0) {
        setTabs([{ id: "tab-new-initial", kind: "newtab", title: "New tab" }]);
        setActiveTabId("tab-new-initial");
        onCollapseRight();
      } else {
        setTabs(remaining);
        if (closeIds.has(activeTabId)) {
          setActiveTabId(remaining[remaining.length - 1].id);
        }
        if (remaining.every((t) => t.kind === "newtab")) {
          onCollapseRight();
        }
      }
      return;
    }

    const openInNewTab = Boolean(browserRefreshReq.newTab);
    const currentTabs = tabsRef.current;
    const browserCount = currentTabs.filter((t) => t.kind === "browser").length;
    let targetId = "";
    if (!openInNewTab) {
      const activeExisting = currentTabs.find((t) => t.id === activeTabId && t.kind === "browser");
      const existing = activeExisting ?? currentTabs.find((t) => t.kind === "browser");
      if (existing) {
        targetId = existing.id;
        setActiveTabId(existing.id);
      }
    }
    if (!targetId) {
      const id = `tab-browser-${Date.now()}-${Math.random().toString(16).slice(2, 5)}`;
      targetId = id;
      setTabs((prev) => [...prev, { id, kind: "browser", title: `Tab ${browserCount + 1}` }]);
      setActiveTabId(id);
    }

    const normalizeUrlForCompare = (raw: string) => {
      const s = raw.trim();
      if (!s) return "";
      try {
        const u = new URL(s);
        const path = u.pathname.replace(/\/+$/, "") || "/";
        return `${u.origin.toLowerCase()}${path}${u.search}${u.hash}`;
      } catch {
        return s.replace(/\/+$/, "").toLowerCase();
      }
    };

    const applyNav = (tid: string, nextUrl: string, title?: string, allowNavigate = false) => {
      const trimmed = nextUrl.trim();
      if (allowNavigate && trimmed && trimmed !== "about:blank") {
        const curLoaded = (loadedUrlsByTabRef.current[tid] ?? "").trim();
        const shouldNavigate =
          !curLoaded || normalizeUrlForCompare(trimmed) !== normalizeUrlForCompare(curLoaded);
        if (shouldNavigate) {
          loadedUrlsByTabRef.current = { ...loadedUrlsByTabRef.current, [tid]: trimmed };
          setUrlInputsByTab((prev) => ({ ...prev, [tid]: trimmed }));
          setLoadedUrlsByTab((prev) => ({ ...prev, [tid]: trimmed }));
          if (isTauriDesktop && showInAppWebviewRef.current) {
            const rect = nativeViewportRef.current?.getBoundingClientRect();
            const rw = Math.round(rect?.width ?? 0);
            const rh = Math.round(rect?.height ?? 0);
            if (rw >= 40 && rh >= 40) {
              void invoke("inapp_browser_navigate", {
                tabId: webviewTabKey(tid),
                url: trimmed,
                x: Math.round(rect?.left ?? 0),
                y: Math.round(rect?.top ?? 0),
                width: rw,
                height: rh,
              }).catch(() => undefined);
            }
          }
        }
      }
      if (title) {
        setTabs((prev) =>
          prev.map((t) =>
            t.id === tid && t.kind === "browser" ? { ...t, title: title.slice(0, 22) || t.title } : t,
          ),
        );
      }
    };

    const explicitUrl = (browserRefreshReq.url ?? "").trim();
    const capturedThread = prevThreadKeyRef.current;
    const timer = window.setTimeout(() => {
      if (prevThreadKeyRef.current !== capturedThread) return;
      const tid = targetId || activeBrowserTabId;
      if (!tid) return;
      if (explicitUrl && explicitUrl !== "about:blank") {
        applyNav(tid, explicitUrl, undefined, true);
      }
      void api.browser
        .state()
        .then((st) => {
          if (prevThreadKeyRef.current !== capturedThread) return;
          setBrowserStatesByTab((prev) => ({ ...prev, [tid]: st }));
          const hasLoaded = Boolean((loadedUrlsByTabRef.current[tid] ?? "").trim());
          if (!explicitUrl && !hasLoaded && st.currentUrl) {
            applyNav(tid, st.currentUrl, st.title, true);
          } else if (st.title) {
            applyNav(tid, "", st.title, false);
          }
        })
        .catch(() => undefined);
    }, 60);
    return () => window.clearTimeout(timer);
  }, [browserRefreshReq, activeBrowserTabId, activeTabId, isTauriDesktop, webviewTabKey, onCollapseRight]);

  async function handleBrowserNavigate(targetUrl?: string, explicitTabId?: string) {
    const tid = explicitTabId ?? activeBrowserTabId;
    const raw = (targetUrl ?? (tid ? (urlInputsByTab[tid] ?? "") : "")).trim();
    if (!raw || !tid) return;
    const looksLikeDomain =
      /^https?:\/\//i.test(raw) ||
      raw === "about:blank" ||
      /^localhost(:\d+)?/i.test(raw) ||
      /^127\.0\.0\.1(:\d+)?/i.test(raw) ||
      (/^[a-z0-9-]+(\.[a-z]{2,})(\/.*)?$/i.test(raw) && !raw.includes(" "));
    const normalized =
      /^https?:\/\//i.test(raw) || raw === "about:blank"
        ? raw
        : looksLikeDomain
          ? `https://${raw}`
          : `https://www.google.com/search?q=${encodeURIComponent(raw)}`;
    setUrlInputsByTab((prev) => ({ ...prev, [tid]: normalized }));
    setLoadedUrlsByTab((prev) => ({ ...prev, [tid]: normalized }));
    if (isTauriDesktop) {
      setBrowserErr(null);
      try {
        const rect = nativeViewportRef.current?.getBoundingClientRect();
        await invoke("inapp_browser_navigate", {
          tabId: webviewTabKey(tid),
          url: normalized,
          x: Math.round(rect?.left ?? 0),
          y: Math.round(rect?.top ?? 0),
          width: Math.round(rect?.width ?? 0),
          height: Math.round(rect?.height ?? 0),
        });
      } catch (err) {
        setBrowserErr(err instanceof Error ? err.message : String(err));
      }
      return;
    }
    setBrowserBusy(true);
    setBrowserErr(null);
    try {
      const st = await api.browser.navigate(normalized, true, tid);
      setBrowserStatesByTab((prev) => ({ ...prev, [tid]: st }));
      if (st.currentUrl) setUrlInputsByTab((prev) => ({ ...prev, [tid]: st.currentUrl }));
      if (st.title) {
        setTabs((prev) =>
          prev.map((t) =>
            t.id === tid && t.kind === "browser" ? { ...t, title: st.title.slice(0, 22) || t.title } : t,
          ),
        );
      }
    } catch (err) {
      setBrowserErr(err instanceof Error ? err.message : "Browser navigation failed.");
    } finally {
      setBrowserBusy(false);
    }
  }

  async function handleBrowserAction(payload: Parameters<typeof api.browser.action>[0], silent = false) {
    const tid = payload.tabId ?? activeBrowserTabId;
    if (!silent) {
      setBrowserBusy(true);
      setBrowserErr(null);
    }
    try {
      const st = await api.browser.action({ source: "user", ...payload, ...(tid ? { tabId: tid } : {}) });
      if (tid) {
        setBrowserStatesByTab((prev) => ({ ...prev, [tid]: st }));
        if (st.currentUrl && st.currentUrl !== "about:blank") {
          setUrlInputsByTab((prev) => ({ ...prev, [tid]: st.currentUrl }));
        }
        if (st.title) {
          setTabs((prev) =>
            prev.map((t) =>
              t.id === tid && t.kind === "browser" ? { ...t, title: st.title.slice(0, 22) || t.title } : t,
            ),
          );
        }
      }
    } catch (err) {
      if (!silent) {
        setBrowserErr(err instanceof Error ? err.message : "Browser action failed.");
      }
    } finally {
      if (!silent) {
        setBrowserBusy(false);
      }
    }
  }

  return {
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
  };
}
