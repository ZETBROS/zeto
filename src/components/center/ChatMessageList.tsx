import type { Dispatch, MutableRefObject, RefObject, SetStateAction } from "react";
import {
  ArrowRight,
  Check,
  ChevronRight,
  Copy,
  FileDiff,
  GitFork,
  Loader2,
  Volume2,
  Square,
} from "lucide-react";
import type {
  CanvasArtifact,
  ChatItem,
  DiffFile,
  RightDeckMode,
  StepTrace,
  UserQuestionAnswer,
} from "../../types";
import { stripInternalMarkers } from "../ChatContentRenderer";
import { UserQuestionCard } from "../UserQuestionCard";
import { EditedFilesCard } from "./EditedFilesCard";
import { ErrorMessageBox, TimerAlertMessage } from "./MessageNoticeBoxes";
import { SubAgentChipRow } from "./SubAgentChipRow";
import { UserMessageItem } from "./UserMessageItem";
import { LiveActivityBar, TurnSegments } from "./TurnSegments";
import { splitTurn, turnKey } from "./workGroups";

export function ChatMessageList({
  activeChat,
  chatScrollRef,
  chatStickToBottomRef,
  sendingChatId,
  streamNowMs,
  activeChangedFiles,
  totalAdd,
  totalDel,
  editingMsgId,
  editingMsgDraft,
  setEditingMsgId,
  setEditingMsgDraft,
  expandedUserMsgs,
  setExpandedUserMsgs,
  expandedTraces,
  setExpandedTraces,
  copiedMsgId,
  speakingMsgId,
  onCopyMessage,
  onToggleSpeak,
  onEditMessage,
  onForkAtMessage,
  onDecideApproval,
  onAnswerQuestion,
  onOpenCanvas,
  onOpenFile,
  onOpenCommand,
  onOpenSubAgent,
  onOpenRightPanel,
}: {
  readonly activeChat: ChatItem;
  readonly chatScrollRef: RefObject<HTMLDivElement | null>;
  readonly chatStickToBottomRef: MutableRefObject<boolean>;
  readonly sendingChatId: string | null;
  readonly streamNowMs: number;
  readonly activeChangedFiles: readonly DiffFile[];
  readonly totalAdd: number;
  readonly totalDel: number;
  readonly editingMsgId: string | null;
  readonly editingMsgDraft: string;
  readonly setEditingMsgId: Dispatch<SetStateAction<string | null>>;
  readonly setEditingMsgDraft: Dispatch<SetStateAction<string>>;
  readonly expandedUserMsgs: Readonly<Record<string, boolean>>;
  readonly setExpandedUserMsgs: Dispatch<SetStateAction<Readonly<Record<string, boolean>>>>;
  readonly expandedTraces: Readonly<Record<string, boolean>>;
  readonly setExpandedTraces: Dispatch<SetStateAction<Readonly<Record<string, boolean>>>>;
  readonly copiedMsgId: string | null;
  readonly speakingMsgId: string | null;
  readonly onCopyMessage: (msgId: string, text: string) => void;
  readonly onToggleSpeak: (msgId: string, rawText: string) => void;
  readonly onEditMessage: (chatId: string, messageId: string, nextText: string) => void;
  readonly onForkAtMessage: (
    source: "chat" | "assistant",
    chatId: string,
    messageId: string,
  ) => void;
  readonly onDecideApproval: (
    chatId: string,
    messageId: string,
    decision: "approved" | "denied",
  ) => void;
  readonly onAnswerQuestion: (
    chatId: string,
    questionId: string,
    payload: { readonly answers?: readonly UserQuestionAnswer[]; readonly skipped?: boolean },
  ) => Promise<void> | void;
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
  return (
    <div
      className="zbMiddleBody"
      ref={chatScrollRef}
      onScroll={(e) => {
        const el = e.currentTarget;
        chatStickToBottomRef.current = el.scrollHeight - el.scrollTop - el.clientHeight < 96;
      }}
    >
      <div className="zbThreadStream">
        {activeChat.messages.map((msg, msgIndex) =>
          msg.kind === "context_cleared" ? (
            <div
              key={msg.id}
              className="zbCtxClearedDivider"
              role="separator"
              aria-label="Context cleared"
              title={msg.timestamp ? `Context cleared · ${msg.timestamp}` : "Context cleared"}
            >
              <span>Context cleared</span>
            </div>
          ) : msg.kind === "context_compacting" ? (
            <div key={msg.id} className="zbCtxCompactedWrap" role="status" aria-live="polite">
              <div className="zbCtxClearedDivider zbCtxCompactedDivider">
                <span className="zbCtxCompactingPill">
                  <Loader2 size={12} className="zbSpin" />
                  <span>{msg.text || "Compacting context…"}</span>
                </span>
              </div>
            </div>
          ) : msg.kind === "context_compact_notice" ? (
            <div
              key={msg.id}
              className={`zbCtxCompactNotice${msg.isError ? " zbCtxCompactNotice--err" : ""}`}
              role={msg.isError ? "alert" : "status"}
            >
              {msg.text}
            </div>
          ) : msg.kind === "context_compacted" ? (() => {
            const st = msg.compactStats;
            const fmtTok = (n: number) =>
              n >= 1000 ? `~${Math.round(n / 100) / 10}k` : `~${n}`;
            const badge = st
              ? `Context compacted · ${fmtTok(st.beforeTokens)} → ${fmtTok(st.afterTokens)}`
              : "Context compacted";
            const summaryBody = msg.text.replace(/^\[Compacted earlier conversation summary\]\s*/i, "");
            return (
              <div key={msg.id} className="zbCtxCompactedWrap">
                <div
                  className="zbCtxClearedDivider zbCtxCompactedDivider"
                  role="separator"
                  aria-label="Context compacted"
                >
                  <button
                    type="button"
                    className="zbCtxCompactedBtn"
                    title={
                      msg.timestamp
                        ? `${badge} · ${msg.timestamp} — click to open summary in right panel`
                        : `${badge} — click to open summary in right panel`
                    }
                    onClick={() =>
                      onOpenCanvas({
                        id: `compact-${msg.id}`,
                        title: badge,
                        kind: "markdown",
                        content: summaryBody || "No summary recorded.",
                      })
                    }
                  >
                    <ChevronRight size={11} />
                    <span>{badge}</span>
                  </button>
                </div>
              </div>
            );
          })() : msg.role === "user" ? (
            <UserMessageItem
              key={msg.id}
              msg={msg}
              isEditing={editingMsgId === msg.id}
              editingDraft={editingMsgDraft}
              onChangeDraft={setEditingMsgDraft}
              onCancelEdit={() => setEditingMsgId(null)}
              onSubmitEdit={(next) => onEditMessage(activeChat.id, msg.id, next)}
              onStartEdit={() => {
                setEditingMsgId(msg.id);
                setEditingMsgDraft(msg.text);
              }}
              isExpanded={Boolean(expandedUserMsgs[msg.id])}
              onToggleExpand={() =>
                setExpandedUserMsgs((prev) => ({
                  ...prev,
                  [msg.id]: !prev[msg.id],
                }))
              }
              isCopied={copiedMsgId === msg.id}
              onCopy={() => onCopyMessage(msg.id, msg.text)}
            />
          ) : (() => {
            const isAlertMsg = Boolean(msg.isAlert) || msg.id.startsWith("msg-alert-");
            if (isAlertMsg) {
              return (
                <TimerAlertMessage
                  key={msg.id}
                  alertTitle={msg.alertTitle}
                  timestamp={msg.timestamp}
                  text={msg.text}
                />
              );
            }
            const isErrorMsg =
              Boolean(msg.isError) ||
              msg.id.startsWith("a-err-") ||
              msg.text.startsWith("Error sending message:");
            if (isErrorMsg) {
              const cleanErr = msg.text.replace(/^Error sending message:\s*/i, "").trim();
              return (
                <ErrorMessageBox key={msg.id} cleanErr={cleanErr} timestamp={msg.timestamp} />
              );
            }
            const isStreamingMsg = msg.id.startsWith("streaming-");
            const totalRecordedMs =
              (msg.thinkingDurationMs ?? 0) + (msg.answerDurationMs ?? 0);
            const thinkTok =
              msg.thinkingTokens ??
              (msg.thoughtSummary ? Math.max(1, Math.ceil(msg.thoughtSummary.trim().length / 4)) : 0);
            const ansTok =
              msg.answerTokens ??
              (msg.text ? Math.max(1, Math.ceil(msg.text.trim().length / 4)) : 0);
            const totalTok = thinkTok + ansTok;
            const key = turnKey(activeChat.id, activeChat.messages, msgIndex);
            const segments = splitTurn({
              steps: msg.steps,
              text: msg.text,
              thoughtSummary: msg.thoughtSummary,
              streaming: isStreamingMsg,
              turnStartedAtMs: isStreamingMsg ? msg.thinkingStartedAt : msg.turnStartedAtMs,
              totalMs: totalRecordedMs,
              nowMs: streamNowMs,
            });
            const liveWorkOpen = segments.some(
              (s) => s.kind === "work" && s.live && (expandedTraces[`${key}:${s.key}`] ?? true),
            );

            return (
              <article key={`turn:${key}`} className="zbMsgAgent">
                <TurnSegments
                  msg={msg}
                  turnKey={key}
                  segments={segments}
                  subAgentRow={
                    msg.subAgents && msg.subAgents.length > 0 ? (
                      <SubAgentChipRow
                        subAgents={msg.subAgents}
                        variant="chat"
                        onOpenSubAgent={onOpenSubAgent}
                      />
                    ) : null
                  }
                  expandedTraces={expandedTraces}
                  setExpandedTraces={setExpandedTraces}
                  onOpenCanvas={onOpenCanvas}
                  onOpenFile={onOpenFile}
                  onOpenCommand={onOpenCommand}
                  onOpenSubAgent={onOpenSubAgent}
                  onOpenRightPanel={onOpenRightPanel}
                />

                {(() => {
                  const visibleQuestions = (msg.userQuestions ?? []).filter(
                    (uq) => !(uq.kind === "mid" && uq.status === "pending" && !isStreamingMsg),
                  );
                  if (visibleQuestions.length === 0) return null;
                  return (
                    <div className="zbUqStack">
                      {visibleQuestions.map((uq) => (
                        <UserQuestionCard
                          key={uq.id}
                          prompt={uq}
                          isRunning={isStreamingMsg}
                          onSubmit={(payload) =>
                            onAnswerQuestion(activeChat.id, uq.id, payload)
                          }
                        />
                      ))}
                    </div>
                  );
                })()}

                {/* Live Running Command / Tool Activity at the Bottom (shown when no live work row is open) */}
                {isStreamingMsg && !liveWorkOpen && msg.activeActivity?.label ? (
                  <LiveActivityBar
                    activity={msg.activeActivity}
                    onOpenFile={onOpenFile}
                    onOpenCommand={onOpenCommand}
                    onOpenRightPanel={onOpenRightPanel}
                  />
                ) : null}

                {/* Edited Files & Line Counts Summary at the Bottom */}
                {(() => {
                  const editSteps = (msg.steps ?? []).filter(
                    (s): s is StepTrace & { readonly file: string } =>
                      s.kind === "edit" && Boolean(s.file),
                  );
                  if (editSteps.length === 0) return null;
                  const byFile = new Map<
                    string,
                    { file: string; added: number; removed: number }
                  >();
                  for (const s of editSteps) {
                    const key = s.file.replace(/\\/g, "/").replace(/^\.\//, "").toLowerCase();
                    const prev = byFile.get(key);
                    byFile.set(key, {
                      file: prev?.file ?? s.file,
                      added: (prev?.added ?? 0) + (s.added ?? 0),
                      removed: (prev?.removed ?? 0) + (s.removed ?? 0),
                    });
                  }
                  const editedList = Array.from(byFile.values());
                  return (
                    <EditedFilesCard
                      files={editedList}
                      onViewChanges={() => onOpenRightPanel("diff")}
                      onOpenFileDiff={(file) =>
                        onOpenFile ? onOpenFile(file, "diff") : onOpenRightPanel("diff")
                      }
                    />
                  );
                })()}

                {(isStreamingMsg && Boolean(msg.text)) || totalTok > 0 || (!isStreamingMsg && Boolean(msg.timestamp)) ? (
                  <div className="zbAnswerMetrics">
                    {isStreamingMsg && msg.text ? (
                      <>
                        <span className="zbThinkPulse zbThinkPulse--sm" />
                        <span>Generating{totalTok > 0 ? ` · ${totalTok} tok` : ""}</span>
                      </>
                    ) : (
                      <span>
                        {[
                          totalTok > 0 ? `${totalTok} tok` : "",
                          !isStreamingMsg && msg.timestamp ? msg.timestamp : "",
                        ]
                          .filter(Boolean)
                          .join(" · ")}
                      </span>
                    )}
                  </div>
                ) : null}

                {/* Subtle Inline Diff Review Strip */}
                {msg.diff && activeChangedFiles.length > 0 ? (
                  <button
                    type="button"
                    className="zbReviewStrip"
                    onClick={() => onOpenRightPanel("diff")}
                  >
                    <div className="zbReviewStripLeft">
                      <FileDiff size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
                      <span style={{ fontWeight: 500, color: "var(--ink)" }}>
                        {activeChangedFiles.length} file
                        {activeChangedFiles.length === 1 ? "" : "s"} changed
                      </span>
                      <span className="zbChatDiffTiny">
                        <span className="zbDiffAdd">+{totalAdd}</span>
                        <span className="zbDiffDel">-{totalDel}</span>
                      </span>
                    </div>
                    <span
                      style={{
                        display: "inline-flex",
                        alignItems: "center",
                        gap: 4,
                        fontSize: 12,
                        color: "var(--ink-secondary)",
                      }}
                    >
                      Review diffs <ArrowRight size={13} />
                    </span>
                  </button>
                ) : null}

                {/* Inline Command Approval Card */}
                {msg.approval ? (
                  <div className="zbApprovalBar">
                    <div className="zbApprovalCmd">
                      <strong>&gt;_ {msg.approval.command}</strong>
                      <span>{msg.approval.target}</span>
                    </div>
                    {msg.approval.status === "pending" ? (
                      <div style={{ display: "flex", gap: 7 }}>
                        <button
                          type="button"
                          className="zbBtn"
                          onClick={() => onDecideApproval(activeChat.id, msg.id, "denied")}
                        >
                          Deny
                        </button>
                        <button
                          type="button"
                          className="zbBtn zbBtn--primary"
                          onClick={() => onDecideApproval(activeChat.id, msg.id, "approved")}
                        >
                          <Check size={13} /> Approve &amp; Run
                        </button>
                      </div>
                    ) : (
                      <span
                        className={`zbBadge ${msg.approval.status === "approved" ? "zbBadge--ok" : "zbBadge--warn"}`}
                      >
                        {msg.approval.status === "approved" ? "Approved · Executed" : "Denied"}
                      </span>
                    )}
                  </div>
                ) : null}

                {!isStreamingMsg &&
                Boolean(
                  stripInternalMarkers(msg.text)
                    .replace(/```btw\s*\r?\n[\s\S]*?```/gi, "")
                    .trim(),
                ) ? (
                  <div className={`zbMsgHoverBar${speakingMsgId === msg.id ? " zbMsgHoverBar--visible" : ""}`}>
                    <button
                      type="button"
                      className={`zbMsgHoverBtn${copiedMsgId === msg.id ? " zbMsgHoverBtn--ok" : ""}`}
                      title="Copy answer"
                      aria-label="Copy answer"
                      onClick={() => {
                        const stripped = stripInternalMarkers(msg.text)
                          .replace(/```btw\s*\r?\n[\s\S]*?```/gi, "")
                          .trim();
                        onCopyMessage(msg.id, stripped);
                      }}
                    >
                      {copiedMsgId === msg.id ? <Check size={12.5} /> : <Copy size={12.5} />}
                      <span>{copiedMsgId === msg.id ? "Copied" : "Copy"}</span>
                    </button>
                    <button
                      type="button"
                      className="zbMsgHoverBtn"
                      title="Fork chat from this answer"
                      aria-label="Fork chat from this answer"
                      onClick={() => onForkAtMessage("chat", activeChat.id, msg.id)}
                    >
                      <GitFork size={12.5} />
                      <span>Fork</span>
                    </button>
                    <button
                      type="button"
                      className={`zbMsgHoverBtn${speakingMsgId === msg.id ? " zbMsgHoverBtn--active" : ""}`}
                      title={speakingMsgId === msg.id ? "Stop reading" : "Read aloud"}
                      aria-label={speakingMsgId === msg.id ? "Stop reading" : "Read aloud"}
                      aria-pressed={speakingMsgId === msg.id}
                      onClick={() => onToggleSpeak(msg.id, msg.text)}
                    >
                      {speakingMsgId === msg.id ? (
                        <Square size={10.5} fill="currentColor" />
                      ) : (
                        <Volume2 size={12.5} />
                      )}
                      <span>{speakingMsgId === msg.id ? "Stop" : "Read"}</span>
                    </button>
                  </div>
                ) : null}
              </article>
            );
          })(),
        )}

        {sendingChatId === activeChat.id &&
        !activeChat.messages.some((m) => m.id.startsWith("streaming-")) ? (
          <div className="zbTraceToggle" style={{ cursor: "default" }}>
            <Loader2 size={14} className="zbSpinIcon" style={{ color: "var(--accent)" }} />
            <span>Composing response…</span>
          </div>
        ) : null}
      </div>
    </div>
  );
}
