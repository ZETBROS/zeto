import type { Dispatch, SetStateAction } from "react";
import {
  Bot,
  FileDiff,
  FolderGit2,
  GitCommitHorizontal,
  Loader2,
  Minus,
  PanelRightOpen,
  Plus,
  Settings,
  Square,
} from "lucide-react";
import type {
  BackgroundRunItem,
  ChatItem,
  DiffFile,
  GroupieProject,
  PrimarySection,
  RightDeckMode,
} from "../../types";

export function TopBar({
  section,
  leftCollapsed,
  rightCollapsed,
  popupMode,
  title,
  activeChat,
  activeGroupie,
  backgroundRuns,
  onStopBackgroundRun,
  chatZoom,
  setChatZoom,
  activeChangedFiles,
  totalAdd,
  totalDel,
  onExpandLeft,
  onOpenRightPanel,
  onOpenChatSettings,
  onSelectSection,
  onCommitActiveChat,
}: {
  readonly section: PrimarySection;
  readonly leftCollapsed: boolean;
  readonly rightCollapsed: boolean;
  readonly popupMode: boolean;
  readonly title: string;
  readonly activeChat: ChatItem | undefined;
  readonly activeGroupie: GroupieProject | undefined;
  readonly backgroundRuns: readonly BackgroundRunItem[];
  readonly onStopBackgroundRun?: (runId: string) => void;
  readonly statusToast: string | null;
  readonly chatZoom: number;
  readonly setChatZoom: Dispatch<SetStateAction<number>>;
  readonly activeChangedFiles: readonly DiffFile[];
  readonly totalAdd: number;
  readonly totalDel: number;
  readonly onExpandLeft: () => void;
  readonly onOpenRightPanel: (mode?: RightDeckMode) => void;
  readonly onOpenChatSettings?: () => void;
  readonly onSelectSection: (next: PrimarySection) => void;
  readonly onCommitActiveChat: (chatId: string) => void;
}) {
  return (
    <header className="zbTopBar">
      <div className="zbTopBarLeft">
        {leftCollapsed && !popupMode ? (
          <button
            type="button"
            className="zbSpinOButton"
            title="Expand left sidebar"
            aria-label="Expand left sidebar"
            onClick={onExpandLeft}
          >
            <img src="/brand/zetbros-o.png" alt="" className="zbSpinOImg" />
          </button>
        ) : null}

        <h1 className="zbTopBarTitle" style={{ display: "inline-flex", alignItems: "center", gap: 7 }}>
          {section.kind === "chat" &&
          activeChat &&
          (activeChat.isAgentChat || activeChat.id.startsWith("agent-")) ? (
            activeChat.agentEmoji ? (
              <span className="zbAgentEmoji zbAgentEmoji--md" aria-hidden="true">
                {activeChat.agentEmoji}
              </span>
            ) : (
              <Bot size={15} style={{ color: "#a855f7", flexShrink: 0 }} />
            )
          ) : null}
          <span>{title}</span>
        </h1>

        {section.kind === "chat" && activeGroupie ? (
          <button
            type="button"
            className="zbTopBarSubtleLink"
            onClick={() =>
              onSelectSection({ kind: "groupie", groupieId: activeGroupie.id })
            }
            title="Open Groupie settings, instructions & source files"
          >
            <FolderGit2 size={13} />
            <span>{activeGroupie.name}</span>
          </button>
        ) : null}

        {(() => {
          const activeThreadId =
            section.kind === "chat" ? activeChat?.id ?? null : null;
          const liveRuns = activeThreadId
            ? backgroundRuns.filter((r) => r.chatId === activeThreadId && r.status === "running")
            : [];
          if (liveRuns.length === 0) return null;
          return liveRuns.map((run) => (
            <span
              key={run.id}
              className="zbBadge zbBadge--ok"
              style={{ display: "inline-flex", alignItems: "center", gap: 5 }}
              title={`${run.name} (${run.id}) — running in background; agent wakes automatically when finished`}
            >
              <Loader2 size={11} className="zbSpin" />
              <span>{run.name.slice(0, 22)}</span>
              {onStopBackgroundRun ? (
                <button
                  type="button"
                  aria-label={`Stop ${run.name}`}
                  title="Stop background run"
                  onClick={() => onStopBackgroundRun(run.id)}
                  style={{
                    display: "inline-flex",
                    alignItems: "center",
                    background: "transparent",
                    border: "none",
                    color: "inherit",
                    padding: 0,
                    cursor: "pointer",
                  }}
                >
                  <Square size={9} fill="currentColor" />
                </button>
              ) : null}
            </span>
          ));
        })()}
      </div>

      <div className="zbTopBarRight">
        {section.kind === "chat" &&
        activeChat &&
        !(activeChat.isAgentChat || activeChat.id.startsWith("agent-")) &&
        onOpenChatSettings ? (
          <button
            type="button"
            className="zbHeaderBtn zbHeaderBtn--ghost zbHeaderBtn--icon zbChatSettingsBtn"
            aria-label="Chat settings"
            title={`Chat settings · ${(activeChat.maxSubAgents ?? 0) === 0 ? "0 sub-agents" : `${activeChat.maxSubAgents} max sub-agents`} · ${Math.round((activeChat.compactSizeTokens ?? 450_000) / 1000)}k compact · ${activeChat.agentCharacter ?? "balanced"}`}
            onClick={onOpenChatSettings}
          >
            <Settings size={15} />
            {(activeChat.maxSubAgents ?? 0) > 0 ? (
              <span className="zbChatSettingsDot">{activeChat.maxSubAgents}</span>
            ) : null}
          </button>
        ) : null}

        {section.kind === "chat" ? (
          <div className="zbZoomControls" role="group" aria-label="Chat text zoom">
            <button
              type="button"
              className="zbZoomBtn"
              aria-label="Zoom out chat"
              title="Zoom out chat"
              disabled={chatZoom <= 80}
              onClick={() => setChatZoom((z) => Math.max(80, z - 10))}
            >
              <Minus size={13} />
            </button>
            <button
              type="button"
              className="zbZoomBtn"
              aria-label="Zoom in chat"
              title="Zoom in chat"
              disabled={chatZoom >= 150}
              onClick={() => setChatZoom((z) => Math.min(150, z + 10))}
            >
              <Plus size={13} />
            </button>
          </div>
        ) : null}

        {section.kind === "chat" && activeChat && activeChangedFiles.length > 0 ? (
          <>
            {activeChangedFiles.some((f) => f.source !== "tracked") ? (
              <button
                type="button"
                className="zbHeaderBtn"
                onClick={() => onCommitActiveChat(activeChat.id)}
                title={`Commit ${activeChangedFiles.length} changed file(s) to ${activeChat.gitBranch}`}
              >
                <GitCommitHorizontal size={13} /> Commit
              </button>
            ) : null}
            <button
              type="button"
              className="zbHeaderBtn"
              onClick={() => onOpenRightPanel("diff")}
              title="Review changed files in Changes tab"
            >
              <FileDiff size={13} />
              <span className="zbDiffAdd">+{totalAdd}</span>
              <span className="zbDiffDel">-{totalDel}</span>
            </button>
          </>
        ) : null}

        {rightCollapsed && (section.kind === "chat" || section.kind === "assistant") ? (
          <button
            type="button"
            className="zbHeaderBtn zbHeaderBtn--ghost zbHeaderBtn--icon"
            title="Expand right workbench"
            aria-label="Expand right panel"
            onClick={() => onOpenRightPanel()}
          >
            <PanelRightOpen size={15} />
          </button>
        ) : null}
      </div>
    </header>
  );
}
