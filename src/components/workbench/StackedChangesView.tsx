import { useEffect, useRef, useState } from "react";
import {
  ArrowUp,
  Check,
  FileDiff,
  Loader2,
  RefreshCw,
  RotateCcw,
} from "lucide-react";
import type { DiffFile, GitStatusResponse } from "../../types";
import { api } from "../../lib/api";
import { formatUserError } from "../../lib/formatError";
import { DiffCodeViewer } from "./DiffCodeViewer";
import { WorkbenchVaultHistory } from "./WorkbenchVaultHistory";

function extOf(filePath: string): string {
  const name = filePath.split(/[\\/]/).pop() || filePath;
  const idx = name.lastIndexOf(".");
  if (idx === -1 || idx === name.length - 1) return "file";
  return name.slice(idx + 1).toLowerCase().slice(0, 4);
}

function shortNameOf(filePath: string): string {
  return filePath.split(/[\\/]/).filter(Boolean).pop() || filePath;
}

export function StackedChangesView({
  workspacePath,
  isGitRepo,
  gitStatus,
  gitLoading,
  changedFiles,
  totalAdd,
  totalDel,
  selectedDiffId,
  vaultPane,
  setVaultPane,
  setSelectedDiffId,
  onToggleStageFile,
  onRefreshGit,
  onSendDiffComment,
  formatFullPath,
}: {
  readonly workspacePath: string;
  readonly isGitRepo: boolean;
  readonly gitStatus: GitStatusResponse | null;
  readonly gitLoading: boolean;
  readonly changedFiles: readonly DiffFile[];
  readonly totalAdd: number;
  readonly totalDel: number;
  readonly selectedDiffId: string | null;
  readonly vaultPane: "files" | "history";
  readonly setVaultPane: (pane: "files" | "history") => void;
  readonly setSelectedDiffId: (id: string) => void;
  readonly onToggleStageFile: (fileId: string, filePath: string, nextStaged: boolean) => void;
  readonly onRefreshGit: () => void;
  readonly onSendDiffComment: (filePath: string, comment: string) => void;
  readonly formatFullPath: (ws: string, p: string) => string;
}) {
  const [revertingFile, setRevertingFile] = useState<string | null>(null);
  const [revertErr, setRevertErr] = useState<string | null>(null);
  const [diffComment, setDiffComment] = useState("");
  const cardRefs = useRef<Record<string, HTMLElement | null>>({});

  useEffect(() => {
    if (!selectedDiffId) return;
    const el = cardRefs.current[selectedDiffId];
    if (el) {
      el.scrollIntoView({ behavior: "smooth", block: "nearest" });
    }
  }, [selectedDiffId]);

  const activeFile =
    changedFiles.find((f) => f.id === selectedDiffId) ?? changedFiles[0] ?? null;

  return (
    <div style={{ display: "flex", flexDirection: "column", flex: 1, minHeight: 0 }}>
      <div className="zbChangesSummaryBar">
        <div style={{ display: "inline-flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
          <span className="zbChangesSummaryPill">
            <span>
              {changedFiles.length} {changedFiles.length === 1 ? "file" : "files"}
            </span>
            <span className="zbChatDiffTiny">
              <span className="zbDiffAdd">+{totalAdd}</span>
              <span className="zbDiffDel">-{totalDel}</span>
            </span>
          </span>
          {!isGitRepo ? (
            <div className="zbVaultPaneToggle" role="tablist" aria-label="Changes view">
              <button
                type="button"
                role="tab"
                aria-selected={vaultPane === "files"}
                className={`zbVaultPaneTab${vaultPane === "files" ? " zbVaultPaneTab--active" : ""}`}
                onClick={() => setVaultPane("files")}
              >
                Changes
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={vaultPane === "history"}
                className={`zbVaultPaneTab${vaultPane === "history" ? " zbVaultPaneTab--active" : ""}`}
                onClick={() => setVaultPane("history")}
              >
                History{gitStatus?.vaultStats?.checkpoints ? ` (${gitStatus.vaultStats.checkpoints})` : ""}
              </button>
            </div>
          ) : null}
        </div>
        <button
          type="button"
          className="zbMiniIconBtn"
          title="Refresh changes"
          onClick={onRefreshGit}
        >
          <RefreshCw size={13} className={gitLoading ? "zbSpinIcon" : undefined} />
        </button>
      </div>

      {revertErr ? (
        <div
          style={{
            padding: "6px 12px",
            fontSize: 11.5,
            color: "var(--err, #ef4444)",
            borderBottom: "1px solid var(--border)",
          }}
        >
          {revertErr}
        </div>
      ) : null}

      {!isGitRepo && vaultPane === "history" ? (
        <div style={{ flex: 1, minHeight: 0, overflowY: "auto", padding: 10 }}>
          <WorkbenchVaultHistory
            key={workspacePath}
            workspacePath={workspacePath}
            vaultStats={gitStatus?.vaultStats}
            onRestored={onRefreshGit}
          />
        </div>
      ) : changedFiles.length === 0 ? (
        <div className="zbEmptyCenter">
          <FileDiff size={22} style={{ color: "var(--ink-muted)", marginBottom: 6 }} />
          <span className="zbMuted" style={{ fontSize: 12 }}>
            No file diffs to show.
          </span>
        </div>
      ) : (
        <div className="zbDiffStackScroll">
          {changedFiles.map((file) => {
            const ext = extOf(file.path);
            const name = shortNameOf(file.path);
            const fullPath = formatFullPath(workspacePath, file.path);
            const isActive = activeFile?.id === file.id;
            return (
              <article
                key={file.id}
                ref={(el) => {
                  cardRefs.current[file.id] = el;
                }}
                className={`zbDiffFileCard${isActive ? " zbDiffFileCard--active" : ""}`}
              >
                <header
                  className="zbDiffFileCardHead"
                  onClick={() => setSelectedDiffId(file.id)}
                >
                  <div className="zbDiffFileCardHeadLeft" title={fullPath}>
                    <span className={`zbDiffExtBadge zbDiffExtBadge--${ext}`}>{ext}</span>
                    <span className="zbDiffFileCardName">{name}</span>
                  </div>
                  <div style={{ display: "inline-flex", alignItems: "center", gap: 8, flexShrink: 0 }}>
                    <span className="zbChatDiffTiny">
                      <span className="zbDiffAdd">+{file.added}</span>
                      <span className="zbDiffDel">-{file.removed}</span>
                    </span>
                    {isGitRepo ? (
                      <button
                        type="button"
                        className="zbBtn"
                        style={{ padding: "2px 8px", fontSize: 11, gap: 4 }}
                        onClick={(e) => {
                          e.stopPropagation();
                          onToggleStageFile(file.id, file.path, !file.staged);
                        }}
                      >
                        {file.staged ? <Check size={10} /> : null}
                        <span>{file.staged ? "Staged" : "Stage"}</span>
                      </button>
                    ) : (
                      <button
                        type="button"
                        className="zbBtn"
                        style={{ padding: "2px 8px", fontSize: 11, gap: 4 }}
                        disabled={revertingFile === file.path}
                        title="Revert this file to its baseline (saves a safety backup first)"
                        onClick={(e) => {
                          e.stopPropagation();
                          setRevertErr(null);
                          setRevertingFile(file.path);
                          void api.vault
                            .restoreFile(workspacePath, file.path)
                            .then(() => onRefreshGit())
                            .catch((err) => setRevertErr(formatUserError(err, "Revert failed.")))
                            .finally(() => setRevertingFile(null));
                        }}
                      >
                        {revertingFile === file.path ? (
                          <Loader2 size={10} className="zbSpinIcon" />
                        ) : (
                          <RotateCcw size={10} />
                        )}
                        <span>Revert</span>
                      </button>
                    )}
                  </div>
                </header>
                <DiffCodeViewer file={file} />
              </article>
            );
          })}
        </div>
      )}

      {activeFile && (isGitRepo || vaultPane === "files") ? (
        <form
          className="zbDiffCommentBar"
          onSubmit={(e) => {
            e.preventDefault();
            if (!diffComment.trim()) return;
            onSendDiffComment(activeFile.path, diffComment.trim());
            setDiffComment("");
          }}
        >
          <input
            className="zbUrlInput"
            style={{ fontFamily: "var(--font-body)" }}
            placeholder={`Comment on ${shortNameOf(activeFile.path)}…`}
            value={diffComment}
            onChange={(e) => setDiffComment(e.target.value)}
          />
          <button
            type="submit"
            className="zbSendCircle"
            style={{ width: 26, height: 26 }}
            disabled={!diffComment.trim()}
            aria-label="Send diff comment"
          >
            <ArrowUp size={13} />
          </button>
        </form>
      ) : null}
    </div>
  );
}
