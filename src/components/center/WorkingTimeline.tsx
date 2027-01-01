import type { Dispatch, SetStateAction } from "react";
import {
  Brain,
  ChevronDown,
  ChevronRight,
  Loader2,
  Wrench,
} from "lucide-react";
import type { CanvasArtifact, RightDeckMode, StepTrace } from "../../types";
import { ChatContentRenderer, renderInlineSpans } from "../ChatContentRenderer";
import { renderLiveActivityIcon, renderStepIcon } from "./icons";

export type TimelineBlock =
  | { readonly type: "thought"; readonly key: string; readonly step: StepTrace }
  | { readonly type: "note"; readonly key: string; readonly step: StepTrace }
  | { readonly type: "tools"; readonly key: string; readonly tools: readonly StepTrace[] };

function shortRunningComment(label: string, kind?: string): string {
  const lower = label.trim().toLowerCase();
  if (kind === "command" || lower.startsWith("running a command") || lower.startsWith("ran ")) {
    return "Running a command…";
  }
  if (kind === "browser" || lower.startsWith("surfing the web") || lower.startsWith("searching the web")) {
    return "Surfing the web…";
  }
  if (lower.startsWith("reading ")) return "Reading…";
  if (lower.startsWith("writing ") || lower.startsWith("created ") || lower.startsWith("wrote ")) {
    return "Writing…";
  }
  if (lower.startsWith("editing ") || lower.startsWith("edited ") || lower.startsWith("applied atomic patch")) {
    return "Editing…";
  }
  if (lower.startsWith("deleting ") || lower.startsWith("deleted ")) return "Deleting…";
  if (lower.startsWith("searching for ") || lower.startsWith("grep")) return "Searching…";
  if (lower.startsWith("listing files") || lower.startsWith("listed files") || lower.startsWith("finding files")) {
    return "Listing files…";
  }
  return label.trim() || "Working…";
}

function inferRunningFromStep(step?: StepTrace): { readonly label: string; readonly kind?: string } {
  if (!step) return { label: "Working…" };
  const label = shortRunningComment(step.label, step.kind);
  return { label, kind: step.kind };
}

/** `keyPrefix` names the work row; thought keys are positions because their ids differ once saved. */
export function buildTimelineBlocks(
  allSteps: readonly StepTrace[],
  keyPrefix: string,
): TimelineBlock[] {
  const blocks: TimelineBlock[] = [];
  let thoughts = 0;
  for (let i = 0; i < allSteps.length; i += 1) {
    const s = allSteps[i];
    if (s.kind === "thought") {
      blocks.push({ type: "thought", key: `t:${keyPrefix}:${thoughts}`, step: s });
      thoughts += 1;
    } else if (s.kind === "header") {
      blocks.push({ type: "note", key: `n:${keyPrefix}:${s.id}`, step: s });
    } else {
      const prev = blocks[blocks.length - 1];
      if (prev && prev.type === "tools") {
        (prev.tools as StepTrace[]).push(s);
      } else {
        blocks.push({ type: "tools", key: `g:${keyPrefix}:${s.id}`, tools: [s] });
      }
    }
  }
  return blocks;
}

export function WorkingTimeline({
  blocks,
  isStreamingMsg,
  activeActivity,
  expandedTraces,
  setExpandedTraces,
  onOpenCanvas,
  onOpenFile,
  onOpenCommand,
  onOpenSubAgent,
  onOpenRightPanel,
}: {
  readonly blocks: readonly TimelineBlock[];
  readonly isStreamingMsg: boolean;
  readonly activeActivity?: {
    readonly kind?: string;
    readonly label: string;
    readonly command?: string;
    readonly cwd?: string;
    readonly file?: string;
  } | null;
  readonly expandedTraces: Readonly<Record<string, boolean>>;
  readonly setExpandedTraces: Dispatch<SetStateAction<Readonly<Record<string, boolean>>>>;
  readonly onOpenCanvas: (artifact: CanvasArtifact) => void;
  readonly onOpenFile?: (filePath: string, mode?: "file" | "diff") => void;
  readonly onOpenCommand?: (command?: string, cwd?: string, running?: boolean, output?: string) => void;
  readonly onOpenSubAgent?: (
    subAgentId: string,
    name: string,
    agentChatId?: string | null,
  ) => void;
  readonly onOpenRightPanel: (mode?: RightDeckMode) => void;
}) {
  const renderStepRows = (list: readonly StepTrace[]) => (
    <div className="zbTraceList">
      {list.map((step) => (
        <div key={step.id} className="zbTraceItem">
          <div className="zbTraceItemRow">
            {renderStepIcon(step)}
            {step.kind === "edit" && step.file ? (
              <span style={{ display: "inline-flex", alignItems: "center", gap: 4, minWidth: 0 }}>
                <button
                  type="button"
                  className="zbTraceFileBtn"
                  title={`Open ${step.file} in right panel`}
                  onClick={() =>
                    onOpenFile ? onOpenFile(step.file!, "file") : onOpenRightPanel("files")
                  }
                >
                  <strong>{step.label}</strong>
                </button>
                {step.added !== undefined ? (
                  <button
                    type="button"
                    className="zbDiffStatBtn zbDiffStatBtn--inline"
                    title={`View diff for ${step.file}`}
                    aria-label={`View diff for ${step.label} (+${step.added} -${step.removed ?? 0})`}
                    onClick={() =>
                      onOpenFile ? onOpenFile(step.file!, "diff") : onOpenRightPanel("diff")
                    }
                  >
                    <span className="zbDiffAdd">+{step.added}</span>
                    <span className="zbDiffDel">-{step.removed ?? 0}</span>
                  </button>
                ) : null}
              </span>
            ) : step.kind === "command" ? (
              <button
                type="button"
                className="zbTraceFileBtn"
                title="Open command output in right panel"
                onClick={() =>
                  onOpenCommand
                    ? onOpenCommand(step.command, undefined, false, step.detail)
                    : onOpenRightPanel("powershell")
                }
              >
                <strong>{step.label}</strong>
              </button>
            ) : step.subAgentId && onOpenSubAgent ? (
              <button
                type="button"
                className="zbTraceFileBtn"
                title={
                  step.subAgentChatId
                    ? `Open ${step.subAgentName || "agent"} chat`
                    : `Open ${step.subAgentName || "sub-agent"} chat in right panel`
                }
                onClick={() =>
                  onOpenSubAgent(
                    step.subAgentId!,
                    step.subAgentName || "Sub-agent",
                    step.subAgentChatId,
                  )
                }
              >
                <strong>{step.label}</strong>
              </button>
            ) : (
              <strong>{step.label}</strong>
            )}
            {step.duration ? (
              <span className="zbMuted" style={{ fontSize: 11 }}>
                {step.duration}
              </span>
            ) : null}
          </div>
          {step.detail ? <div className="zbTraceDetail">{step.detail}</div> : null}
        </div>
      ))}
    </div>
  );

  const lastIdx = blocks.length - 1;
  const lastIsTools = lastIdx >= 0 && blocks[lastIdx].type === "tools";
  const showRunningToolPill = isStreamingMsg && Boolean(activeActivity?.label);

  const renderRunningToolHeader = (shortOnly = false) => {
    if (!activeActivity?.label) return null;
    const actKind = activeActivity.kind;
    const displayLabel = shortOnly
      ? shortRunningComment(activeActivity.label, actKind)
      : activeActivity.label;
    const isClickable =
      actKind === "command" || actKind === "edit" || actKind === "browser";
    const inner = (
      <>
        <Loader2 size={12.5} className="zbSpin" style={{ color: "var(--accent)", flexShrink: 0 }} />
        {renderLiveActivityIcon(actKind)}
        <span className="zbTraceRunningName">{displayLabel}</span>
      </>
    );
    if (!isClickable) {
      return <div className="zbTraceToggle zbTraceToggle--running">{inner}</div>;
    }
    const title =
      actKind === "command"
        ? "Click to view running command in right panel"
        : actKind === "edit"
          ? activeActivity.file
            ? `Click to open ${activeActivity.file} in right panel`
            : "Click to open changes in right panel"
          : "Click to open browser in right panel";
    return (
      <button
        type="button"
        className="zbTraceToggle zbTraceToggle--running"
        title={title}
        onClick={() => {
          if (actKind === "command") {
            if (onOpenCommand) {
              onOpenCommand(activeActivity.command, activeActivity.cwd, true);
            } else {
              onOpenRightPanel("powershell");
            }
          } else if (actKind === "edit") {
            if (activeActivity.file && onOpenFile) {
              onOpenFile(activeActivity.file);
            } else {
              onOpenRightPanel("diff");
            }
          } else if (actKind === "browser") {
            onOpenRightPanel("browser");
          }
        }}
      >
        {inner}
      </button>
    );
  };

  return (
    <div className="zbProgressStream">
      {blocks.map((blk, idx) => {
        if (blk.type === "thought") {
          const isOpen = expandedTraces[blk.key] ?? false;
          const isLiveThought = isStreamingMsg && idx === lastIdx && !showRunningToolPill;
          const label = isLiveThought ? "Thinking…" : "Thoughts";
          return (
            <div key={blk.key} className="zbInlineThoughtBox">
              <button
                type="button"
                className="zbInlineThoughtToggle"
                aria-expanded={isOpen}
                onClick={() =>
                  setExpandedTraces((prev) => ({
                    ...prev,
                    [blk.key]: !(prev[blk.key] ?? false),
                  }))
                }
              >
                {isOpen ? <ChevronDown size={12.5} /> : <ChevronRight size={12.5} />}
                <Brain size={12} style={{ color: isLiveThought ? "var(--accent)" : "var(--ink-muted)", flexShrink: 0 }} />
                <span>{label}</span>
              </button>
              {isOpen && blk.step.detail ? (
                <div className="zbInlineThoughtBody">
                  {renderInlineSpans(blk.step.detail, onOpenFile)}
                </div>
              ) : null}
            </div>
          );
        }

        if (blk.type === "note") {
          const noteText = blk.step.detail
            ? `${blk.step.label} — ${blk.step.detail}`
            : blk.step.label;
          return (
            <div key={blk.key} className="zbProgressNote">
              <ChatContentRenderer
                text={noteText}
                onOpenCanvas={onOpenCanvas}
                onOpenFile={onOpenFile}
              />
            </div>
          );
        }

        const isOpen = expandedTraces[blk.key] ?? false;
        const isActiveBlock = isStreamingMsg && idx === lastIdx;
        if (isActiveBlock) {
          const fallback = inferRunningFromStep(blk.tools[blk.tools.length - 1]);
          const liveLabel = showRunningToolPill && activeActivity?.label
            ? shortRunningComment(activeActivity.label, activeActivity.kind)
            : fallback.label;
          const liveKind = showRunningToolPill && activeActivity?.kind
            ? activeActivity.kind
            : fallback.kind;
          return (
            <div key={blk.key} className="zbProgressTools">
              <button
                type="button"
                className="zbTraceToggle zbTraceToggle--running"
                aria-expanded={isOpen}
                onClick={() =>
                  setExpandedTraces((prev) => ({
                    ...prev,
                    [blk.key]: !(prev[blk.key] ?? false),
                  }))
                }
              >
                {isOpen ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                <Loader2 size={12.5} className="zbSpin" style={{ color: "var(--accent)", flexShrink: 0 }} />
                {renderLiveActivityIcon(liveKind)}
                <span className="zbTraceRunningName">{liveLabel}</span>
              </button>
              {isOpen ? (
                <>
                  {renderStepRows(blk.tools)}
                  {showRunningToolPill ? renderRunningToolHeader(false) : null}
                </>
              ) : null}
            </div>
          );
        }
        return (
          <div key={blk.key} className="zbProgressTools">
            <button
              type="button"
              className="zbTraceToggle"
              aria-expanded={isOpen}
              onClick={() =>
                setExpandedTraces((prev) => ({
                  ...prev,
                  [blk.key]: !(prev[blk.key] ?? false),
                }))
              }
            >
              {isOpen ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
              <Wrench size={12} style={{ color: "var(--accent)", flexShrink: 0 }} />
              <span>
                {blk.tools.length} {blk.tools.length === 1 ? "tool call" : "tool calls"}
              </span>
            </button>
            {isOpen ? renderStepRows(blk.tools) : null}
          </div>
        );
      })}

      {showRunningToolPill && !lastIsTools ? (
        <div className="zbProgressTools">{renderRunningToolHeader(true)}</div>
      ) : null}
    </div>
  );
}
