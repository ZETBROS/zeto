import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Dispatch, SetStateAction } from "react";
import { api } from "../../lib/api";
import { chatRegistry } from "../../lib/chatCreation";
import type { ChatItem, GitStatusResponse, PowerShellLine, PowerShellTab } from "../../types";
import { nowLabel, type ChatPatch } from "../helpers";

export interface UseWorkspaceToolsParams {
  readonly backendOnline: boolean;
  readonly setBackendOnline: Dispatch<SetStateAction<boolean>>;
  readonly activeWorkspacePath: string;
  readonly activeChatForRight: ChatItem | undefined;
  readonly chats: readonly ChatItem[];
  readonly setChats: Dispatch<SetStateAction<readonly ChatItem[]>>;
  readonly psTabs: readonly PowerShellTab[];
  readonly setPsTabs: Dispatch<SetStateAction<readonly PowerShellTab[]>>;
  readonly activePsId: string;
  readonly setActivePsId: Dispatch<SetStateAction<string>>;
  readonly handleUpdateChatPatch: (chatId: string, patch: ChatPatch) => void;
  readonly showToast: (msg: string) => void;
}

function normalizeWsKey(ws: string): string {
  return ws.trim().replace(/^\\\\\?\\/, "").replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

function normalizeGitStatus(raw: GitStatusResponse, fallbackWs: string): GitStatusResponse {
  const branch = raw.branch || "main";
  const changedFiles = Array.isArray(raw.changedFiles) ? raw.changedFiles : [];
  const branches =
    Array.isArray(raw.branches) && raw.branches.length > 0 ? raw.branches : [branch];
  return {
    ...raw,
    workspacePath: raw.workspacePath || fallbackWs,
    branch,
    branches,
    ahead: typeof raw.ahead === "number" ? raw.ahead : 0,
    behind: typeof raw.behind === "number" ? raw.behind : 0,
    changedFiles,
  };
}

export function useWorkspaceTools({
  backendOnline,
  setBackendOnline,
  activeWorkspacePath,
  activeChatForRight,
  chats,
  setChats,
  psTabs,
  setPsTabs,
  activePsId,
  setActivePsId,
  handleUpdateChatPatch,
  showToast,
}: UseWorkspaceToolsParams) {
  // ── Git status & workspace actions ─────────────────────────────────────────
  const [gitStatusState, setGitStatusState] = useState<GitStatusResponse | null>(null);
  const [gitLoading, setGitLoading] = useState(false);
  const activeWsRef = useRef(activeWorkspacePath);
  activeWsRef.current = activeWorkspacePath;
  const gitReqSeqRef = useRef(0);
  const latestSeqByWsRef = useRef<Record<string, number>>({});
  const gitCacheRef = useRef<
    Record<string, { readonly ts: number; readonly data: GitStatusResponse }>
  >({});

  const gitStatus = useMemo(() => {
    if (!gitStatusState) return null;
    if (!activeWorkspacePath) return gitStatusState;
    return normalizeWsKey(gitStatusState.workspacePath) === normalizeWsKey(activeWorkspacePath)
      ? gitStatusState
      : null;
  }, [gitStatusState, activeWorkspacePath]);

  const applyGitStatus = useCallback(
    (status: GitStatusResponse) => {
      const wsKey = normalizeWsKey(status.workspacePath);
      gitCacheRef.current[wsKey] = { ts: Date.now(), data: status };
      if (wsKey === normalizeWsKey(activeWsRef.current)) {
        setGitStatusState(status);
      }
    },
    [],
  );

  const refreshGitForWorkspace = useCallback(
    async (wsPath: string, force = false) => {
      if (!wsPath) return;
      const wsKey = normalizeWsKey(wsPath);
      const cached = gitCacheRef.current[wsKey];
      if (!force && cached && Date.now() - cached.ts < 20_000) {
        if (wsKey === normalizeWsKey(activeWsRef.current)) {
          setGitStatusState((prev) => (prev === cached.data ? prev : cached.data));
        }
        return;
      }
      const seq = ++gitReqSeqRef.current;
      latestSeqByWsRef.current[wsKey] = seq;
      if (wsKey === normalizeWsKey(activeWsRef.current)) {
        setGitLoading(true);
      }
      try {
        const status = normalizeGitStatus(await api.git.status(wsPath), wsPath);
        if (seq < (latestSeqByWsRef.current[wsKey] ?? 0)) return;
        applyGitStatus(status);
        setChats((prev) =>
          prev.map((c) =>
            normalizeWsKey(c.workspacePath) === wsKey
              ? {
                  ...c,
                  ...(status.isGitRepo && status.branch ? { gitBranch: status.branch } : {}),
                  changedFiles: status.changedFiles,
                }
              : c,
          ),
        );
      } catch {
        // Keep fallback state if backend offline
      } finally {
        if (wsKey === normalizeWsKey(activeWsRef.current) && seq >= (latestSeqByWsRef.current[wsKey] ?? 0)) {
          setGitLoading(false);
        }
      }
    },
    [setChats, applyGitStatus],
  );

  useEffect(() => {
    if (!backendOnline) return;
    void refreshGitForWorkspace(activeWorkspacePath);
  }, [backendOnline, activeWorkspacePath, refreshGitForWorkspace]);

  async function handleCheckoutBranch(chatId: string, workspacePath: string, branch: string) {
    handleUpdateChatPatch(chatId, { gitBranch: branch });
    if (!backendOnline || !gitStatus?.isGitRepo) return;
    try {
      const nextStatus = normalizeGitStatus(
        await api.git.checkout(workspacePath, branch),
        workspacePath,
      );
      applyGitStatus(nextStatus);
      showToast(`Checked out branch ${nextStatus.branch}`);
    } catch (err) {
      showToast(err instanceof Error ? err.message : `Failed to checkout ${branch}`);
      void refreshGitForWorkspace(workspacePath);
    }
  }

  async function handleOpenExternalWorkspace(workspacePath: string, app: "vscode" | "explorer") {
    if (backendOnline) {
      try {
        const res = await api.git.openExternal(workspacePath, app);
        showToast(res.message);
        return;
      } catch (err) {
        showToast(err instanceof Error ? err.message : `Could not open ${app}`);
        return;
      }
    }
    showToast(`Opened ${workspacePath} in ${app === "vscode" ? "VS Code" : "Explorer"}`);
  }

  async function handleToggleStageFile(
    chatId: string,
    fileId: string,
    filePath: string,
    nextStaged: boolean,
  ) {
    if (backendOnline && gitStatus?.isGitRepo) {
      try {
        const updated = normalizeGitStatus(
          await api.git.stage(gitStatus.workspacePath, filePath, nextStaged),
          gitStatus.workspacePath,
        );
        applyGitStatus(updated);
        const updKey = normalizeWsKey(updated.workspacePath);
        setChats((prev) =>
          prev.map((c) =>
            normalizeWsKey(c.workspacePath) === updKey
              ? { ...c, changedFiles: updated.changedFiles }
              : c,
          ),
        );
        return;
      } catch (err) {
        showToast(err instanceof Error ? err.message : "Failed to stage/unstage file");
        return;
      }
    }
    setChats((prev) =>
      prev.map((c) =>
        c.id === chatId && c.changedFiles
          ? {
              ...c,
              changedFiles: c.changedFiles.map((f) =>
                f.id === fileId ? { ...f, staged: nextStaged } : f,
              ),
            }
          : c,
      ),
    );
  }

  async function handleCommitActiveChat(chatId: string, customMessage?: string) {
    const target = chats.find((c) => c.id === chatId);
    if (!target) return;

    if (backendOnline && gitStatus?.isGitRepo) {
      try {
        const res = await api.git.commit(
          target.workspacePath,
          customMessage || "Apply verified operator updates",
          chatId,
        );
        applyGitStatus(normalizeGitStatus(res.status, target.workspacePath));
        showToast(`Committed ${res.commitHash} on ${res.status.branch || effectiveBranch}`);
        // Reload updated chat with commit message appended by backend
        const chatsRes = await api.chats.list().catch(() => null);
        if (chatsRes?.ok) setChats((prev) => chatRegistry.mergeChats(prev, chatsRes.chats));
        return;
      } catch (err) {
        showToast(err instanceof Error ? err.message : "Git commit failed");
        return;
      }
    }

    if (!target.changedFiles || target.changedFiles.length === 0) return;
    const count = target.changedFiles.length;
    setChats((prev) =>
      prev.map((c) =>
        c.id === chatId
          ? {
              ...c,
              changedFiles: [],
              updatedAgo: "now",
              messages: [
                ...c.messages,
                {
                  id: `commit-${Date.now()}`,
                  role: "head-agent",
                  author: "Head Agent",
                  timestamp: nowLabel(),
                  thoughtSummary: `Committed ${count} file(s) on ${c.gitBranch}`,
                  text: `Committed **${count} file${count === 1 ? "" : "s"}** to \`${c.gitBranch}\`. Working tree is now clean.`,
                },
              ],
            }
          : c,
      ),
    );
  }

  async function handleClearTrackedDiffs(workspacePath: string) {
    if (!backendOnline || !workspacePath) return;
    try {
      const updated = normalizeGitStatus(await api.git.clearTracked(workspacePath), workspacePath);
      const wsKey = normalizeWsKey(workspacePath);
      applyGitStatus(updated);
      setChats((prev) =>
        prev.map((c) => (normalizeWsKey(c.workspacePath) === wsKey ? { ...c, changedFiles: [] } : c)),
      );
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to clear tracked changes");
    }
  }

  const effectiveChangedFiles = useMemo(
    () =>
      backendOnline && gitStatus
        ? Array.isArray(gitStatus.changedFiles)
          ? gitStatus.changedFiles
          : []
        : Array.isArray(activeChatForRight?.changedFiles)
          ? activeChatForRight.changedFiles
          : [],
    [backendOnline, gitStatus, activeChatForRight?.changedFiles],
  );

  const effectiveBranch =
    backendOnline && gitStatus?.isGitRepo
      ? gitStatus.branch || "main"
      : activeChatForRight?.gitBranch ?? "main";

  const effectiveBranches = useMemo(
    () =>
      backendOnline &&
      gitStatus?.isGitRepo &&
      Array.isArray(gitStatus.branches) &&
      gitStatus.branches.length > 0
        ? gitStatus.branches
        : [effectiveBranch],
    [backendOnline, gitStatus, effectiveBranch],
  );

  // ── Real Windows PowerShell tab handlers ────────────────────────────────────
  const [psRunningTabId, setPsRunningTabId] = useState<string | null>(null);

  function appendPsLines(tabId: string, newLines: readonly PowerShellLine[]) {
    setPsTabs((prev) =>
      prev.map((tab) =>
        tab.id === tabId ? { ...tab, lines: [...tab.lines.slice(-140), ...newLines] } : tab,
      ),
    );
  }

  async function handleRunPsCommand(tabId: string, rawCmd: string) {
    const cmd = rawCmd.trim();
    const tab = psTabs.find((t) => t.id === tabId);
    if (!tab || !cmd) return;

    setPsRunningTabId(tabId);
    try {
      const res = await api.powershell.run({
        tabId,
        command: cmd,
        cwd: tab.cwd,
        permissionLevel: "full",
        workspacePath: tab.cwd,
        interactiveTab: true,
      });
      setBackendOnline(true);
      if (res.tab) {
        const updatedTab = res.tab;
        setPsTabs((prev) => prev.map((t) => (t.id === updatedTab.id ? updatedTab : t)));
      } else if (Array.isArray(res.lines) && res.lines.length > 0) {
        appendPsLines(tabId, res.lines);
      }
      return;
    } catch (err) {
      appendPsLines(tabId, [
        { id: `ps-cmd-${Date.now()}`, kind: "cmd", text: `PS ${tab.cwd}> ${cmd}` },
        {
          id: `ps-err-${Date.now() + 1}`,
          kind: "err",
          text: err instanceof Error ? err.message : "PowerShell execution failed.",
        },
      ]);
      return;
    } finally {
      setPsRunningTabId(null);
    }
  }

  async function handleCreatePsTab(): Promise<PowerShellTab> {
    if (backendOnline) {
      try {
        const res = await api.powershell.createTab({ cwd: activeWorkspacePath });
        setPsTabs(res.tabs);
        setActivePsId(res.tab.id);
        return res.tab;
      } catch {
        // fallback below
      }
    }
    const nextNum = psTabs.length + 1;
    const id = `ps-${Date.now()}`;
    const nextTab: PowerShellTab = {
      id,
      title: `PS ${nextNum}: shell`,
      cwd: activeWorkspacePath,
      lines: [
        {
          id: `${id}-init`,
          kind: "info",
          text: `PowerShell session #${nextNum} ready (${activeWorkspacePath})`,
        },
      ],
    };
    setPsTabs((prev) => [...prev, nextTab]);
    setActivePsId(id);
    return nextTab;
  }

  async function handleClosePsTab(tabId: string) {
    if (psTabs.length <= 1) return;
    setPsTabs((prev) => {
      const next = prev.filter((t) => t.id !== tabId);
      if (activePsId === tabId && next[0]) setActivePsId(next[0].id);
      return next;
    });
    if (backendOnline) {
      try {
        const res = await api.powershell.deleteTab(tabId);
        setPsTabs(res.tabs);
      } catch {
        // optimistic removal already applied
      }
    }
  }

  async function handleClearPsTab(tabId: string) {
    setPsTabs((prev) => prev.map((t) => (t.id === tabId ? { ...t, lines: [] } : t)));
    if (backendOnline) {
      try {
        const res = await api.powershell.clearTab(tabId);
        setPsTabs((prev) => prev.map((t) => (t.id === res.tab.id ? res.tab : t)));
      } catch {
        // ignore
      }
    }
  }

  return {
    gitStatus,
    gitLoading,
    refreshGitForWorkspace,
    handleCheckoutBranch,
    handleOpenExternalWorkspace,
    handleToggleStageFile,
    handleClearTrackedDiffs,
    handleCommitActiveChat,
    effectiveChangedFiles,
    effectiveBranch,
    effectiveBranches,
    psRunningTabId,
    handleRunPsCommand,
    handleCreatePsTab,
    handleClosePsTab,
    handleClearPsTab,
  };
}
