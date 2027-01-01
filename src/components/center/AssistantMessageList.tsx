import { useEffect, useState, type Dispatch, type MutableRefObject, type RefObject, type SetStateAction } from "react";
import { createPortal } from "react-dom";
import {
  Bot,
  Check,
  Copy,
  Loader2,
  PanelLeftOpen,
  PanelRightOpen,
  Phone,
  PhoneOff,
  Square,
  Volume2,
  X,
} from "lucide-react";
import type {
  AssistantProfile,
  CanvasArtifact,
  ChatItem,
  RightDeckMode,
  UserQuestionAnswer,
} from "../../types";
import { ChatContentRenderer, stripInternalMarkers } from "../ChatContentRenderer";
import { UserQuestionCard } from "../UserQuestionCard";
import { computeMaOrbStatus, type MaActivityPhase } from "../../lib/maOrb";
import { renderMaActivityIcon } from "./icons";
import { ErrorMessageBox, TimerAlertMessage } from "./MessageNoticeBoxes";
import { SubAgentChipRow } from "./SubAgentChipRow";
import { UserMessageItem } from "./UserMessageItem";

export function AssistantMessageList({
  leftCollapsed,
  rightCollapsed,
  backendOnline,
  assistant,
  chats,
  assistantSending,
  assistantActivityStatus,
  assistantQueueKey,
  voiceListeningTarget,
  callActive,
  onToggleCall,
  assistantScrollRef,
  assistantStickToBottomRef,
  editingMsgId,
  editingMsgDraft,
  setEditingMsgId,
  setEditingMsgDraft,
  expandedUserMsgs,
  setExpandedUserMsgs,
  copiedMsgId,
  speakingMsgId,
  onCopyMessage,
  onToggleSpeak,
  onExpandLeft,
  onOpenRightPanel,
  onOpenCanvas,
  onOpenFile,
  onOpenSubAgent,
  onEditAssistantMessage,
  onAnswerQuestion,
  onDecideAssistantApproval,
}: {
  readonly leftCollapsed: boolean;
  readonly rightCollapsed: boolean;
  readonly backendOnline: boolean;
  readonly statusToast: string | null;
  readonly assistant: AssistantProfile;
  readonly chats: readonly ChatItem[];
  readonly assistantSending: boolean;
  readonly assistantActivityStatus: {
    readonly phase: MaActivityPhase;
    readonly label: string;
  } | null;
  readonly assistantQueueKey: string;
  readonly voiceListeningTarget: "chat" | "assistant" | null;
  readonly callActive?: boolean;
  readonly onToggleCall?: () => void;
  readonly assistantScrollRef: RefObject<HTMLDivElement | null>;
  readonly assistantStickToBottomRef: MutableRefObject<boolean>;
  readonly editingMsgId: string | null;
  readonly editingMsgDraft: string;
  readonly setEditingMsgId: Dispatch<SetStateAction<string | null>>;
  readonly setEditingMsgDraft: Dispatch<SetStateAction<string>>;
  readonly expandedUserMsgs: Readonly<Record<string, boolean>>;
  readonly setExpandedUserMsgs: Dispatch<SetStateAction<Readonly<Record<string, boolean>>>>;
  readonly copiedMsgId: string | null;
  readonly speakingMsgId: string | null;
  readonly onCopyMessage: (msgId: string, text: string) => void;
  readonly onToggleSpeak: (msgId: string, rawText: string) => void;
  readonly onExpandLeft: () => void;
  readonly onOpenRightPanel: (mode?: RightDeckMode) => void;
  readonly onOpenCanvas: (artifact: CanvasArtifact) => void;
  readonly onOpenFile?: (filePath: string) => void;
  readonly onOpenSubAgent?: (
    subAgentId: string,
    name: string,
    agentChatId?: string | null,
  ) => void;
  readonly onEditAssistantMessage: (messageId: string, nextText: string) => void;
  readonly onAnswerQuestion: (
    chatId: string,
    questionId: string,
    payload: { readonly answers?: readonly UserQuestionAnswer[]; readonly skipped?: boolean },
  ) => Promise<void> | void;
  readonly onDecideAssistantApproval: (
    messageId: string,
    decision: "approved" | "denied",
    approvalId?: string,
  ) => void;
}) {
  const [openCallSummaryId, setOpenCallSummaryId] = useState<string | null>(null);
  const openCallSummaryMsg = openCallSummaryId
    ? assistant.messages.find(
        (m) => m.id === openCallSummaryId && m.kind === "call_summary" && m.callStatus !== "summarizing",
      ) ?? null
    : null;

  useEffect(() => {
    if (!openCallSummaryId) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpenCallSummaryId(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [openCallSummaryId]);
  const isMaEmpty = assistant.messages.length === 0;
  const orb = computeMaOrbStatus({
    assistant,
    chats,
    backendOnline,
    assistantSending,
    voiceListening: voiceListeningTarget === "assistant",
    speaking: Boolean(speakingMsgId),
  });

  return (
    <>
      {/* Bare floating corner controls (no top box) */}
      <div className="zbMaCornerLeft">
        {leftCollapsed ? (
          <button
            type="button"
            className="zbMaCornerBtn"
            title="Expand left sidebar"
            aria-label="Expand left sidebar"
            onClick={onExpandLeft}
          >
            <PanelLeftOpen size={15} />
          </button>
        ) : null}
      </div>

      <div className="zbMaCornerRight">
        {onToggleCall ? (
          <button
            type="button"
            className={`zbMaCallBtn${callActive ? " zbMaCallBtn--active" : ""}`}
            title={callActive ? "End voice call with Zeto" : "Start voice call with Zeto (Phonon TTS + mic)"}
            aria-label={callActive ? "End voice call" : "Start voice call"}
            aria-pressed={Boolean(callActive)}
            onClick={onToggleCall}
          >
            {callActive ? <PhoneOff size={18} /> : <Phone size={18} />}
            <span>{callActive ? "End Call" : "Call"}</span>
          </button>
        ) : null}
        {rightCollapsed ? (
          <button
            type="button"
            className="zbMaCornerBtn"
            title="Open assistant panel"
            aria-label="Open assistant panel"
            onClick={() => onOpenRightPanel()}
          >
            <PanelRightOpen size={15} />
          </button>
        ) : null}
      </div>

      {/* Floating animated Zeto "O" + live work caption (click to open right panel) */}
      <div
        className={`zbMaOrbStage zbMaOrbStage--${orb.state}${isMaEmpty ? " zbMaOrbStage--empty" : ""}${callActive ? " zbMaOrbStage--call" : ""}`}
      >
        <button
          type="button"
          className="zbMaOrbBtn"
          title={rightCollapsed ? "Open assistant panel" : `${assistant.name || "Zeto"} overview`}
          aria-label="Open assistant panel"
          onClick={() => onOpenRightPanel()}
        >
          <span className="zbMaOrbHalo" aria-hidden="true" />
          <span className="zbMaOrbPulseRing" aria-hidden="true" />
          <span className="zbMaOrbRing" aria-hidden="true">
            <span className="zbMaOrbGlyph" />
          </span>
        </button>
        <button
          type="button"
          className="zbMaOrbCaption"
          role="status"
          aria-live="polite"
          title="Open assistant panel"
          onClick={() => onOpenRightPanel()}
        >
          {orb.label}
        </button>
      </div>

      <div
        className="zbMiddleBody"
        ref={assistantScrollRef}
        onScroll={(e) => {
          const el = e.currentTarget;
          assistantStickToBottomRef.current = el.scrollHeight - el.scrollTop - el.clientHeight < 96;
        }}
      >
        <div
          className={`zbThreadStream${assistant.messages.length > 0 ? " zbThreadStream--assistant" : ""}`}
        >
          {assistant.messages.map((msg) =>
            msg.role === "user" ? (
              <UserMessageItem
                key={msg.id}
                msg={msg}
                isEditing={editingMsgId === msg.id}
                editingDraft={editingMsgDraft}
                onChangeDraft={setEditingMsgDraft}
                onCancelEdit={() => setEditingMsgId(null)}
                onSubmitEdit={(next) => onEditAssistantMessage(msg.id, next)}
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
                allowEdit={false}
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
                msg.id.startsWith("aa-err-") ||
                msg.text.startsWith("Error sending message:");
              if (isErrorMsg) {
                const cleanErr = msg.text.replace(/^Error:\s*/i, "").trim();
                return (
                  <ErrorMessageBox key={msg.id} cleanErr={cleanErr} timestamp={msg.timestamp} />
                );
              }
              if (msg.kind === "call_summary") {
                const summarizing = msg.callStatus === "summarizing";
                const isOpen = openCallSummaryId === msg.id;
                return (
                  <div key={msg.id} className="zbCallSummaryWrap">
                    <button
                      type="button"
                      className="zbCallSummaryCard"
                      disabled={summarizing}
                      aria-haspopup="dialog"
                      aria-expanded={isOpen}
                      title={summarizing ? "Summarizing call…" : "Open call summary"}
                      onClick={() => setOpenCallSummaryId(msg.id)}
                    >
                      {summarizing ? (
                        <Loader2 size={14} className="zbSpin" style={{ color: "var(--accent)" }} />
                      ) : (
                        <Phone size={13.5} style={{ color: "var(--accent)" }} />
                      )}
                      <span>{summarizing ? "Summarizing call…" : "Call summary"}</span>
                    </button>
                  </div>
                );
              }
              const isStreamingMsg = msg.id.startsWith("streaming-");
              const visibleQuestions = (msg.userQuestions ?? []).filter(
                (uq) => !(uq.kind === "mid" && uq.status === "pending" && !isStreamingMsg),
              );
              const rawApprovals =
                msg.approvals && msg.approvals.length > 0
                  ? msg.approvals
                  : msg.approval
                    ? [msg.approval]
                    : [];
              const approvalList = rawApprovals.filter((apr) => apr.status === "pending");
              const hasStreamingAttachments =
                Boolean(msg.subAgents && msg.subAgents.length > 0) ||
                Boolean(msg.btwEntries && msg.btwEntries.length > 0) ||
                Boolean(msg.pendingBtw && msg.pendingBtw.length > 0) ||
                visibleQuestions.length > 0 ||
                approvalList.length > 0;
              if (isStreamingMsg && !hasStreamingAttachments) {
                return null;
              }

              return (
                <article key={msg.id} className="zbMsgAgent">
                  {msg.subAgents && msg.subAgents.length > 0 ? (
                    <SubAgentChipRow
                      subAgents={msg.subAgents}
                      variant="assistant"
                      onOpenSubAgent={onOpenSubAgent}
                    />
                  ) : null}

                  {!isStreamingMsg ||
                  Boolean(msg.btwEntries?.length) ||
                  Boolean(msg.pendingBtw?.length) ||
                  /```btw\s*\r?\n/i.test(msg.text) ? (
                    <ChatContentRenderer
                      text={
                        isStreamingMsg
                          ? (msg.text.match(/```btw\s*\r?\n[\s\S]*?```/gi) ?? []).join("\n\n")
                          : msg.text
                      }
                      btwEntries={msg.btwEntries}
                      pendingBtw={msg.pendingBtw}
                      onOpenCanvas={onOpenCanvas}
                      onOpenFile={onOpenFile}
                    />
                  ) : null}

                  {visibleQuestions.length > 0 ? (
                    <div className="zbUqStack">
                      {visibleQuestions.map((uq) => (
                        <UserQuestionCard
                          key={uq.id}
                          prompt={uq}
                          isRunning={isStreamingMsg}
                          onSubmit={(payload) =>
                            onAnswerQuestion(assistantQueueKey, uq.id, payload)
                          }
                        />
                      ))}
                    </div>
                  ) : null}

                  {!isStreamingMsg && Boolean(msg.timestamp) ? (
                    <div className="zbAnswerMetrics">
                      <span>{msg.timestamp}</span>
                    </div>
                  ) : null}

                  {approvalList.length > 0 ? (
                    <div className="zbApprovalStack">
                      {approvalList.map((apr) => {
                        if (apr.kind === "spawn_sub_agent" && apr.agentRequest) {
                          const req = apr.agentRequest;
                          const metaParts = [
                            req.modelId.replace(/^models\//i, ""),
                            req.reasoningEffort || "",
                            req.permissionLevel,
                          ].filter(Boolean);
                          return (
                            <div key={apr.id} className="zbAgentApprovalCard">
                              <div className="zbAgentApprovalHead">
                                <span
                                  className={`zbAgentApprovalIcon${req.emoji ? " zbAgentApprovalIcon--emoji" : ""}`}
                                  aria-hidden="true"
                                >
                                  {req.emoji ? (
                                    <span className="zbAgentEmoji zbAgentEmoji--lg">
                                      {req.emoji}
                                    </span>
                                  ) : (
                                    <Bot size={16} />
                                  )}
                                </span>
                                <div className="zbAgentApprovalBody">
                                  <div className="zbAgentApprovalTitleRow">
                                    <span className="zbAgentApprovalTitle">
                                      Create agent: {req.name}
                                    </span>
                                    {req.role && req.role.toLowerCase() !== req.name.toLowerCase() ? (
                                      <span className="zbAgentApprovalRole">{req.role}</span>
                                    ) : null}
                                  </div>
                                  <div className="zbAgentApprovalPurpose">
                                    <strong>For:</strong> {req.purpose || apr.target}
                                  </div>
                                  <div className="zbAgentApprovalMeta">{metaParts.join(" · ")}</div>
                                </div>
                              </div>
                              <div className="zbAgentApprovalActions">
                                <button
                                  type="button"
                                  className="zbBtn"
                                  disabled={isStreamingMsg}
                                  onClick={() =>
                                    onDecideAssistantApproval(msg.id, "denied", apr.id)
                                  }
                                >
                                  Deny
                                </button>
                                <button
                                  type="button"
                                  className="zbBtn zbBtn--primary"
                                  disabled={isStreamingMsg}
                                  onClick={() =>
                                    onDecideAssistantApproval(msg.id, "approved", apr.id)
                                  }
                                >
                                  <Check size={13} /> Approve &amp; Create
                                </button>
                              </div>
                            </div>
                          );
                        }
                        return (
                          <div key={apr.id} className="zbApprovalBar">
                            <div className="zbApprovalCmd">
                              <strong>&gt;_ {apr.command}</strong>
                              <span>{apr.target}</span>
                            </div>
                            <div style={{ display: "flex", gap: 7 }}>
                              <button
                                type="button"
                                className="zbBtn"
                                disabled={isStreamingMsg}
                                onClick={() =>
                                  onDecideAssistantApproval(msg.id, "denied", apr.id)
                                }
                              >
                                Deny
                              </button>
                              <button
                                type="button"
                                className="zbBtn zbBtn--primary"
                                disabled={isStreamingMsg}
                                onClick={() =>
                                  onDecideAssistantApproval(msg.id, "approved", apr.id)
                                }
                              >
                                <Check size={13} /> Approve &amp; Run
                              </button>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  ) : null}

                  {!msg.id.startsWith("streaming-") && Boolean(msg.text.trim()) ? (
                    <div
                      className={`zbMsgHoverBar${speakingMsgId === msg.id ? " zbMsgHoverBar--visible" : ""}`}
                    >
                      <button
                        type="button"
                        className={`zbMsgHoverBtn${copiedMsgId === msg.id ? " zbMsgHoverBtn--ok" : ""}`}
                        title="Copy answer"
                        aria-label="Copy answer"
                        onClick={() => {
                          const stripped = stripInternalMarkers(msg.text)
                            .replace(/```btw\s*\r?\n[\s\S]*?```/gi, "")
                            .trim();
                          onCopyMessage(
                            msg.id,
                            stripped || stripInternalMarkers(msg.text).trim(),
                          );
                        }}
                      >
                        {copiedMsgId === msg.id ? <Check size={12.5} /> : <Copy size={12.5} />}
                        <span>{copiedMsgId === msg.id ? "Copied" : "Copy"}</span>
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

          {assistantSending ? (() => {
            const phase =
              assistantActivityStatus?.phase && assistantActivityStatus.phase !== "idle"
                ? assistantActivityStatus.phase
                : "thinking";
            const statusLabel =
              assistantActivityStatus?.label?.trim() ||
              (phase === "typing" ? "Typing…" : "Working…");
            const isTaskTool =
              phase === "tool" && /(goal|plan|task|work item|checklist)/i.test(statusLabel);
            return (
              <div
                className={`zbMaActivityRow zbMaActivityRow--${phase}`}
                role="status"
                aria-live="polite"
                aria-label={statusLabel}
                title={statusLabel}
              >
                <span className={`zbMaActivityPill zbMaActivityPill--${phase}`} aria-hidden="true">
                  {renderMaActivityIcon(phase, isTaskTool)}
                </span>
              </div>
            );
          })() : null}
        </div>
      </div>

      {openCallSummaryMsg && typeof document !== "undefined"
        ? createPortal(
            <div
              className="zbModalBackdrop zbModalBackdrop--blur"
              role="dialog"
              aria-modal="true"
              aria-label="Call summary"
              onClick={(e) => {
                if (e.target === e.currentTarget) setOpenCallSummaryId(null);
              }}
            >
              <div className="zbCallSummaryModal">
                <div className="zbCallSummaryModalHeader">
                  <div className="zbCallSummaryModalTitle">
                    <Phone size={15} style={{ color: "var(--accent)", flexShrink: 0 }} />
                    <span>Call summary</span>
                    {openCallSummaryMsg.timestamp ? (
                      <span className="zbMuted" style={{ fontSize: 12, fontWeight: 400 }}>
                        {openCallSummaryMsg.timestamp}
                      </span>
                    ) : null}
                  </div>
                  <button
                    type="button"
                    className="zbIconBtn zbCallSummaryCloseBtn"
                    aria-label="Close call summary"
                    title="Close"
                    onClick={() => setOpenCallSummaryId(null)}
                  >
                    <X size={16} />
                  </button>
                </div>
                <div className="zbCallSummaryModalBody">
                  <ChatContentRenderer
                    text={
                      openCallSummaryMsg.callTranscript
                        ? `${openCallSummaryMsg.text}\n\n---\n\n### Call Transcript\n\n${openCallSummaryMsg.callTranscript}`
                        : openCallSummaryMsg.text
                    }
                    onOpenCanvas={onOpenCanvas}
                    onOpenFile={onOpenFile}
                  />
                </div>
              </div>
            </div>,
            document.body,
          )
        : null}
    </>
  );
}
