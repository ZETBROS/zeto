import { Fragment, type Dispatch, type ReactNode, type SetStateAction } from "react";
import { ChevronDown, ChevronRight, Loader2 } from "lucide-react";
import type { CanvasArtifact, ChatMessage, RightDeckMode } from "../../types";
import { ChatContentRenderer } from "../ChatContentRenderer";
import { formatSecs } from "./helpers";
import { renderLiveActivityIcon } from "./icons";
import { buildTimelineBlocks, WorkingTimeline } from "./WorkingTimeline";
import type { TurnSegment } from "./workGroups";

interface PanelHandlers {
  readonly onOpenCanvas: (artifact: CanvasArtifact) => void;
  readonly onOpenFile?: (filePath: string, mode?: "file" | "diff") => void;
  readonly onOpenCommand?: (command?: string, cwd?: string, running?: boolean, output?: string) => void;
  readonly onOpenSubAgent?: (
    subAgentId: string,
    name: string,
    agentChatId?: string | null,
  ) => void;
  readonly onOpenRightPanel: (mode?: RightDeckMode) => void;
}

/**
 * The body of one assistant turn: collapsible work rows alternating with what the
 * model said. `subAgentRow` sits under the first work row.
 */
export function TurnSegments({
  msg,
  turnKey,
  segments,
  subAgentRow,
  expandedTraces,
  setExpandedTraces,
  ...handlers
}: {
  readonly msg: ChatMessage;
  readonly turnKey: string;
  readonly segments: readonly TurnSegment[];
  readonly subAgentRow: ReactNode;
  readonly expandedTraces: Readonly<Record<string, boolean>>;
  readonly setExpandedTraces: Dispatch<SetStateAction<Readonly<Record<string, boolean>>>>;
} & PanelHandlers) {
  const firstWork = segments.findIndex((s) => s.kind === "work");
  const chipsBefore = firstWork >= 0 ? firstWork + 1 : segments.length - 1;

  // One flat keyed list, so a streaming reply keeps its element when it becomes a note.
  const rows: ReactNode[] = segments.map((seg) => {
    if (seg.kind === "say") {
      return (
        <ChatContentRenderer
          key={seg.key}
          text={seg.text}
          btwEntries={seg.final ? msg.btwEntries : undefined}
          pendingBtw={seg.final ? msg.pendingBtw : undefined}
          onOpenCanvas={handlers.onOpenCanvas}
          onOpenFile={handlers.onOpenFile}
        />
      );
    }
    const key = `${turnKey}:${seg.key}`;
    const open = expandedTraces[key] ?? seg.live;
    const time = seg.durationMs === null ? "" : formatSecs(seg.durationMs);
    const blocks = buildTimelineBlocks(seg.steps, key);
    const hasContent = blocks.length > 0 || (seg.live && Boolean(msg.activeActivity?.label));
    return (
      <div key={seg.key} className="zbThinkBox">
        <button
          type="button"
          className="zbThinkToggle"
          aria-expanded={open}
          onClick={() =>
            setExpandedTraces((prev) => ({ ...prev, [key]: !(prev[key] ?? seg.live) }))
          }
        >
          {open ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
          <span>{seg.live ? "Working…" : time ? `Worked for ${time}` : "Worked"}</span>
          {seg.live && time ? <span className="zbLiveMetric">{time}</span> : null}
        </button>
        {open && hasContent ? (
          <WorkingTimeline
            blocks={blocks}
            isStreamingMsg={seg.live}
            activeActivity={seg.live ? msg.activeActivity : null}
            expandedTraces={expandedTraces}
            setExpandedTraces={setExpandedTraces}
            {...handlers}
          />
        ) : null}
      </div>
    );
  });
  if (subAgentRow) rows.splice(chipsBefore, 0, <Fragment key="sub-agents">{subAgentRow}</Fragment>);
  return rows;
}

/** The running command or tool, shown while no live work row is open. */
export function LiveActivityBar({
  activity: act,
  onOpenFile,
  onOpenCommand,
  onOpenRightPanel,
}: {
  readonly activity: NonNullable<ChatMessage["activeActivity"]>;
} & Pick<PanelHandlers, "onOpenFile" | "onOpenCommand" | "onOpenRightPanel">) {
  const actKind = act.kind;
  const inner = (
    <>
      <Loader2 size={13} className="zbSpin" style={{ color: "var(--accent)", flexShrink: 0 }} />
      {renderLiveActivityIcon(actKind)}
      <span className="zbLiveActivityText">{act.label}</span>
    </>
  );
  if (actKind !== "command" && actKind !== "edit" && actKind !== "browser") {
    return <div className="zbLiveActivityBar">{inner}</div>;
  }
  const title =
    actKind === "command"
      ? "Click to view running command in right panel"
      : actKind === "edit"
        ? act.file
          ? `Click to open ${act.file} in right panel`
          : "Click to open changes in right panel"
        : "Click to open browser in right panel";
  return (
    <button
      type="button"
      className="zbLiveActivityBar zbLiveActivityBar--clickable"
      title={title}
      onClick={() => {
        if (actKind === "command") {
          if (onOpenCommand) {
            onOpenCommand(act.command, act.cwd, true);
          } else {
            onOpenRightPanel("powershell");
          }
        } else if (actKind === "edit") {
          if (act.file && onOpenFile) {
            onOpenFile(act.file);
          } else {
            onOpenRightPanel("diff");
          }
        } else {
          onOpenRightPanel("browser");
        }
      }}
    >
      {inner}
    </button>
  );
}
