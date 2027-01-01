import { useEffect, useRef, useState, type Dispatch, type RefObject, type SetStateAction } from "react";
import {
  ArrowLeft,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  FileCode2,
  FileDiff,
  FileText,
  Folder,
  FolderOpen,
  GitBranch,
  GitCommitHorizontal,
  Globe,
  Loader2,
  RefreshCw,
  Search,
  Terminal,
  Trash2,
} from "lucide-react";
import type { DiffFile, FsEntry, GitStatusResponse, PermissionLevel, PowerShellTab } from "../../types";
import { CustomSelect } from "../CustomSelect";
import { StackedChangesView } from "./StackedChangesView";
import { WorkbenchFileEditor, type EditorConflictInfo } from "./EditorConflictBar";
import { formatBytes, type WorkbenchTab } from "./useBrowserTabController";

export interface WorkbenchFileDoc {
  readonly content: string;
  readonly original: string;
  readonly version?: string;
  readonly loading?: boolean;
  readonly saving?: boolean;
  readonly error?: string;
  readonly notice?: string;
  readonly conflict?: EditorConflictInfo;
}

export interface WorkbenchFsCacheEntry {
  readonly path: string;
  readonly parentPath: string | null;
  readonly entries: readonly FsEntry[];
  readonly loading?: boolean;
  readonly error?: string;
}

function formatFullDiffPath(workspacePath: string, filePath: string): string {
  const fp = filePath.trim().replace(/^\\\\\?\\/, "");
  if (/^[A-Za-z]:[\\/]/.test(fp) || fp.startsWith("/") || fp.startsWith("\\\\")) {
    return /^[A-Za-z]:[\\/]/.test(fp) ? fp.replace(/\//g, "\\") : fp;
  }
  const ws = workspacePath.trim().replace(/^\\\\\?\\/, "").replace(/[\\/]+$/, "");
  if (!ws) return fp;
  const sep = /^[A-Za-z]:[\\/]/.test(ws) || ws.startsWith("\\\\") ? "\\" : "/";
  return `${ws}${sep}${fp.replace(/^\.[\\/]/, "").replace(/[\\/]+/g, sep)}`;
}

export function WorkbenchCoreTabs({
  activeTab,
  workspacePath,
  omniQuery,
  setOmniQuery,
  creatingPs,
  transformTabTo,
  activePsTab,
  psTabs,
  psRunning,
  psInput,
  setPsInput,
  psOutputRef,
  liveAgentCommand,
  openCommandRequest,
  liveCmdCopied,
  setLiveCmdCopied,
  activePermissionLevel,
  onClearPsTab,
  onRunPsCommand,
  activeBranch,
  branchOptions,
  gitLoading,
  gitStatus,
  changedFiles,
  totalAdd,
  totalDel,
  activeDiffFile,
  setSelectedDiffId,
  commitOpen,
  setCommitOpen,
  commitMsg,
  setCommitMsg,
  onRefreshGit,
  onCheckoutBranch,
  onToggleStageFile,
  onCommitChanges,
  onSendDiffComment,
  fsCache,
  fsFilter,
  setFsFilter,
  loadDirectory,
  openFileInTab,
  setTabs,
  fileDocs,
  setFileDocs,
  saveActiveFile,
  onReloadFile,
}: {
  readonly activeTab: WorkbenchTab | undefined;
  readonly workspacePath: string;
  readonly omniQuery: string;
  readonly setOmniQuery: Dispatch<SetStateAction<string>>;
  readonly creatingPs: boolean;
  readonly transformTabTo: (tabId: string, kind: "powershell" | "diff" | "files" | "browser" | "canvas", initialUrl?: string) => Promise<void>;
  readonly activePsTab: PowerShellTab | undefined;
  readonly psTabs: readonly PowerShellTab[];
  readonly psRunning: boolean;
  readonly psInput: string;
  readonly setPsInput: Dispatch<SetStateAction<string>>;
  readonly psOutputRef: RefObject<HTMLDivElement | null>;
  readonly liveAgentCommand?: { readonly command: string; readonly cwd?: string } | null;
  readonly openCommandRequest?: {
    readonly command?: string;
    readonly cwd?: string;
    readonly running?: boolean;
    readonly output?: string;
    readonly seq: number;
  } | null;
  readonly liveCmdCopied: boolean;
  readonly setLiveCmdCopied: Dispatch<SetStateAction<boolean>>;
  readonly activePermissionLevel: PermissionLevel;
  readonly onClearPsTab: (id: string) => void;
  readonly onRunPsCommand: (tabId: string, command: string) => void;
  readonly activeBranch: string;
  readonly branchOptions: readonly { readonly value: string; readonly label: string }[];
  readonly gitLoading: boolean;
  readonly gitStatus: GitStatusResponse | null;
  readonly changedFiles: readonly DiffFile[];
  readonly filteredChangedFiles: readonly DiffFile[];
  readonly totalAdd: number;
  readonly totalDel: number;
  readonly activeDiffFile: DiffFile | undefined;
  readonly setSelectedDiffId: Dispatch<SetStateAction<string>>;
  readonly diffFilter: string;
  readonly setDiffFilter: Dispatch<SetStateAction<string>>;
  readonly diffComment: string;
  readonly setDiffComment: Dispatch<SetStateAction<string>>;
  readonly commitOpen: boolean;
  readonly setCommitOpen: Dispatch<SetStateAction<boolean>>;
  readonly commitMsg: string;
  readonly setCommitMsg: Dispatch<SetStateAction<string>>;
  readonly onRefreshGit: () => void;
  readonly onCheckoutBranch: (branch: string) => void;
  readonly onToggleStageFile: (fileId: string, filePath: string, nextStaged: boolean) => void;
  readonly onClearTrackedDiffs?: () => void;
  readonly onCommitChanges: (message?: string) => void;
  readonly onSendDiffComment: (filePath: string, comment: string) => void;
  readonly fsCache: Readonly<Record<string, WorkbenchFsCacheEntry>>;
  readonly fsFilter: string;
  readonly setFsFilter: Dispatch<SetStateAction<string>>;
  readonly loadDirectory: (dirPath: string) => void;
  readonly openFileInTab: (filePath: string, fileName: string, replaceTabId?: string) => void;
  readonly setTabs: Dispatch<SetStateAction<readonly WorkbenchTab[]>>;
  readonly fileDocs: Readonly<Record<string, WorkbenchFileDoc>>;
  readonly setFileDocs: Dispatch<SetStateAction<Readonly<Record<string, WorkbenchFileDoc>>>>;
  readonly saveActiveFile: (filePath: string, force?: boolean) => Promise<void>;
  readonly onReloadFile: (filePath: string, forceReload?: boolean) => Promise<void>;
}) {
  const [focusedCmd, setFocusedCmd] = useState<{
    readonly command: string;
    readonly cwd?: string;
    readonly running?: boolean;
    readonly output?: string;
  } | null>(null);
  const [cmdExpanded, setCmdExpanded] = useState(false);
  const [liveCmdExpanded, setLiveCmdExpanded] = useState(false);
  const [vaultPane, setVaultPane] = useState<"files" | "history">("files");
  const lastCmdSeqRef = useRef(0);
  useEffect(() => {
    setVaultPane("files");
  }, [workspacePath]);
  useEffect(() => {
    if (!openCommandRequest || openCommandRequest.seq <= lastCmdSeqRef.current) return;
    lastCmdSeqRef.current = openCommandRequest.seq;
    setCmdExpanded(false);
    setFocusedCmd(
      openCommandRequest.command
        ? {
            command: openCommandRequest.command,
            cwd: openCommandRequest.cwd,
            running: openCommandRequest.running,
            output: openCommandRequest.output,
          }
        : null,
    );
  }, [openCommandRequest]);

  const firstCommandPreview = (cmd: string): { readonly line: string; readonly hasMore: boolean } => {
    const rawLines = cmd.replace(/\r\n/g, "\n").split("\n");
    const nonEmpty = rawLines.map((l) => l.trim()).filter(Boolean);
    const first = nonEmpty[0] ?? cmd.trim();
    return {
      line: first,
      hasMore: nonEmpty.length > 1 || rawLines.length > 1,
    };
  };

  const extractMatchingResult = (command: string): string => {
    const targetFirst = firstCommandPreview(command).line;
    const lines = activePsTab?.lines ?? [];
    for (let i = lines.length - 1; i >= 0; i--) {
      const ln = lines[i];
      if (ln.kind === "cmd" && targetFirst && ln.text.includes(targetFirst)) {
        const out: string[] = [];
        for (let j = i + 1; j < lines.length; j++) {
          if (lines[j].kind === "cmd") break;
          out.push(lines[j].text);
        }
        return out.join("\n").trim();
      }
    }
    return "";
  };
  return (
    <>
        {/* 0. BROWSER-STYLE NEW TAB START PAGE (MATCHING REFERENCE SCREENSHOT!) */}
        {activeTab?.kind === "newtab" ? (
          <section className="zbNewTabPage" aria-label="New tab">
            <div className="zbNewTabInner">
              <form
                className="zbOmniBar"
                onSubmit={(e) => {
                  e.preventDefault();
                  const q = omniQuery.trim();
                  if (!q) return;
                  const looksLikeUrl =
                    /^https?:\/\//i.test(q) ||
                    /^localhost(:\d+)?/i.test(q) ||
                    /^127\.0\.0\.1(:\d+)?/i.test(q) ||
                    (/^[a-z0-9-]+(\.[a-z]{2,})(\/.*)?$/i.test(q) && !q.includes(" "));
                  if (looksLikeUrl) {
                    const target = /^https?:\/\//i.test(q) ? q : `http://${q}`;
                    void transformTabTo(activeTab.id, "browser", target);
                    return;
                  }
                  const entries = fsCache[workspacePath]?.entries ?? [];
                  const match = entries.find((item) =>
                    item.name.toLowerCase().includes(q.toLowerCase()),
                  );
                  if (match) {
                    if (match.isDir) {
                      setTabs((prev) =>
                        prev.map((t) =>
                          t.id === activeTab.id
                            ? { id: activeTab.id, kind: "files", dirPath: match.path, title: match.name }
                            : t,
                        ),
                      );
                    } else {
                      openFileInTab(match.path, match.name, activeTab.id);
                    }
                  }
                }}
              >
                <Search size={15} style={{ color: "var(--ink-muted)", flexShrink: 0 }} />
                <input
                  className="zbOmniInput"
                  placeholder="Search files or enter a URL"
                  value={omniQuery}
                  onChange={(e) => setOmniQuery(e.target.value)}
                  autoFocus
                />
              </form>

              <div className="zbNewTabSection">
                <div className="zbNewTabHeading">Open</div>
                <div className="zbOpenGrid">
                  <button
                    type="button"
                    className="zbOpenTile"
                    disabled={creatingPs}
                    onClick={() => {
                      void transformTabTo(activeTab.id, "powershell");
                    }}
                  >
                    <Terminal size={17} />
                    <span>{creatingPs ? "Opening…" : "Terminal"}</span>
                  </button>
                  <button
                    type="button"
                    className="zbOpenTile"
                    onClick={() => {
                      void transformTabTo(activeTab.id, "diff");
                    }}
                  >
                    <FileDiff size={17} />
                    <span>Changes</span>
                  </button>
                  <button
                    type="button"
                    className="zbOpenTile"
                    onClick={() => {
                      void transformTabTo(activeTab.id, "files");
                    }}
                  >
                    <FolderOpen size={17} />
                    <span>Files</span>
                  </button>
                  <button
                    type="button"
                    className="zbOpenTile"
                    onClick={() => {
                      void transformTabTo(activeTab.id, "browser");
                    }}
                  >
                    <Globe size={17} />
                    <span>Browser</span>
                  </button>
                </div>
              </div>
            </div>
          </section>
        ) : null}

        {/* 1. POWERSHELL TERMINAL TAB */}
        {activeTab?.kind === "powershell" && activePsTab ? (
          <section className="zbPsFullPane" aria-label="PowerShell terminal tab">
            <div className="zbPsToolbar">
              <span
                className="zbMuted"
                style={{
                  fontFamily: "var(--font-mono)",
                  fontSize: 11.5,
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                  minWidth: 0,
                }}
                title={activePsTab.cwd}
              >
                {activePsTab.cwd}
              </span>
              <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
                <button
                  type="button"
                  className="zbMiniIconBtn"
                  title="Clear terminal output"
                  onClick={() => onClearPsTab(activePsTab.id)}
                >
                  <Trash2 size={12} />
                </button>
              </div>
            </div>

            <div
              ref={psOutputRef}
              className="zbPsOutput"
              onClick={() => {
                if (focusedCmd) return;
                const sel = window.getSelection()?.toString();
                if (!sel) {
                  const inp = document.querySelector<HTMLInputElement>(".zbPsInlineInput");
                  inp?.focus();
                }
              }}
            >
              {focusedCmd ? (() => {
                const isStillRunning = Boolean(
                  focusedCmd.running && liveAgentCommand?.command === focusedCmd.command,
                );
                const preview = firstCommandPreview(focusedCmd.command);
                const resultText =
                  (focusedCmd.output?.trim() || "") || extractMatchingResult(focusedCmd.command);
                return (
                  <div className="zbPsFocusedStack">
                    <div className="zbPsLiveCmdCard" aria-live="polite">
                      <div className="zbPsLiveCmdHeader">
                        <span className="zbPsLiveCmdTitle">
                          {isStillRunning ? (
                            <Loader2 size={12} className="zbSpinIcon" style={{ color: "var(--accent)", flexShrink: 0 }} />
                          ) : (
                            <Terminal size={12} style={{ color: "var(--ink-muted)", flexShrink: 0 }} />
                          )}
                          <span>{isStillRunning ? "Running command" : "Command"}</span>
                          {focusedCmd.cwd ? (
                            <span className="zbPsLiveCmdCwd" title={focusedCmd.cwd}>
                              {focusedCmd.cwd}
                            </span>
                          ) : null}
                        </span>
                        <div style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                          <button
                            type="button"
                            className="zbMiniIconBtn"
                            title="Copy command"
                            aria-label="Copy command"
                            onClick={(e) => {
                              e.stopPropagation();
                              void navigator.clipboard?.writeText(focusedCmd.command).catch(() => undefined);
                              setLiveCmdCopied(true);
                              window.setTimeout(() => setLiveCmdCopied(false), 1400);
                            }}
                          >
                            {liveCmdCopied ? <Check size={12} /> : <Copy size={12} />}
                          </button>
                          <button
                            type="button"
                            className="zbMiniIconBtn"
                            title={cmdExpanded ? "Collapse command" : "Expand command"}
                            aria-label={cmdExpanded ? "Collapse command" : "Expand command"}
                            aria-expanded={cmdExpanded}
                            onClick={(e) => {
                              e.stopPropagation();
                              setCmdExpanded((v) => !v);
                            }}
                          >
                            {cmdExpanded ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                          </button>
                        </div>
                      </div>
                      {cmdExpanded ? (
                        <pre className="zbPsLiveCmdCode">{focusedCmd.command}</pre>
                      ) : (
                        <button
                          type="button"
                          className="zbPsLiveCmdPreview"
                          title="Click to expand full command"
                          onClick={(e) => {
                            e.stopPropagation();
                            setCmdExpanded(true);
                          }}
                        >
                          <span className="zbPsLiveCmdPreviewText">
                            {preview.line}
                            {preview.hasMore ? "…" : ""}
                          </span>
                        </button>
                      )}
                    </div>

                    <div className="zbPsResultCard" aria-live="polite">
                      <div className="zbPsResultHeader">
                        <span>Result</span>
                        {isStillRunning ? (
                          <span className="zbMuted" style={{ display: "inline-flex", alignItems: "center", gap: 5, fontSize: 11 }}>
                            <Loader2 size={11} className="zbSpinIcon" />
                            Running…
                          </span>
                        ) : resultText ? (
                          <span className="zbMuted" style={{ fontSize: 11 }}>
                            {resultText.split("\n").length} line{resultText.split("\n").length === 1 ? "" : "s"}
                          </span>
                        ) : null}
                      </div>
                      {resultText ? (
                        <pre className="zbPsResultBody">{resultText}</pre>
                      ) : (
                        <div className="zbPsResultEmpty">
                          {isStillRunning ? "Waiting for output…" : "No output captured for this command."}
                        </div>
                      )}
                    </div>
                  </div>
                );
              })() : (
                <>
                  {activePsTab.lines.map((line) => (
                    <div key={line.id} className={`zbPsLine--${line.kind}`}>
                      {line.text}
                    </div>
                  ))}
                  {liveAgentCommand?.command && activePsTab.id === psTabs[0]?.id ? (() => {
                    const livePreview = firstCommandPreview(liveAgentCommand.command);
                    return (
                    <div className="zbPsLiveCmdCard" aria-live="polite">
                      <div className="zbPsLiveCmdHeader">
                        <span className="zbPsLiveCmdTitle">
                          <Loader2 size={12} className="zbSpinIcon" style={{ color: "var(--accent)", flexShrink: 0 }} />
                          <span>Running command</span>
                          {liveAgentCommand.cwd ? (
                            <span className="zbPsLiveCmdCwd" title={liveAgentCommand.cwd}>
                              {liveAgentCommand.cwd}
                            </span>
                          ) : null}
                        </span>
                        <div style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                          <button
                            type="button"
                            className="zbMiniIconBtn"
                            title="Copy command"
                            aria-label="Copy command"
                            onClick={(e) => {
                              e.stopPropagation();
                              void navigator.clipboard?.writeText(liveAgentCommand.command).catch(() => undefined);
                              setLiveCmdCopied(true);
                              window.setTimeout(() => setLiveCmdCopied(false), 1400);
                            }}
                          >
                            {liveCmdCopied ? <Check size={12} /> : <Copy size={12} />}
                          </button>
                          <button
                            type="button"
                            className="zbMiniIconBtn"
                            title={liveCmdExpanded ? "Collapse command" : "Expand command"}
                            aria-label={liveCmdExpanded ? "Collapse command" : "Expand command"}
                            aria-expanded={liveCmdExpanded}
                            onClick={(e) => {
                              e.stopPropagation();
                              setLiveCmdExpanded((v) => !v);
                            }}
                          >
                            {liveCmdExpanded ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                          </button>
                        </div>
                      </div>
                      {liveCmdExpanded ? (
                        <pre className="zbPsLiveCmdCode">{liveAgentCommand.command}</pre>
                      ) : (
                        <button
                          type="button"
                          className="zbPsLiveCmdPreview"
                          title="Click to expand full command"
                          onClick={(e) => {
                            e.stopPropagation();
                            setLiveCmdExpanded(true);
                          }}
                        >
                          <span className="zbPsLiveCmdPreviewText">
                            {livePreview.line}
                            {livePreview.hasMore ? "…" : ""}
                          </span>
                        </button>
                      )}
                    </div>
                    );
                  })() : null}
                  {psRunning ? (
                    <div className="zbPsLine--info" style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      <Loader2 size={12} className="zbSpinIcon" /> Running…
                    </div>
                  ) : (
                    <form
                      className="zbPsInlinePrompt"
                      onSubmit={(e) => {
                        e.preventDefault();
                        if (!psInput.trim() || psRunning) return;
                        onRunPsCommand(activePsTab.id, psInput);
                        setPsInput("");
                      }}
                    >
                      <span className="zbPsInlinePrefix">PS {activePsTab.cwd}&gt;</span>
                      <input
                        className="zbPsInlineInput"
                        aria-label="PowerShell command input"
                        value={psInput}
                        onChange={(e) => setPsInput(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.ctrlKey && e.key.toLowerCase() === "l") {
                            e.preventDefault();
                            onClearPsTab(activePsTab.id);
                          }
                        }}
                        autoComplete="off"
                        spellCheck={false}
                        autoFocus
                      />
                    </form>
                  )}
                </>
              )}
            </div>
          </section>
        ) : null}

        {/* 2. CHANGES / DIFF TAB (GIT REPO OR TRACKED NON-GIT EDITS) */}
        {activeTab?.kind === "diff" ? (() => {
          const isGitRepo = gitStatus?.isGitRepo === true;
          const isUnknownRepo = gitStatus === null;
          return (
          <section className="zbChangesTab" aria-label="Changes and diff reviewer">
            {isGitRepo ? (
              <div className="zbChangesToolbar">
                <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0, flexWrap: "wrap" }}>
                  <CustomSelect
                    ariaLabel="Git branch"
                    variant="ghost"
                    value={activeBranch}
                    options={branchOptions}
                    onChange={onCheckoutBranch}
                    leadingIcon={<GitBranch size={13} />}
                  />
                  {changedFiles.length > 0 ? (
                    <span className="zbChatDiffTiny">
                      <span className="zbDiffAdd">+{totalAdd}</span>
                      <span className="zbDiffDel">-{totalDel}</span>
                    </span>
                  ) : null}
                </div>

                <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  <button
                    type="button"
                    className="zbMiniIconBtn"
                    title="Refresh git status"
                    onClick={onRefreshGit}
                  >
                    <RefreshCw size={13} className={gitLoading ? "zbSpinIcon" : undefined} />
                  </button>
                  {changedFiles.length > 0 ? (
                    <button
                      type="button"
                      className="zbHeaderBtn"
                      style={{ height: 26, fontSize: 11.5, padding: "0 9px" }}
                      onClick={() => setCommitOpen((v) => !v)}
                    >
                      <GitCommitHorizontal size={13} /> Commit
                    </button>
                  ) : null}
                </div>
              </div>
            ) : null}

            {isGitRepo && commitOpen && changedFiles.length > 0 ? (
              <form
                className="zbDiffCommentBar"
                style={{ borderTop: 0, borderBottom: "1px solid var(--border)" }}
                onSubmit={(e) => {
                  e.preventDefault();
                  onCommitChanges(commitMsg.trim() || "Apply verified operator updates");
                  setCommitMsg("");
                  setCommitOpen(false);
                }}
              >
                <input
                  className="zbUrlInput"
                  style={{ fontFamily: "var(--font-body)" }}
                  placeholder="Commit message…"
                  value={commitMsg}
                  onChange={(e) => setCommitMsg(e.target.value)}
                  autoFocus
                />
                <button type="submit" className="zbBtn zbBtn--primary" style={{ padding: "4px 10px", fontSize: 11.5 }}>
                  Commit
                </button>
              </form>
            ) : null}

            {changedFiles.length === 0 && !(!isGitRepo && vaultPane === "history") ? (
              gitLoading ? (
                <div className="zbEmptyCenter">
                  <Loader2 size={20} className="zbSpinIcon" style={{ color: "var(--accent)", marginBottom: 8 }} />
                  <span className="zbMuted" style={{ fontSize: 12 }}>Loading changes…</span>
                </div>
              ) : (
                <div className="zbEmptyCenter">
                  <FileDiff size={24} style={{ color: "var(--ink-muted)", marginBottom: 8 }} />
                  <strong style={{ fontSize: 13.5 }}>
                    {isGitRepo ? "Working tree clean" : isUnknownRepo ? "No changes loaded" : "No tracked changes yet"}
                  </strong>
                  <span className="zbMuted" style={{ fontSize: 12 }}>
                    {isGitRepo ? (
                      <>Branch <code>{activeBranch}</code> has no uncommitted changes.</>
                    ) : (
                      <>
                        <code>{workspacePath}</code> has no <code>.git</code> folder — edits Zeto makes here appear automatically with red/green diffs.
                      </>
                    )}
                  </span>
                  {!isGitRepo && (gitStatus?.vaultStats?.checkpoints ?? 0) > 0 ? (
                    <button
                      type="button"
                      className="zbBtn"
                      style={{ marginTop: 10, fontSize: 11.5 }}
                      onClick={() => setVaultPane("history")}
                    >
                      View checkpoints ({gitStatus?.vaultStats?.checkpoints})
                    </button>
                  ) : null}
                </div>
              )
            ) : (
              <StackedChangesView
                workspacePath={workspacePath}
                isGitRepo={isGitRepo}
                gitStatus={gitStatus}
                gitLoading={gitLoading}
                changedFiles={changedFiles}
                totalAdd={totalAdd}
                totalDel={totalDel}
                selectedDiffId={activeDiffFile?.id ?? null}
                vaultPane={vaultPane}
                setVaultPane={setVaultPane}
                setSelectedDiffId={setSelectedDiffId}
                onToggleStageFile={onToggleStageFile}
                onRefreshGit={onRefreshGit}
                onSendDiffComment={onSendDiffComment}
                formatFullPath={formatFullDiffPath}
              />
            )}
          </section>
          );
        })() : null}

        {/* 3. WORKSPACE FILES & FOLDERS EXPLORER TAB */}
        {activeTab?.kind === "files" ? (
          <section className="zbFsPane" aria-label="Workspace files and folders">
            {(() => {
              const dirState = fsCache[activeTab.dirPath];
              const q = fsFilter.trim().toLowerCase();
              const visibleEntries = (dirState?.entries ?? []).filter((entry) =>
                !q ? true : entry.name.toLowerCase().includes(q),
              );
              return (
                <>
                  <div className="zbChangesToolbar">
                    <div style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0, flex: 1 }}>
                      {dirState?.parentPath ? (
                        <button
                          type="button"
                          className="zbMiniIconBtn"
                          title="Up one folder"
                          onClick={() => {
                            const parent = dirState.parentPath!;
                            const label = parent.split(/[\\/]/).filter(Boolean).pop() || parent;
                            setTabs((prev) =>
                              prev.map((t) =>
                                t.id === activeTab.id && t.kind === "files"
                                  ? { ...t, dirPath: parent, title: label }
                                  : t,
                              ),
                            );
                          }}
                        >
                          <ArrowLeft size={13} />
                        </button>
                      ) : null}
                      <span
                        style={{
                          fontFamily: "var(--font-mono)",
                          fontSize: 11.5,
                          color: "var(--ink-secondary)",
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                        }}
                        title={activeTab.dirPath}
                      >
                        {activeTab.dirPath}
                      </span>
                    </div>
                    <button
                      type="button"
                      className="zbMiniIconBtn"
                      title="Refresh folder"
                      onClick={() => {
                        void loadDirectory(activeTab.dirPath);
                      }}
                    >
                      <RefreshCw size={13} className={dirState?.loading ? "zbSpinIcon" : undefined} />
                    </button>
                  </div>

                  <div style={{ padding: "8px 10px 4px" }}>
                    <div className="zbTreeSearchWrap">
                      <Search size={12} style={{ color: "var(--ink-muted)", flexShrink: 0 }} />
                      <input
                        className="zbTreeSearchInput"
                        placeholder="Filter files and folders…"
                        value={fsFilter}
                        onChange={(e) => setFsFilter(e.target.value)}
                      />
                    </div>
                  </div>

                  {dirState?.error ? (
                    <div style={{ padding: 12 }}>
                      <div className="zbInlineNotice zbInlineNotice--err">{dirState.error}</div>
                    </div>
                  ) : null}

                  <div className="zbFsList">
                    {visibleEntries.map((entry) => (
                      <button
                        key={entry.path}
                        type="button"
                        className="zbFsRow"
                        onClick={() => {
                          if (entry.isDir) {
                            setTabs((prev) =>
                              prev.map((t) =>
                                t.id === activeTab.id && t.kind === "files"
                                  ? { ...t, dirPath: entry.path, title: entry.name }
                                  : t,
                              ),
                            );
                          } else {
                            openFileInTab(entry.path, entry.name);
                          }
                        }}
                      >
                        {entry.isDir ? (
                          <Folder size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
                        ) : entry.ext === ".md" || entry.ext === ".txt" ? (
                          <FileText size={14} style={{ color: "var(--ink-muted)", flexShrink: 0 }} />
                        ) : (
                          <FileCode2 size={14} style={{ color: "var(--ink-secondary)", flexShrink: 0 }} />
                        )}
                        <span className="zbFsRowName">{entry.name}</span>
                        <span className="zbMuted" style={{ fontSize: 11, flexShrink: 0 }}>
                          {entry.isDir ? "Folder" : formatBytes(entry.size)}
                        </span>
                      </button>
                    ))}
                  </div>
                </>
              );
            })()}
          </section>
        ) : null}

        {/* 4. OPEN FILE VIEWER / EDITOR TAB */}
        {activeTab?.kind === "file" ? (
          <WorkbenchFileEditor
            filePath={activeTab.filePath}
            doc={fileDocs[activeTab.filePath]}
            readOnly={activePermissionLevel === "sandbox"}
            onReload={(forceReload) => {
              void onReloadFile(activeTab.filePath, forceReload);
            }}
            onSave={(force) => {
              void saveActiveFile(activeTab.filePath, force);
            }}
            onChange={(nextVal) => {
              setFileDocs((prev) => {
                const existing = prev[activeTab.filePath];
                return {
                  ...prev,
                  [activeTab.filePath]: {
                    ...existing,
                    content: nextVal,
                    original: existing?.original ?? "",
                    loading: false,
                    notice: undefined,
                  },
                };
              });
            }}
          />
        ) : null}
    </>
  );
}
