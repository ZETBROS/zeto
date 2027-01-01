import { useLayoutEffect, useMemo, useState, type ClipboardEvent, type Dispatch, type RefObject, type SetStateAction } from "react";
import { ArrowUp, Check, Mic, MicOff, Paperclip, PenLine, Plus, Square, X } from "lucide-react";
import type { AssistantProfile, ExecutionMode, QueuedMessageItem } from "../../types";
import { ChatMarkdownCanvas, type ChatCanvasDoc } from "../ChatMarkdownCanvas";
import { MessageQueueBar } from "../MessageQueueBar";
import { MODES } from "./constants";
import { attachmentImgSrc, isImageAttachment } from "./helpers";
import { renderModeIcon } from "./icons";
import {
  applyMentionSelection,
  detectAtQuery,
  filterMentionEntries,
  MentionMenu,
  type MentionEntry,
} from "./MentionMenu";
import type { SlashEntry } from "./types";

export function AssistantComposer({
  assistant,
  assistantQueueKey,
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
  assistantPrompt,
  setAssistantPrompt,
  assistantAttachments,
  setAssistantAttachments,
  assistantSlashMatches,
  assistantSlashIndex,
  setAssistantSlashIndex,
  assistantSelectedModeChip,
  setAssistantSelectedModeChip,
  assistantPlusMenuOpen,
  setAssistantPlusMenuOpen,
  assistantPlusMenuRef,
  assistantInputRef,
  assistantFileInputRef,
  voiceListeningTarget,
  stopVoiceListening,
  onToggleVoiceTyping,
  onPasteImages,
  assistantSending,
  onStopGeneration,
  onSubmitAssistantPrompt,
  onUpdateAssistant,
  mentionEntries = [],
}: {
  readonly assistant: AssistantProfile;
  readonly assistantQueueKey: string;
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
  readonly assistantPrompt: string;
  readonly setAssistantPrompt: Dispatch<SetStateAction<string>>;
  readonly assistantAttachments: readonly string[];
  readonly setAssistantAttachments: Dispatch<SetStateAction<readonly string[]>>;
  readonly assistantSlashMatches: readonly SlashEntry[];
  readonly assistantSlashIndex: number;
  readonly setAssistantSlashIndex: Dispatch<SetStateAction<number>>;
  readonly assistantSelectedModeChip: ExecutionMode | null;
  readonly setAssistantSelectedModeChip: Dispatch<SetStateAction<ExecutionMode | null>>;
  readonly assistantPlusMenuOpen: boolean;
  readonly setAssistantPlusMenuOpen: Dispatch<SetStateAction<boolean>>;
  readonly assistantPlusMenuRef: RefObject<HTMLDivElement | null>;
  readonly assistantInputRef: RefObject<HTMLTextAreaElement | null>;
  readonly assistantFileInputRef: RefObject<HTMLInputElement | null>;
  readonly voiceListeningTarget: "chat" | "assistant" | null;
  readonly stopVoiceListening: (sendOsToggle?: boolean) => void;
  readonly onToggleVoiceTyping: (target: "chat" | "assistant") => void;
  readonly onPasteImages: (
    e: ClipboardEvent<HTMLTextAreaElement>,
    target: "chat" | "assistant",
  ) => void;
  readonly assistantSending: boolean;
  readonly onStopGeneration: (threadKey: string) => void;
  readonly onSubmitAssistantPrompt: () => void;
  readonly onUpdateAssistant: (patch: Partial<Omit<AssistantProfile, "messages">>) => void;
  readonly mentionEntries?: readonly MentionEntry[];
}) {
  const [atCaret, setAtCaret] = useState<number>(0);
  const [atIndex, setAtIndex] = useState<number>(0);
  const [atDismissedFor, setAtDismissedFor] = useState<string | null>(null);

  const atMatch = useMemo(() => detectAtQuery(assistantPrompt, atCaret), [assistantPrompt, atCaret]);
  const atMatches = useMemo(() => {
    if (!atMatch || atDismissedFor === `${atMatch.start}:${atMatch.query}`) return [];
    return filterMentionEntries(mentionEntries, atMatch.query);
  }, [atMatch, atDismissedFor, mentionEntries]);

  function selectAtMention(entry: MentionEntry) {
    if (!atMatch) return;
    const { nextValue, nextCaret } = applyMentionSelection(assistantPrompt, atMatch, entry);
    setAssistantPrompt(nextValue);
    setAtCaret(nextCaret);
    setAtIndex(0);
    setAtDismissedFor(null);
    window.requestAnimationFrame(() => {
      const el = assistantInputRef.current;
      if (el) {
        el.focus();
        el.setSelectionRange(nextCaret, nextCaret);
      }
    });
  }
  useLayoutEffect(() => {
    const el = assistantInputRef.current;
    if (!el) return;
    const maxHeight = 180;
    el.style.height = "auto";
    const next = Math.min(el.scrollHeight, maxHeight);
    el.style.height = `${next}px`;
    el.style.overflowY = el.scrollHeight > maxHeight ? "auto" : "hidden";
  }, [assistantPrompt, assistantInputRef]);

  return (
    <div className="zbComposerWrap">
      <div className="zbComposerInner">
        {canvasOpenByThread[assistantQueueKey] && canvasDocsByThread[assistantQueueKey] ? (
          <ChatMarkdownCanvas
            doc={canvasDocsByThread[assistantQueueKey]}
            onChange={(nextDoc) =>
              setCanvasDocsByThread((prev) => ({ ...prev, [assistantQueueKey]: nextDoc }))
            }
            onClose={() =>
              setCanvasOpenByThread((prev) => ({ ...prev, [assistantQueueKey]: false }))
            }
          />
        ) : null}
        <MessageQueueBar
          items={queuedItems}
          onSteer={(itemId) => onSteerQueued(assistantQueueKey, itemId)}
          onBtw={(itemId) => onBtwQueued(assistantQueueKey, itemId)}
          onEdit={(itemId, nextText) => onEditQueued(assistantQueueKey, itemId, nextText)}
          onDelete={(itemId) => onDeleteQueued(assistantQueueKey, itemId)}
          onReorder={(fromIdx, toIdx) => onReorderQueued(assistantQueueKey, fromIdx, toIdx)}
        />
        <div
          className="zbComposer"
          style={{ padding: "9px 10px 9px 12px", position: "relative" }}
        >
          {atMatches.length === 0 && assistantSlashMatches.length > 0 ? (
            <div className="zbSlashMenu" role="listbox" aria-label="Assistant slash commands">
              <div className="zbComposerMenuSection">Modes &amp; Commands</div>
              {assistantSlashMatches.map((m, idx) => (
                <button
                  key={m.id}
                  type="button"
                  role="option"
                  aria-selected={idx === assistantSlashIndex % assistantSlashMatches.length}
                  className={`zbComposerMenuItem${
                    idx === assistantSlashIndex % assistantSlashMatches.length
                      ? " zbComposerMenuItem--active"
                      : ""
                  }`}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    if (m.kind === "action" && m.id === "canvas") {
                      openInlineCanvasFor(
                        assistantQueueKey,
                        `${assistant.name || "Assistant"} Canvas`,
                      );
                      setAssistantPrompt("");
                    } else if (m.kind === "command") {
                      setAssistantPrompt(`${m.slash} `);
                    } else {
                      onUpdateAssistant({ mode: m.id as ExecutionMode });
                      setAssistantSelectedModeChip(
                        m.id === "task" ? null : (m.id as ExecutionMode),
                      );
                      setAssistantPrompt("");
                    }
                    setAssistantSlashIndex(0);
                    assistantInputRef.current?.focus();
                  }}
                >
                  {renderModeIcon(m.id, 14, "var(--accent)")}
                  <span className="zbComposerMenuText">
                    <strong>
                      {m.label} <code>{m.slash}</code>
                    </strong>
                  </span>
                  {m.kind === "mode" && assistantSelectedModeChip === m.id ? (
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

          {assistantAttachments.length > 0 || assistantSelectedModeChip ? (
            <div className="zbAttachChips">
              {assistantSelectedModeChip ? (
                <span className="zbAttachChip zbModeChip">
                  {renderModeIcon(assistantSelectedModeChip, 12, "var(--accent)")}
                  <span>/{assistantSelectedModeChip}</span>
                  <button
                    type="button"
                    aria-label="Clear assistant mode chip"
                    onClick={() => {
                      setAssistantSelectedModeChip(null);
                      if (assistant.mode !== "task") {
                        onUpdateAssistant({ mode: "task" });
                      }
                    }}
                  >
                    <X size={11} />
                  </button>
                </span>
              ) : null}
              {assistantAttachments.map((name, idx) =>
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
                        setAssistantAttachments((prev) => prev.filter((item) => item !== name))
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
                        setAssistantAttachments((prev) => prev.filter((item) => item !== name))
                      }
                    >
                      <X size={11} />
                    </button>
                  </span>
                ),
              )}
            </div>
          ) : null}

          <div className="zbComposerRow">
            <input
              ref={assistantFileInputRef}
              type="file"
              multiple
              style={{ display: "none" }}
              onChange={(e) => {
                const picked = Array.from(e.target.files ?? []).map((f) => f.name);
                if (picked.length > 0) {
                  setAssistantAttachments((prev) => [...new Set([...prev, ...picked])]);
                }
                e.target.value = "";
              }}
            />
            <div ref={assistantPlusMenuRef} style={{ position: "relative" }}>
              <button
                type="button"
                className="zbAttachBtn"
                aria-label="Add files or choose assistant mode"
                aria-expanded={assistantPlusMenuOpen}
                title="Add files, or choose Goal, Plan, Task, Canvas"
                onClick={() => setAssistantPlusMenuOpen((v) => !v)}
              >
                <Plus size={16} />
              </button>

              {assistantPlusMenuOpen ? (
                <div className="zbPlusMenu" role="menu" aria-label="Assistant composer actions">
                  <button
                    type="button"
                    role="menuitem"
                    className="zbComposerMenuItem"
                    onClick={() => {
                      setAssistantPlusMenuOpen(false);
                      assistantFileInputRef.current?.click();
                    }}
                  >
                    <Paperclip size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
                    <span className="zbComposerMenuText">
                      <strong>Add files</strong>
                    </span>
                  </button>

                  <div className="zbComposerMenuDivider" />
                  <div className="zbComposerMenuSection">Modes (or type /)</div>

                  {MODES.filter((m) => m.id !== "compact").map((m) => (
                    <button
                      key={m.id}
                      type="button"
                      role="menuitem"
                      className="zbComposerMenuItem"
                      onClick={() => {
                        const nextChip = assistantSelectedModeChip === m.id ? null : m.id;
                        setAssistantSelectedModeChip(nextChip === "task" ? null : nextChip);
                        onUpdateAssistant({ mode: nextChip ?? "task" });
                        setAssistantPlusMenuOpen(false);
                        assistantInputRef.current?.focus();
                      }}
                    >
                      {renderModeIcon(m.id, 14, "var(--ink-secondary)")}
                      <span className="zbComposerMenuText">
                        <strong>
                          {m.label} <code>{m.slash}</code>
                        </strong>
                      </span>
                      {assistantSelectedModeChip === m.id ? (
                        <Check size={13} style={{ color: "var(--accent)", flexShrink: 0 }} />
                      ) : null}
                    </button>
                  ))}

                  <button
                    type="button"
                    role="menuitem"
                    className="zbComposerMenuItem"
                    onClick={() => {
                      setAssistantPlusMenuOpen(false);
                      openInlineCanvasFor(
                        assistantQueueKey,
                        `${assistant.name || "Assistant"} Canvas`,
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
                </div>
              ) : null}
            </div>
            <textarea
              ref={assistantInputRef}
              className="zbComposerInput"
              rows={1}
              style={{ minHeight: 30, paddingTop: 4 }}
              placeholder={`Message ${assistant.name || "My Assistant"}, paste a screenshot (Ctrl+V), or type /…`}
              value={assistantPrompt}
              onPaste={(e) => onPasteImages(e, "assistant")}
              onClick={(e) => setAtCaret(e.currentTarget.selectionStart ?? e.currentTarget.value.length)}
              onKeyUp={(e) => setAtCaret(e.currentTarget.selectionStart ?? e.currentTarget.value.length)}
              onChange={(e) => {
                const nextVal = e.target.value;
                setAssistantPrompt(nextVal);
                setAtCaret(e.target.selectionStart ?? nextVal.length);
                setAtIndex(0);
                setAtDismissedFor(null);
                setAssistantSlashIndex(0);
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
                if (assistantSlashMatches.length > 0) {
                  if (e.key === "ArrowDown") {
                    e.preventDefault();
                    setAssistantSlashIndex((i) => (i + 1) % assistantSlashMatches.length);
                    return;
                  }
                  if (e.key === "ArrowUp") {
                    e.preventDefault();
                    setAssistantSlashIndex(
                      (i) =>
                        (i - 1 + assistantSlashMatches.length) % assistantSlashMatches.length,
                    );
                    return;
                  }
                  if (e.key === "Enter" || e.key === "Tab") {
                    e.preventDefault();
                    const chosen =
                      assistantSlashMatches[assistantSlashIndex % assistantSlashMatches.length];
                    if (chosen) {
                      if (chosen.kind === "action" && chosen.id === "canvas") {
                        openInlineCanvasFor(
                          assistantQueueKey,
                          `${assistant.name || "Assistant"} Canvas`,
                        );
                        setAssistantPrompt("");
                      } else if (chosen.kind === "command") {
                        setAssistantPrompt(`${chosen.slash} `);
                      } else {
                        onUpdateAssistant({ mode: chosen.id as ExecutionMode });
                        setAssistantSelectedModeChip(
                          chosen.id === "task" ? null : (chosen.id as ExecutionMode),
                        );
                        setAssistantPrompt("");
                      }
                      setAssistantSlashIndex(0);
                    }
                    return;
                  }
                  if (e.key === "Escape") {
                    e.preventDefault();
                    setAssistantPrompt("");
                    return;
                  }
                }
                if (e.key === "Escape" && voiceListeningTarget === "assistant") {
                  stopVoiceListening(false);
                  return;
                }
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  onSubmitAssistantPrompt();
                }
              }}
            />
            <div className="zbComposerRightBtns">
              <button
                type="button"
                className={`zbMicBtn${voiceListeningTarget === "assistant" ? " zbMicBtn--listening" : ""}`}
                aria-label={
                  voiceListeningTarget === "assistant" ? "Stop voice typing" : "Voice typing"
                }
                aria-pressed={voiceListeningTarget === "assistant"}
                title={
                  voiceListeningTarget === "assistant"
                    ? "Stop voice typing"
                    : "Voice typing (dictation)"
                }
                onClick={() => onToggleVoiceTyping("assistant")}
              >
                {voiceListeningTarget === "assistant" ? <MicOff size={15} /> : <Mic size={15} />}
              </button>
              {assistantSending ? (
                <>
                  {assistantPrompt.trim() || assistantAttachments.length > 0 ? (
                    <button
                      type="button"
                      className="zbSendCircle zbSendCircle--queue"
                      aria-label="Steer assistant"
                      title={
                        /^\/btw\b/i.test(assistantPrompt.trimStart())
                          ? "Send BTW without interrupting"
                          : "Steer assistant"
                      }
                      onClick={onSubmitAssistantPrompt}
                    >
                      <ArrowUp size={15} />
                    </button>
                  ) : null}
                  <button
                    type="button"
                    className="zbSendCircle zbSendCircle--stop"
                    aria-label="Stop response"
                    title="Stop"
                    onClick={() => onStopGeneration(assistantQueueKey)}
                  >
                    <Square size={11} fill="currentColor" />
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className="zbSendCircle"
                  aria-label="Send message to assistant"
                  title="Send"
                  disabled={!assistantPrompt.trim() && assistantAttachments.length === 0}
                  onClick={onSubmitAssistantPrompt}
                >
                  <ArrowUp size={15} />
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
