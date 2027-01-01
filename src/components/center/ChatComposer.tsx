import { useEffect, useLayoutEffect, useMemo, useState, type ClipboardEvent, type Dispatch, type RefObject, type SetStateAction } from "react";
import {
  ArrowUp,
  Brain,
  Check,
  Folder,
  FolderGit2,
  GitBranch,
  GitFork,
  Laptop,
  Mic,
  MicOff,
  Paperclip,
  PenLine,
  Plus,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Square,
  X,
} from "lucide-react";
import type {
  AutomationItem,
  ChatItem,
  ExecutionEnv,
  ExecutionMode,
  GoalItem,
  GroupieProject,
  PermissionLevel,
  PlanItem,
  QueuedMessageItem,
  ReasoningEffort,
  TaskItem,
  WorkItemInspectorRequest,
} from "../../types";
import { ChatMarkdownCanvas, type ChatCanvasDoc } from "../ChatMarkdownCanvas";
import { CustomSelect } from "../CustomSelect";
import { MessageQueueBar } from "../MessageQueueBar";
import { ChatAboveWorkBars } from "./ChatWorkBars";
import { ENV_OPTIONS, MODES } from "./constants";
import { attachmentImgSrc, computeContextMeterStats, isImageAttachment } from "./helpers";
import { renderModeIcon } from "./icons";
import {
  applyMentionSelection,
  detectAtQuery,
  filterMentionEntries,
  MentionMenu,
  type MentionEntry,
} from "./MentionMenu";
import type { ModelOption, ReasoningCapInfo, SlashEntry } from "./types";
import { isDefaultChatTitle } from "../../lib/chatCreation";

export function ChatComposer({
  activeChat,
  activeGroupie,
  isAgentChat,
  isEmptyNewChat,
  popupMode,
  workspaceFolderName,
  canvasOpenByThread,
  setCanvasOpenByThread,
  canvasDocsByThread,
  setCanvasDocsByThread,
  openInlineCanvasFor,
  queuedItems,
  onSteerQueued,
  onBtwQueued,
  onEditQueued,
  onDeleteQueued,
  onReorderQueued,
  onBrowseChatWorkspace,
  prompt,
  setPrompt,
  chatAttachments,
  setChatAttachments,
  chatSlashMatches,
  chatSlashIndex,
  setChatSlashIndex,
  chatSelectedModeChip,
  setChatSelectedModeChip,
  chatPlusMenuOpen,
  setChatPlusMenuOpen,
  chatPlusMenuRef,
  chatInputRef,
  chatFileInputRef,
  noModelPopoverOpen,
  setNoModelPopoverOpen,
  modelOptions,
  reasoningOptions,
  effectiveChatReasoning,
  getReasoningForModel,
  permissionOptions,
  branchOptions,
  voiceListeningTarget,
  stopVoiceListening,
  onToggleVoiceTyping,
  onPasteImages,
  sendingChatId,
  onStopGeneration,
  onSubmitPrompt,
  onCompactChat,
  onUpdateChatMode,
  onUpdateChatModel,
  onUpdateChatReasoning,
  onUpdateChatPermission,
  onUpdateChatEnv,
  onUpdateChatBranch,
  onOpenSettings,
  chatGoals = [],
  chatPlans = [],
  chatTasks = [],
  chatAutomations = [],
  onOpenWorkItem,
  onApprovePlan,
  onRequestPlanChanges,
  mentionEntries = [],
}: {
  readonly activeChat: ChatItem;
  readonly activeGroupie: GroupieProject | undefined;
  readonly isAgentChat: boolean;
  readonly isEmptyNewChat: boolean;
  readonly popupMode: boolean;
  readonly workspaceFolderName: string;
  readonly canvasOpenByThread: Readonly<Record<string, boolean>>;
  readonly setCanvasOpenByThread: Dispatch<SetStateAction<Readonly<Record<string, boolean>>>>;
  readonly canvasDocsByThread: Readonly<Record<string, ChatCanvasDoc>>;
  readonly setCanvasDocsByThread: Dispatch<SetStateAction<Readonly<Record<string, ChatCanvasDoc>>>>;
  readonly openInlineCanvasFor: (threadKey: string, defaultTitle: string) => void;
  readonly queuedItems: readonly QueuedMessageItem[];
  readonly onSteerQueued: (threadKey: string, itemId: string) => void;
  readonly onBtwQueued: (threadKey: string, itemId: string) => void;
  readonly onEditQueued: (threadKey: string, itemId: string, nextText: string) => void;
  readonly onDeleteQueued: (threadKey: string, itemId: string) => void;
  readonly onReorderQueued: (threadKey: string, fromIndex: number, toIndex: number) => void;
  readonly onBrowseChatWorkspace: (chatId: string) => void;
  readonly prompt: string;
  readonly setPrompt: Dispatch<SetStateAction<string>>;
  readonly chatAttachments: readonly string[];
  readonly setChatAttachments: Dispatch<SetStateAction<readonly string[]>>;
  readonly chatSlashMatches: readonly SlashEntry[];
  readonly chatSlashIndex: number;
  readonly setChatSlashIndex: Dispatch<SetStateAction<number>>;
  readonly chatSelectedModeChip: ExecutionMode | null;
  readonly setChatSelectedModeChip: Dispatch<SetStateAction<ExecutionMode | null>>;
  readonly chatPlusMenuOpen: boolean;
  readonly setChatPlusMenuOpen: Dispatch<SetStateAction<boolean>>;
  readonly chatPlusMenuRef: RefObject<HTMLDivElement | null>;
  readonly chatInputRef: RefObject<HTMLTextAreaElement | null>;
  readonly chatFileInputRef: RefObject<HTMLInputElement | null>;
  readonly noModelPopoverOpen: boolean;
  readonly setNoModelPopoverOpen: Dispatch<SetStateAction<boolean>>;
  readonly modelOptions: readonly ModelOption[];
  readonly reasoningOptions: readonly { readonly value: ReasoningEffort; readonly label: string }[];
  readonly effectiveChatReasoning: ReasoningEffort;
  readonly getReasoningForModel: (modelId: string | undefined) => ReasoningCapInfo;
  readonly permissionOptions: readonly {
    readonly value: PermissionLevel;
    readonly label: string;
    readonly description: string;
  }[];
  readonly branchOptions: readonly { readonly value: string; readonly label: string }[];
  readonly voiceListeningTarget: "chat" | "assistant" | null;
  readonly stopVoiceListening: (sendOsToggle?: boolean) => void;
  readonly onToggleVoiceTyping: (target: "chat" | "assistant") => void;
  readonly onPasteImages: (
    e: ClipboardEvent<HTMLTextAreaElement>,
    target: "chat" | "assistant",
  ) => void;
  readonly sendingChatId: string | null;
  readonly onStopGeneration: (threadKey: string) => void;
  readonly onSubmitPrompt: () => void;
  readonly onCompactChat?: () => void;
  readonly onUpdateChatMode: (chatId: string, mode: ExecutionMode) => void;
  readonly onUpdateChatModel: (chatId: string, modelId: string) => void;
  readonly onUpdateChatReasoning: (chatId: string, reasoningEffort: ReasoningEffort) => void;
  readonly onUpdateChatPermission: (chatId: string, permissionLevel: PermissionLevel) => void;
  readonly onUpdateChatEnv: (chatId: string, env: ExecutionEnv) => void;
  readonly onUpdateChatBranch: (chatId: string, branch: string) => void;
  readonly onOpenSettings?: (tab?: "api-keys" | "oauth") => void;
  readonly chatGoals?: readonly GoalItem[];
  readonly chatPlans?: readonly PlanItem[];
  readonly chatTasks?: readonly TaskItem[];
  readonly chatAutomations?: readonly AutomationItem[];
  readonly onOpenWorkItem?: (kind: WorkItemInspectorRequest["kind"], id: string) => void;
  readonly onApprovePlan?: (plan: PlanItem) => void;
  readonly onRequestPlanChanges?: (plan: PlanItem, feedback: string) => void;
  readonly mentionEntries?: readonly MentionEntry[];
}) {
  const meter = computeContextMeterStats(activeChat);
  const [atCaret, setAtCaret] = useState<number>(0);
  const [atIndex, setAtIndex] = useState<number>(0);
  const [atDismissedFor, setAtDismissedFor] = useState<string | null>(null);

  const atMatch = useMemo(() => detectAtQuery(prompt, atCaret), [prompt, atCaret]);
  const atMatches = useMemo(() => {
    if (!atMatch || atDismissedFor === `${atMatch.start}:${atMatch.query}`) return [];
    return filterMentionEntries(mentionEntries, atMatch.query);
  }, [atMatch, atDismissedFor, mentionEntries]);

  function selectAtMention(entry: MentionEntry) {
    if (!atMatch) return;
    const { nextValue, nextCaret } = applyMentionSelection(prompt, atMatch, entry);
    setPrompt(nextValue);
    setAtCaret(nextCaret);
    setAtIndex(0);
    setAtDismissedFor(null);
    window.requestAnimationFrame(() => {
      const el = chatInputRef.current;
      if (el) {
        el.focus();
        el.setSelectionRange(nextCaret, nextCaret);
      }
    });
  }

  const effectiveModelValue =
    activeChat.modelId &&
    modelOptions.some((o) => o.value.toLowerCase() === activeChat.modelId.toLowerCase())
      ? activeChat.modelId
      : (modelOptions[0]?.value ?? "");

  // Keep draft/empty chat modelId in sync with the model actually shown in the dropdown
  // so the first message never falls back to a different API provider model.
  useEffect(() => {
    if (isAgentChat || !effectiveModelValue || (activeChat.modelId ?? "").trim() !== "") return;
    onUpdateChatModel(activeChat.id, effectiveModelValue);
  }, [activeChat.id, activeChat.modelId, effectiveModelValue, isAgentChat, onUpdateChatModel]);

  useLayoutEffect(() => {
    const el = chatInputRef.current;
    if (!el) return;
    const maxHeight = 200;
    el.style.height = "auto";
    const next = Math.min(el.scrollHeight, maxHeight);
    el.style.height = `${next}px`;
    el.style.overflowY = el.scrollHeight > maxHeight ? "auto" : "hidden";
  }, [prompt, chatInputRef]);

  return (
    <div className={`zbComposerWrap${isEmptyNewChat ? " zbComposerWrap--centered" : ""}`}>
      <div className="zbComposerInner">
        {canvasOpenByThread[activeChat.id] && canvasDocsByThread[activeChat.id] ? (
          <ChatMarkdownCanvas
            doc={canvasDocsByThread[activeChat.id]}
            onChange={(nextDoc) =>
              setCanvasDocsByThread((prev) => ({ ...prev, [activeChat.id]: nextDoc }))
            }
            onClose={() =>
              setCanvasOpenByThread((prev) => ({ ...prev, [activeChat.id]: false }))
            }
          />
        ) : null}
        <MessageQueueBar
          items={queuedItems}
          onSteer={(itemId) => onSteerQueued(activeChat.id, itemId)}
          onBtw={(itemId) => onBtwQueued(activeChat.id, itemId)}
          onEdit={(itemId, nextText) => onEditQueued(activeChat.id, itemId, nextText)}
          onDelete={(itemId) => onDeleteQueued(activeChat.id, itemId)}
          onReorder={(fromIdx, toIdx) => onReorderQueued(activeChat.id, fromIdx, toIdx)}
        />
        {!isAgentChat ? (
          <ChatAboveWorkBars
            chatMode={activeChat.mode}
            goals={chatGoals}
            plans={chatPlans}
            tasks={chatTasks}
            automations={chatAutomations}
            onOpenWorkItem={onOpenWorkItem}
            onApprovePlan={onApprovePlan}
            onRequestPlanChanges={onRequestPlanChanges}
          />
        ) : null}
        {isEmptyNewChat && !isAgentChat ? (
          <div className="zbNewChatContextStrip">
            {activeGroupie ? (
              <>
                <span className="zbNewChatContextItem" title={activeChat.workspacePath}>
                  <Folder size={13.5} className="zbNewChatContextIcon" />
                  <span>{workspaceFolderName}</span>
                </span>
                <span className="zbNewChatContextSep" aria-hidden="true">
                  /
                </span>
                <span className="zbNewChatContextItem zbNewChatContextItem--groupie">
                  <FolderGit2 size={13.5} style={{ color: "var(--accent)", flexShrink: 0 }} />
                  <span>{activeGroupie.name}</span>
                </span>
              </>
            ) : (
              <button
                type="button"
                className="zbNewChatContextBtn"
                title={`Workspace: ${activeChat.workspacePath} — click to change`}
                onClick={() => onBrowseChatWorkspace(activeChat.id)}
              >
                <Folder size={13.5} className="zbNewChatContextIcon" />
                <span>{workspaceFolderName}</span>
              </button>
            )}
          </div>
        ) : null}

        <div
          className={`zbComposer${isEmptyNewChat && !isAgentChat ? " zbComposer--attachedTop" : ""}`}
          style={{ position: "relative" }}
        >
          {/* Slash Command Popover (shown ONLY when user types / in the chat box) */}
          {!isAgentChat && atMatches.length === 0 && chatSlashMatches.length > 0 ? (
            <div className="zbSlashMenu" role="listbox" aria-label="Slash modes">
              <div className="zbComposerMenuSection">Modes &amp; Commands</div>
              {chatSlashMatches.map((m, idx) => (
                <button
                  key={m.id}
                  type="button"
                  role="option"
                  aria-selected={idx === chatSlashIndex % chatSlashMatches.length}
                  className={`zbComposerMenuItem${
                    idx === chatSlashIndex % chatSlashMatches.length
                      ? " zbComposerMenuItem--active"
                      : ""
                  }`}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    if (m.kind === "action" && m.id === "canvas") {
                      openInlineCanvasFor(
                        activeChat.id,
                        !isDefaultChatTitle(activeChat.title)
                          ? activeChat.title
                          : "Canvas",
                      );
                      setPrompt("");
                    } else if (m.kind === "command") {
                      setPrompt(`${m.slash} `);
                    } else if (m.id === "compact" && onCompactChat) {
                      setChatSelectedModeChip(null);
                      setPrompt("");
                      onCompactChat();
                    } else {
                      onUpdateChatMode(activeChat.id, m.id as ExecutionMode);
                      setChatSelectedModeChip(m.id === "task" ? null : (m.id as ExecutionMode));
                      setPrompt("");
                    }
                    setChatSlashIndex(0);
                    chatInputRef.current?.focus();
                  }}
                >
                  {renderModeIcon(m.id as ExecutionMode, 14, "var(--accent)")}
                  <span className="zbComposerMenuText">
                    <strong>
                      {m.label} <code>{m.slash}</code>
                    </strong>
                  </span>
                  {m.kind === "mode" && chatSelectedModeChip === m.id ? (
                    <Check size={13} style={{ color: "var(--accent)", flexShrink: 0 }} />
                  ) : null}
                </button>
              ))}
            </div>
          ) : null}

          <MentionMenu
            matches={atMatches}
            activeIndex={atIndex}
            onSelect={selectAtMention}
          />

          {chatAttachments.length > 0 ? (
            <div className="zbAttachChips">
              {chatAttachments.map((name, idx) =>
                isImageAttachment(name) ? (
                  <span key={`${name}-${idx}`} className="zbAttachThumbWrap">
                    <img
                      src={attachmentImgSrc(name)}
                      alt="Pasted screenshot"
                      className="zbAttachThumbImg"
                    />
                    <button
                      type="button"
                      className="zbAttachThumbRemove"
                      aria-label="Remove pasted image"
                      onClick={() =>
                        setChatAttachments((prev) => prev.filter((item) => item !== name))
                      }
                    >
                      <X size={11} />
                    </button>
                  </span>
                ) : (
                  <span key={`${name}-${idx}`} className="zbAttachChip">
                    <Paperclip size={11} />
                    <span>{name}</span>
                    <button
                      type="button"
                      aria-label={`Remove ${name}`}
                      onClick={() =>
                        setChatAttachments((prev) => prev.filter((item) => item !== name))
                      }
                    >
                      <X size={11} />
                    </button>
                  </span>
                ),
              )}
            </div>
          ) : null}

          <textarea
            ref={chatInputRef}
            className="zbComposerInput"
            rows={1}
            placeholder={
              isAgentChat
                ? `Message ${activeChat.title || "agent"}, paste a screenshot (Ctrl+V)…`
                : isEmptyNewChat
                  ? "Do anything, paste a screenshot (Ctrl+V), or type / for modes…"
                  : "Ask for follow-up changes, paste a screenshot (Ctrl+V), or type /…"
            }
            value={prompt}
            onPaste={(e) => onPasteImages(e, "chat")}
            onClick={(e) => setAtCaret(e.currentTarget.selectionStart ?? e.currentTarget.value.length)}
            onKeyUp={(e) => setAtCaret(e.currentTarget.selectionStart ?? e.currentTarget.value.length)}
            onChange={(e) => {
              const nextVal = e.target.value;
              setPrompt(nextVal);
              setAtCaret(e.target.selectionStart ?? nextVal.length);
              setAtIndex(0);
              setAtDismissedFor(null);
              setChatSlashIndex(0);
            }}
            onKeyDown={(e) => {
              if (atMatches.length > 0) {
                if (e.key === "ArrowDown") {
                  e.preventDefault();
                  setAtIndex((i) => (i + 1) % atMatches.length);
                  return;
                }
                if (e.key === "ArrowUp") {
                  e.preventDefault();
                  setAtIndex((i) => (i - 1 + atMatches.length) % atMatches.length);
                  return;
                }
                if (e.key === "Enter" || e.key === "Tab") {
                  e.preventDefault();
                  const chosen = atMatches[atIndex % atMatches.length];
                  if (chosen) selectAtMention(chosen);
                  return;
                }
                if (e.key === "Escape" && atMatch) {
                  e.preventDefault();
                  setAtDismissedFor(`${atMatch.start}:${atMatch.query}`);
                  return;
                }
              }
              if (!isAgentChat && chatSlashMatches.length > 0) {
                if (e.key === "ArrowDown") {
                  e.preventDefault();
                  setChatSlashIndex((i) => (i + 1) % chatSlashMatches.length);
                  return;
                }
                if (e.key === "ArrowUp") {
                  e.preventDefault();
                  setChatSlashIndex(
                    (i) => (i - 1 + chatSlashMatches.length) % chatSlashMatches.length,
                  );
                  return;
                }
                if (e.key === "Enter" || e.key === "Tab") {
                  e.preventDefault();
                  const chosen = chatSlashMatches[chatSlashIndex % chatSlashMatches.length];
                  if (chosen) {
                    if (chosen.kind === "action" && chosen.id === "canvas") {
                      openInlineCanvasFor(
                        activeChat.id,
                        !isDefaultChatTitle(activeChat.title)
                          ? activeChat.title
                          : "Canvas",
                      );
                      setPrompt("");
                    } else if (chosen.kind === "command") {
                      setPrompt(`${chosen.slash} `);
                    } else if (chosen.id === "compact" && onCompactChat) {
                      setChatSelectedModeChip(null);
                      setPrompt("");
                      onCompactChat();
                    } else {
                      onUpdateChatMode(activeChat.id, chosen.id as ExecutionMode);
                      setChatSelectedModeChip(
                        chosen.id === "task" ? null : (chosen.id as ExecutionMode),
                      );
                      setPrompt("");
                    }
                    setChatSlashIndex(0);
                  }
                  return;
                }
                if (e.key === "Escape") {
                  e.preventDefault();
                  setPrompt("");
                  return;
                }
              }
              if (e.key === "Escape" && voiceListeningTarget === "chat") {
                stopVoiceListening(false);
                return;
              }
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                onSubmitPrompt();
              }
            }}
          />

          <div className="zbComposerFoot">
            <div className="zbComposerTools">
              <input
                ref={chatFileInputRef}
                type="file"
                multiple
                style={{ display: "none" }}
                onChange={(e) => {
                  const picked = Array.from(e.target.files ?? []).map((f) => f.name);
                  if (picked.length > 0) {
                    setChatAttachments((prev) => [...new Set([...prev, ...picked])]);
                  }
                  e.target.value = "";
                }}
              />

              <div ref={chatPlusMenuRef} style={{ position: "relative" }}>
                <button
                  type="button"
                  className="zbAttachBtn"
                  aria-label={isAgentChat ? "Add files or open canvas" : "Add files or choose mode"}
                  aria-expanded={chatPlusMenuOpen}
                  title={
                    isAgentChat
                      ? "Add files or open Canvas"
                      : "Add files, or choose Goal, Plan, Compact, Task, Canvas"
                  }
                  onClick={() => setChatPlusMenuOpen((v) => !v)}
                >
                  <Plus size={16} />
                </button>

                {chatPlusMenuOpen ? (
                  <div className="zbPlusMenu" role="menu" aria-label="Composer actions">
                    <button
                      type="button"
                      role="menuitem"
                      className="zbComposerMenuItem"
                      onClick={() => {
                        setChatPlusMenuOpen(false);
                        chatFileInputRef.current?.click();
                      }}
                    >
                      <Paperclip size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
                      <span className="zbComposerMenuText">
                        <strong>Add files</strong>
                      </span>
                    </button>

                    {isAgentChat ? (
                      <button
                        type="button"
                        role="menuitem"
                        className="zbComposerMenuItem"
                        onClick={() => {
                          setChatPlusMenuOpen(false);
                          openInlineCanvasFor(
                            activeChat.id,
                            !isDefaultChatTitle(activeChat.title)
                              ? activeChat.title
                              : "Canvas",
                          );
                        }}
                      >
                        <PenLine size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
                        <span className="zbComposerMenuText">
                          <strong>Canvas</strong>
                        </span>
                      </button>
                    ) : (
                      <>
                        <div className="zbComposerMenuDivider" />
                        <div className="zbComposerMenuSection">Modes (or type /)</div>

                        {MODES.map((m) => (
                          <button
                            key={m.id}
                            type="button"
                            role="menuitem"
                            className="zbComposerMenuItem"
                            onClick={() => {
                              if (m.id === "compact" && onCompactChat) {
                                setChatSelectedModeChip(null);
                                setChatPlusMenuOpen(false);
                                onCompactChat();
                                chatInputRef.current?.focus();
                                return;
                              }
                              const nextChip = chatSelectedModeChip === m.id ? null : m.id;
                              setChatSelectedModeChip(nextChip === "task" ? null : nextChip);
                              onUpdateChatMode(activeChat.id, nextChip ?? "task");
                              setChatPlusMenuOpen(false);
                              chatInputRef.current?.focus();
                            }}
                          >
                            {renderModeIcon(m.id, 14, "var(--ink-secondary)")}
                            <span className="zbComposerMenuText">
                              <strong>
                                {m.label} <code>{m.slash}</code>
                              </strong>
                            </span>
                            {chatSelectedModeChip === m.id ? (
                              <Check size={13} style={{ color: "var(--accent)", flexShrink: 0 }} />
                            ) : null}
                          </button>
                        ))}

                        <button
                          type="button"
                          role="menuitem"
                          className="zbComposerMenuItem"
                          onClick={() => {
                            setChatPlusMenuOpen(false);
                            openInlineCanvasFor(
                              activeChat.id,
                              !isDefaultChatTitle(activeChat.title)
                                ? activeChat.title
                                : "Canvas",
                            );
                          }}
                        >
                          <PenLine size={14} style={{ color: "var(--ink-secondary)", flexShrink: 0 }} />
                          <span className="zbComposerMenuText">
                            <strong>
                              Canvas <code>/canvas</code>
                            </strong>
                          </span>
                        </button>
                      </>
                    )}
                  </div>
                ) : null}
              </div>

              {!isAgentChat ? (
                <>
                  {modelOptions.length > 0 ? (
                    <CustomSelect
                      ariaLabel="Chat model"
                      variant="ghost"
                      value={effectiveModelValue}
                      options={modelOptions}
                      onChange={(next) => {
                        onUpdateChatModel(activeChat.id, next);
                        const nextCap = getReasoningForModel(next);
                        if (nextCap.levels.length > 0) {
                          const currentSupported = nextCap.levels.some(
                            (lvl) => lvl.id === activeChat.reasoningEffort,
                          );
                          if (!currentSupported && nextCap.defaultReasoning) {
                            onUpdateChatReasoning(activeChat.id, nextCap.defaultReasoning);
                          }
                        }
                      }}
                      openUp
                    />
                  ) : (
                    <div className="zbNoModelWrap">
                      <button
                        type="button"
                        className="zbNoModelBtn"
                        onClick={() => setNoModelPopoverOpen((v) => !v)}
                      >
                        <span>Add model</span>
                      </button>
                      {noModelPopoverOpen ? (
                        <div className="zbNoModelPopover" role="dialog" aria-label="No models configured">
                          <div className="zbNoModelTitle">No models connected</div>
                          <p className="zbNoModelDesc">
                            Add an API key and fetch models in Settings to start chatting.
                          </p>
                          <div className="zbNoModelActions">
                            <button
                              type="button"
                              className="zbBtn zbBtn--primary"
                              style={{ padding: "4px 10px", fontSize: 12 }}
                              onClick={() => {
                                setNoModelPopoverOpen(false);
                                onOpenSettings?.("api-keys");
                              }}
                            >
                              Models
                            </button>
                          </div>
                        </div>
                      ) : null}
                    </div>
                  )}

                  {reasoningOptions.length > 0 ? (
                    <CustomSelect
                      ariaLabel="Reasoning effort"
                      variant="ghost"
                      value={effectiveChatReasoning}
                      options={reasoningOptions}
                      leadingIcon={<Brain size={13} />}
                      onChange={(next) =>
                        onUpdateChatReasoning(activeChat.id, next as ReasoningEffort)
                      }
                      openUp
                    />
                  ) : null}

                  {chatSelectedModeChip ? (
                    <span className="zbInlineModePill">
                      {renderModeIcon(chatSelectedModeChip, 12, "var(--accent)")}
                      <span>
                        {MODES.find((m) => m.id === chatSelectedModeChip)?.label ??
                          chatSelectedModeChip}
                      </span>
                      <button
                        type="button"
                        className="zbInlineModePillClear"
                        aria-label="Clear selected mode"
                        onClick={() => {
                          setChatSelectedModeChip(null);
                          if (activeChat.mode !== "task") {
                            onUpdateChatMode(activeChat.id, "task");
                          }
                        }}
                      >
                        <X size={11} />
                      </button>
                    </span>
                  ) : null}
                </>
              ) : null}
            </div>

            <div className="zbComposerRightBtns">
              <button
                type="button"
                className={`zbMicBtn${voiceListeningTarget === "chat" ? " zbMicBtn--listening" : ""}`}
                aria-label={voiceListeningTarget === "chat" ? "Stop voice typing" : "Voice typing"}
                aria-pressed={voiceListeningTarget === "chat"}
                title={voiceListeningTarget === "chat" ? "Stop voice typing" : "Voice typing (dictation)"}
                onClick={() => onToggleVoiceTyping("chat")}
              >
                {voiceListeningTarget === "chat" ? <MicOff size={15} /> : <Mic size={15} />}
              </button>
              {sendingChatId === activeChat.id ? (
                <>
                  {prompt.trim() || chatAttachments.length > 0 ? (
                    <button
                      type="button"
                      className="zbSendCircle zbSendCircle--queue"
                      aria-label="Queue message"
                      title={
                        /^\/btw\b/i.test(prompt.trimStart())
                          ? "Send BTW without interrupting"
                          : "Queue follow-up message"
                      }
                      onClick={onSubmitPrompt}
                    >
                      <ArrowUp size={15} />
                    </button>
                  ) : null}
                  <button
                    type="button"
                    className="zbSendCircle zbSendCircle--stop"
                    aria-label="Stop response"
                    title="Stop"
                    onClick={() => onStopGeneration(activeChat.id)}
                  >
                    <Square size={11} fill="currentColor" />
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className="zbSendCircle"
                  aria-label="Send message"
                  title="Send"
                  disabled={!prompt.trim() && chatAttachments.length === 0}
                  onClick={onSubmitPrompt}
                >
                  <ArrowUp size={15} />
                </button>
              )}
            </div>
          </div>
        </div>

        {/* Below-Composer Utility Bar (hidden on MA agents & popups) */}
        {!isAgentChat && !popupMode ? (
          <div className="zbComposerBelowBar">
            <div className="zbBelowLeft">
              <CustomSelect
                ariaLabel="Execution environment"
                variant="ghost"
                value={activeChat.executionEnv}
                options={ENV_OPTIONS}
                onChange={(next) => onUpdateChatEnv(activeChat.id, next as ExecutionEnv)}
                openUp
                leadingIcon={
                  activeChat.executionEnv === "local" ? (
                    <Laptop size={13} />
                  ) : (
                    <GitFork size={13} />
                  )
                }
              />

              <CustomSelect
                ariaLabel="Chat permission level"
                variant="ghost"
                value={activeChat.permissionLevel}
                options={permissionOptions}
                onChange={(next) =>
                  onUpdateChatPermission(activeChat.id, next as PermissionLevel)
                }
                openUp
                tone={
                  activeChat.permissionLevel === "full"
                    ? "warn"
                    : activeChat.permissionLevel === "standard"
                      ? "accent"
                      : "default"
                }
                leadingIcon={
                  activeChat.permissionLevel === "sandbox" ? (
                    <Shield size={13} />
                  ) : activeChat.permissionLevel === "standard" ? (
                    <ShieldCheck size={13} />
                  ) : (
                    <ShieldAlert size={13} />
                  )
                }
              />
            </div>

            <div className="zbBelowRight">
              <div
                className="zbContextMeter"
                role="meter"
                aria-label="Context window fill"
                aria-valuemin={0}
                aria-valuemax={meter.limit}
                aria-valuenow={meter.used}
                aria-valuetext={meter.label}
              >
                <div className="zbContextMeterTrack">
                  <div
                    className={`zbContextMeterFill zbContextMeterFill--${meter.tone}`}
                    style={{ width: `${Math.max(meter.used > 0 ? 3 : 0, meter.pct)}%` }}
                  />
                </div>
                <span className="zbContextMeterTooltip">{meter.label}</span>
              </div>
              <CustomSelect
                ariaLabel="Git branch"
                variant="ghost"
                alignRight
                value={activeChat.gitBranch}
                options={branchOptions}
                onChange={(next) => onUpdateChatBranch(activeChat.id, next)}
                openUp
                leadingIcon={<GitBranch size={13} />}
              />
            </div>
          </div>
        ) : null}
      </div>
    </div>
  );
}
