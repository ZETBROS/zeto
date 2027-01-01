import {
  Bot,
  CalendarClock,
  CheckCircle2,
  FileCode2,
  FileDiff,
  FileText,
  Folder,
  Globe,
  ListChecks,
  Maximize2,
  Minimize2,
  PanelRightClose,
  Plus,
  Target,
  Terminal,
  X,
} from "lucide-react";
import type { RightDeckMode, SubAgentRecord } from "../../types";
import type { WorkbenchTab } from "./useBrowserTabController";

export function WorkbenchTabBar({
  tabs,
  activeTab,
  changedFilesCount,
  subAgents,
  maximized,
  onSelectTab,
  onCloseTab,
  onOpenBlankNewTab,
  onToggleMaximize,
  onCollapseRight,
  onSelectPsTab,
  onChangeDeckMode,
}: {
  readonly tabs: readonly WorkbenchTab[];
  readonly activeTab: WorkbenchTab | undefined;
  readonly changedFilesCount: number;
  readonly subAgents: readonly SubAgentRecord[];
  readonly maximized: boolean;
  readonly onSelectTab: (tabId: string) => void;
  readonly onCloseTab: (tab: WorkbenchTab) => void;
  readonly onOpenBlankNewTab: () => void;
  readonly onToggleMaximize?: () => void;
  readonly onCollapseRight: () => void;
  readonly onSelectPsTab: (psTabId: string) => void;
  readonly onChangeDeckMode: (next: RightDeckMode) => void;
}) {
  return (
    <header className="zbTabBar">
      <div className="zbTabStrip" role="tablist" aria-label="Workbench tabs">
        {tabs.map((tab) => {
          const isActive = activeTab?.id === tab.id;
          return (
            <div
              key={tab.id}
              role="tab"
              aria-selected={isActive}
              title={tab.title}
              className={`zbTabItem${isActive ? " zbTabItem--active" : ""}`}
              onClick={() => {
                onSelectTab(tab.id);
                if (tab.kind === "powershell") {
                  onSelectPsTab(tab.psTabId);
                  onChangeDeckMode("powershell");
                } else if (tab.kind === "diff") {
                  onChangeDeckMode("diff");
                } else if (tab.kind === "browser") {
                  onChangeDeckMode("browser");
                } else if (tab.kind === "files") {
                  onChangeDeckMode("files");
                } else if (tab.kind === "canvas") {
                  onChangeDeckMode("canvas");
                } else if (tab.kind === "subagent") {
                  onChangeDeckMode("subagent");
                } else if (tab.kind === "work") {
                  onChangeDeckMode("work");
                }
              }}
            >
              {tab.kind === "newtab" ? (
                <Plus size={13} className="zbTabIcon" />
              ) : tab.kind === "powershell" ? (
                <Terminal size={13} className="zbTabIcon" />
              ) : tab.kind === "diff" ? (
                <FileDiff size={13} className="zbTabIcon" />
              ) : tab.kind === "browser" ? (
                <Globe size={13} className="zbTabIcon" />
              ) : tab.kind === "files" ? (
                <Folder size={13} className="zbTabIcon" />
              ) : tab.kind === "canvas" ? (
                <FileText size={13} className="zbTabIcon" />
              ) : tab.kind === "work" ? (
                tab.itemKind === "goal" ? (
                  <Target size={13} className="zbTabIcon" style={{ color: "var(--accent)" }} />
                ) : tab.itemKind === "plan" ? (
                  <ListChecks size={13} className="zbTabIcon" style={{ color: "#a855f7" }} />
                ) : tab.itemKind === "schedule" ? (
                  <CalendarClock size={13} className="zbTabIcon" style={{ color: "var(--orange, #f97316)" }} />
                ) : (
                  <CheckCircle2 size={13} className="zbTabIcon" style={{ color: "var(--ok)" }} />
                )
              ) : tab.kind === "subagent" ? (() => {
                const tabEmoji = subAgents.find((s) => s.id === tab.subAgentId)?.emoji;
                return tabEmoji ? (
                  <span className="zbAgentEmoji zbAgentEmoji--sm zbTabIcon" aria-hidden="true">
                    {tabEmoji}
                  </span>
                ) : (
                  <Bot size={13} className="zbTabIcon" style={{ color: "#a855f7" }} />
                );
              })() : (
                <FileCode2 size={13} className="zbTabIcon" />
              )}
              <span className="zbTabLabel">{tab.title}</span>
              {tab.kind === "diff" && changedFilesCount > 0 ? (
                <span className="zbTabBadge">{changedFilesCount}</span>
              ) : null}
              <button
                type="button"
                className="zbTabClose"
                aria-label={`Close ${tab.title}`}
                title={`Close ${tab.title}`}
                onClick={(e) => {
                  e.stopPropagation();
                  onCloseTab(tab);
                }}
              >
                <X size={11} />
              </button>
            </div>
          );
        })}
      </div>

      <div style={{ display: "flex", alignItems: "center", gap: 4, flexShrink: 0 }}>
        <button
          type="button"
          className="zbTabNewBtn"
          aria-label="Open new workbench tab"
          title="New tab"
          onClick={onOpenBlankNewTab}
        >
          <Plus size={14} />
        </button>

        {onToggleMaximize ? (
          <button
            type="button"
            className="zbHeaderBtn zbHeaderBtn--ghost zbHeaderBtn--icon"
            title={maximized ? "Restore panel size" : "Maximize right panel"}
            aria-label={maximized ? "Restore panel size" : "Maximize right panel"}
            onClick={onToggleMaximize}
          >
            {maximized ? <Minimize2 size={14} /> : <Maximize2 size={14} />}
          </button>
        ) : null}

        <button
          type="button"
          className="zbHeaderBtn zbHeaderBtn--ghost zbHeaderBtn--icon"
          title="Collapse right workbench"
          aria-label="Collapse right panel"
          onClick={onCollapseRight}
        >
          <PanelRightClose size={15} />
        </button>
      </div>
    </header>
  );
}
