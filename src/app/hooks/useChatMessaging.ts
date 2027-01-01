import { useRef, type Dispatch, type MutableRefObject, type SetStateAction } from "react";
import { api } from "../../lib/api";
import {
  chatCreatePayload,
  chatRegistry,
  isDefaultChatTitle,
  mergeCreatedChat,
} from "../../lib/chatCreation";
import type {
  AssistantProfile,
  CanvasArtifact,
  ChatItem,
  PowerShellTab,
  QueuedMessageItem,
  RightDeckMode,
} from "../../types";
import {
  ASSISTANT_QUEUE_KEY,
  approxTokens,
  finalizeStoppedMessages,
  isAbortError,
  nowLabel,
  removeUserQuestionsInMessages,
  resolveUserQuestionInMessages,
  upsertSubAgentInMessages,
  upsertUserQuestionInMessages,
  type BrowserCursorRequest,
  type BrowserRefreshRequest,
  type MaActivityStatus,
  type SendMessageOptions,
  type StreamingBtwBucket,
  type WorkItemKind,
} from "../helpers";

export interface UseChatMessagingParams {
  readonly backendOnline: boolean;
  readonly chats: readonly ChatItem[];
  readonly setChats: Dispatch<SetStateAction<readonly ChatItem[]>>;
  readonly setAssistant: Dispatch<SetStateAction<AssistantProfile>>;
  readonly setPsTabs: Dispatch<SetStateAction<readonly PowerShellTab[]>>;
  readonly browserHeadlessRef: MutableRefObject<boolean>;
  readonly canvasArtifactRef: MutableRefObject<CanvasArtifact | null>;
  readonly setRightCollapsed: (next: boolean | ((prev: boolean) => boolean)) => void;
  readonly setRightDeckMode: Dispatch<SetStateAction<RightDeckMode>>;
  readonly setBrowserRefreshReq: Dispatch<SetStateAction<BrowserRefreshRequest | null>>;
  readonly browserRefreshSeqRef: MutableRefObject<number>;
  readonly navNewTabOpenedRef: MutableRefObject<boolean>;
  readonly setAgentBrowserByThread: Dispatch<SetStateAction<Readonly<Record<string, boolean>>>>;
  readonly setBrowserCursorReq: Dispatch<SetStateAction<BrowserCursorRequest | null>>;
  readonly browserCursorSeqRef: MutableRefObject<number>;
  readonly releaseBrowserForThread: (...keys: readonly (string | null | undefined)[]) => void;
  readonly setMaActivityStatus: Dispatch<SetStateAction<MaActivityStatus | null>>;
  readonly activeAssistantClientRunIdRef: MutableRefObject<string>;
  readonly activeAssistantStreamMsgIdRef: MutableRefObject<string>;
  readonly assistantSendingRef: MutableRefObject<boolean>;
  readonly setAssistantSending: Dispatch<SetStateAction<boolean>>;
  readonly streamingBtwRef: MutableRefObject<Record<string, StreamingBtwBucket>>;
  readonly sendingChatIdRef: MutableRefObject<string | null>;
  readonly setSendingChatId: Dispatch<SetStateAction<string | null>>;
  readonly inFlightAbortRef: MutableRefObject<Record<string, AbortController>>;
  readonly activeRunIdRef: MutableRefObject<Record<string, number>>;
  readonly runSeqRef: MutableRefObject<number>;
  readonly queuedByThreadRef: MutableRefObject<
    Readonly<Record<string, readonly QueuedMessageItem[]>>
  >;
  readonly updateThreadQueue: (
    threadKey: string,
    updater: (prev: readonly QueuedMessageItem[]) => readonly QueuedMessageItem[],
  ) => void;
  readonly preserveStreamingBtw: (sourceKey: string, finalChat: ChatItem) => ChatItem;
  readonly sendEphemeralBtw: (chatId: string, rawQuestion: string) => Promise<void>;
  readonly refreshWorkItems: (kind: WorkItemKind) => Promise<void>;
  readonly refreshGitForWorkspace: (wsPath: string, force?: boolean) => Promise<void>;
  readonly showToast: (msg: string) => void;
}

function titleFromText(text: string): string {
  const clean = text.trim().slice(0, 44) || "Chat";
  return clean.charAt(0).toUpperCase() + clean.slice(1);
}

export function useChatMessaging({
  backendOnline,
  chats,
  setChats,
  setAssistant,
  setPsTabs,
  browserHeadlessRef,
  canvasArtifactRef,
  setRightCollapsed,
  setRightDeckMode,
  setBrowserRefreshReq,
  browserRefreshSeqRef,
  navNewTabOpenedRef,
  setAgentBrowserByThread,
  setBrowserCursorReq,
  browserCursorSeqRef,
  releaseBrowserForThread,
  setMaActivityStatus,
  activeAssistantClientRunIdRef,
  activeAssistantStreamMsgIdRef,
  assistantSendingRef,
  setAssistantSending,
  streamingBtwRef,
  sendingChatIdRef,
  setSendingChatId,
  inFlightAbortRef,
  activeRunIdRef,
  runSeqRef,
  queuedByThreadRef,
  updateThreadQueue,
  preserveStreamingBtw,
  sendEphemeralBtw,
  refreshWorkItems,
  refreshGitForWorkspace,
  showToast,
}: UseChatMessagingParams) {
  const compactingChatIdsRef = useRef<Set<string>>(new Set());
  // ── Shared SSE callback builder for chats ──────────────────────────────────
  function createChatStreamCallbacks(
    threadKey: string,
    streamMsgId: string,
    workspacePath: string,
    updateTarget: (updater: (chat: ChatItem) => ChatItem) => void,
  ): Parameters<typeof api.chats.sendMessageStream>[2] {
    return {
      onThinking: (delta) => {
        const now = Date.now();
        updateTarget((c) => ({
          ...c,
          messages: c.messages.map((m) => {
            if (m.id !== streamMsgId) return m;
            const nextThought = `${m.thoughtSummary ?? ""}${delta}`;
            const prevSteps = m.steps ?? [];
            const lastStep = prevSteps[prevSteps.length - 1];
            const nextSteps =
              lastStep && lastStep.kind === "thought"
                ? [
                    ...prevSteps.slice(0, -1),
                    {
                      ...lastStep,
                      detail: `${lastStep.detail ?? ""}${delta}`,
                    },
                  ]
                : [
                    ...prevSteps,
                    {
                      id: `thought-${now}-${prevSteps.length}`,
                      kind: "thought" as const,
                      label: "Thinking",
                      detail: delta,
                      startedAtMs: now,
                    },
                  ];
            return {
              ...m,
              thoughtSummary: nextThought,
              thinkingTokens: approxTokens(nextThought),
              steps: nextSteps,
            };
          }),
        }));
      },
      onToken: (delta) => {
        const now = Date.now();
        updateTarget((c) => ({
          ...c,
          messages: c.messages.map((m) => {
            if (m.id !== streamMsgId) return m;
            const nextText = `${m.text}${delta}`;
            return {
              ...m,
              text: nextText,
              activeActivity: null,
              answerTokens: approxTokens(nextText),
              answerStartedAt: m.answerStartedAt ?? now,
              thinkingDurationMs:
                m.thinkingDurationMs ??
                (m.thinkingStartedAt ? Math.max(0, now - m.thinkingStartedAt) : undefined),
            };
          }),
        }));
      },
      onTitle: (title) => {
        updateTarget((c) => ({ ...c, title }));
      },
      onActivity: (activity) => {
        const isClosingBrowser =
          Boolean(activity.closing) || Boolean(activity.label?.startsWith("Closing browser"));
        if (!activity.clear && activity.kind === "browser" && !isClosingBrowser) {
          const isHeadless = activity.headless === true || (activity.openPanel === undefined && browserHeadlessRef.current);
          if (!isHeadless) {
            setRightCollapsed(false);
            setRightDeckMode("browser");
            setAgentBrowserByThread((prev) => ({ ...prev, [threadKey]: true }));
            if (activity.url && activity.url !== "page") {
              if (activity.newTab) navNewTabOpenedRef.current = true;
              setBrowserRefreshReq({ seq: ++browserRefreshSeqRef.current, url: activity.url, newTab: Boolean(activity.newTab) });
            }
            if (activity.cursor) {
              setBrowserCursorReq({ seq: ++browserCursorSeqRef.current, ...activity.cursor, label: activity.cursor.label ?? activity.label ?? null });
            }
          }
        }
        updateTarget((c) => ({
          ...c,
          messages: c.messages.map((m) =>
            m.id === streamMsgId
              ? {
                  ...m,
                  activeActivity:
                    activity.clear || !activity.label
                      ? null
                      : {
                          kind: activity.kind,
                          label: activity.label,
                          ...(activity.command ? { command: activity.command } : {}),
                          ...(activity.cwd ? { cwd: activity.cwd } : {}),
                          ...(activity.file ? { file: activity.file } : {}),
                        },
                }
              : m,
          ),
        }));
      },
      onStep: (step) => {
        if (step.kind === "thought") {
          return;
        }
        if (step.sync) void refreshWorkItems(step.sync);
        if ((step.kind === "edit" || step.vaultChanged) && backendOnline && workspacePath) {
          void refreshGitForWorkspace(workspacePath, true);
          window.dispatchEvent(new CustomEvent("zeto:fs-changed", { detail: { workspacePath } }));
        }
        if (step.kind === "command" && backendOnline) {
          void api.powershell
            .listTabs()
            .then((res) => {
              if (Array.isArray(res.tabs) && res.tabs.length > 0) {
                setPsTabs(res.tabs);
              }
            })
            .catch(() => undefined);
        }
        if (step.chatMode) {
          const nextMode = step.chatMode;
          updateTarget((c) => ({ ...c, mode: nextMode }));
        }
        if (step.closeBrowser) {
          setAgentBrowserByThread((prev) => ({ ...prev, [threadKey]: false }));
          setBrowserCursorReq(null);
          navNewTabOpenedRef.current = false;
          setBrowserRefreshReq({
            seq: ++browserRefreshSeqRef.current,
            closeBrowser: true,
            allTabs: step.allTabs !== false,
          });
        } else if (step.kind === "browser") {
          const isHeadless =
            step.headless === true ||
            (step.openPanel === undefined && browserHeadlessRef.current);
          if (!isHeadless) {
            setRightCollapsed(false);
            setRightDeckMode("browser");
            if (step.cursor) {
              setBrowserCursorReq({
                seq: ++browserCursorSeqRef.current,
                ...step.cursor,
                label: step.cursor.label ?? step.label ?? null,
              });
            }
            const skipDupNewTab = Boolean(step.newTab) && navNewTabOpenedRef.current;
            if (skipDupNewTab) navNewTabOpenedRef.current = false;
            setBrowserRefreshReq({
              seq: ++browserRefreshSeqRef.current,
              newTab: Boolean(step.newTab) && !skipDupNewTab,
              url: step.url,
            });
          }
        }
        // Keep pendingBtw visible ("Answering…") until the actual ```btw answer block arrives
        // in msg.text (ChatContentRenderer hides each pending item as soon as its answer appears).
        updateTarget((c) => ({
          ...c,
          messages: c.messages.map((m) =>
            m.id === streamMsgId
              ? {
                  ...m,
                  ...(step.kind === "header" && step.inlineNote
                    ? { text: "", answerTokens: 0, thinkingDurationMs: undefined, answerStartedAt: undefined }
                    : {}),
                  steps: [...(m.steps ?? []), step],
                }
              : m,
          ),
        }));
      },
      onQuestion: (prompt) => {
        updateTarget((c) => ({
          ...c,
          messages: upsertUserQuestionInMessages(c.messages, streamMsgId, prompt),
        }));
      },
      onQuestionResolved: (ev) => {
        updateTarget((c) => ({
          ...c,
          messages: resolveUserQuestionInMessages(c.messages, ev.id, ev.status, ev.answers),
        }));
      },
      onQuestionsDismissed: (ids) => {
        if (ids.length === 0) return;
        updateTarget((c) => ({
          ...c,
          messages: removeUserQuestionsInMessages(c.messages, ids),
        }));
      },
      onSubAgent: (agent) => {
        if (backendOnline && workspacePath && agent.steps?.some((s) => /^(Edited |Deleted |Applied atomic patch)/i.test(s.label))) void refreshGitForWorkspace(workspacePath, true);
        updateTarget((c) => ({ ...c, messages: upsertSubAgentInMessages(c.messages, streamMsgId, agent) }));
      },
      onCompactStart: (ev) => {
        const pid = `compact-auto-${streamMsgId}`;
        updateTarget((c) => {
          if (c.messages.some((m) => m.id === pid)) return c;
          const idx = c.messages.findIndex((m) => m.id === streamMsgId);
          const pill = { id: pid, role: "system" as const, kind: "context_compacting" as const, author: "Zeto", timestamp: nowLabel(), text: ev.label || "Compacting context…", ephemeral: true };
          const next = [...c.messages];
          if (idx >= 0) next.splice(idx, 0, pill); else next.push(pill);
          return { ...c, messages: next };
        });
      },
      onCompactDone: (ev) => {
        const pid = `compact-auto-${streamMsgId}`;
        updateTarget((c) => {
          const rest = c.messages.filter((m) => m.id !== pid);
          if (!ev.marker) return { ...c, messages: rest };
          const idx = rest.findIndex((m) => m.id === streamMsgId);
          const next = [...rest];
          if (idx >= 0) next.splice(idx, 0, ev.marker); else next.push(ev.marker);
          return { ...c, messages: next };
        });
      },
      onCompactError: (ev) => {
        const pid = `compact-auto-${streamMsgId}`;
        updateTarget((c) => {
          const rest = c.messages.filter((m) => m.id !== pid);
          if (!ev.reason) return { ...c, messages: rest };
          const note = { id: `compact-note-${Date.now()}-${Math.random().toString(16).slice(2, 6)}`, role: "system" as const, kind: "context_compact_notice" as const, author: "Zeto", timestamp: nowLabel(), text: ev.reason, ephemeral: true, isError: Boolean(ev.isError) };
          const idx = rest.findIndex((m) => m.id === streamMsgId);
          const next = [...rest];
          if (idx >= 0) next.splice(idx, 0, note); else next.push(note);
          return { ...c, messages: next };
        });
      },
    };
  }

  // ── Send message ─────────────────────────────────────────────────────────
  async function handleSendMessage(
    chatId: string,
    text: string,
    attachments: readonly string[],
    opts?: SendMessageOptions,
  ) {
    // Handle /btw as an immediate, ephemeral side question (never appended to main prompt history)
    const btwMatch = /^\/btw(?:\s+([\s\S]+))?$/i.exec(text.trim());
    if (btwMatch && !opts?.forceImmediate) {
      void sendEphemeralBtw(chatId, btwMatch[1] ?? "");
      return;
    }

    // Handle /compact immediately via backend summarization (inline compacting status inside chat window)
    const compactMatch = /^\/compact(?:\s+[\s\S]*)?$/i.exec(text.trim());
    if (compactMatch && !opts?.forceImmediate) {
      const pushInlineCompactNotice = (notice: string, isErr = false) => {
        setChats((prev) =>
          prev.map((c) =>
            c.id === chatId
              ? {
                  ...c,
                  messages: [
                    ...c.messages,
                    {
                      id: `compact-note-${Date.now()}-${Math.random().toString(16).slice(2, 6)}`,
                      role: "system" as const,
                      kind: "context_compact_notice",
                      author: "Zeto",
                      timestamp: nowLabel(),
                      text: notice,
                      ephemeral: true,
                      isError: isErr,
                    },
                  ],
                }
              : c,
          ),
        );
      };
      if (compactingChatIdsRef.current.has(chatId)) {
        pushInlineCompactNotice("Context compaction is already in progress.");
        return;
      }
      if (sendingChatIdRef.current === chatId) {
        pushInlineCompactNotice("Wait for the current turn to finish before compacting.");
        return;
      }
      if (!backendOnline) {
        pushInlineCompactNotice("Backend is offline — cannot compact right now.", true);
        return;
      }
      const existingChat = chats.find((c) => c.id === chatId);
      if (!existingChat) return;
      let startIdx = 0;
      for (let i = existingChat.messages.length - 1; i >= 0; i--) {
        const k = existingChat.messages[i]?.kind;
        if (k === "context_cleared") {
          startIdx = i + 1;
          break;
        }
        if (k === "context_compacted") {
          startIdx = i;
          break;
        }
      }
      const eligibleCount = existingChat.messages
        .slice(startIdx)
        .filter((m) => !m.ephemeral && m.kind !== "context_cleared" && m.text?.trim()).length;
      if (eligibleCount < 2) {
        pushInlineCompactNotice("Need at least 2 messages to compact.");
        return;
      }
      compactingChatIdsRef.current.add(chatId);
      const pendingId = `compact-pending-${Date.now()}-${Math.random().toString(16).slice(2, 6)}`;
      setChats((prev) =>
        prev.map((c) =>
          c.id === chatId
            ? {
                ...c,
                messages: [
                  ...c.messages,
                  {
                    id: pendingId,
                    role: "system" as const,
                    kind: "context_compacting",
                    author: "Zeto",
                    timestamp: nowLabel(),
                    text: "Compacting context…",
                    ephemeral: true,
                  },
                ],
              }
            : c,
        ),
      );
      const dropPending = () =>
        setChats((prev) =>
          prev.map((c) =>
            c.id === chatId
              ? { ...c, messages: c.messages.filter((m) => m.id !== pendingId) }
              : c,
          ),
        );
      try {
        const res = await api.chats.compact(chatId);
        if (res.compacted && res.chat) {
          const updatedChat: ChatItem = { ...res.chat, messagesLoaded: true };
          setChats((prev) => prev.map((c) => (c.id === updatedChat.id ? updatedChat : c)));
        } else {
          dropPending();
          pushInlineCompactNotice(res.reason || "Nothing to compact yet.");
        }
      } catch (err) {
        dropPending();
        pushInlineCompactNotice(
          err instanceof Error ? `Compact failed: ${err.message}` : "Compact failed.",
          true,
        );
      } finally {
        compactingChatIdsRef.current.delete(chatId);
      }
      return;
    }

    if (compactingChatIdsRef.current.has(chatId)) {
      return;
    }
    // Queue message automatically when the agent is already working on this chat
    if (!opts?.forceImmediate && sendingChatIdRef.current === chatId) {
      updateThreadQueue(chatId, (prev) => [
        ...prev,
        {
          id: `q-${Date.now()}-${Math.random().toString(16).slice(2, 6)}`,
          text,
          attachments,
          createdAt: nowLabel(),
        },
      ]);
      return;
    }

    const targetChat = chats.find((c) => c.id === chatId);
    if (!targetChat) return;
    const stamp = nowLabel();
    const userMsgId = `u-${Date.now()}`;
    const userMessage = {
      id: userMsgId,
      role: "user" as const,
      author: "You",
      timestamp: stamp,
      text,
      ...(opts?.edited ? { edited: true } : {}),
      ...(attachments.length > 0 ? { attachments } : {}),
    };

    const runId = ++runSeqRef.current;
    const controller = new AbortController();
    inFlightAbortRef.current[chatId] = controller;
    activeRunIdRef.current[chatId] = runId;
    delete streamingBtwRef.current[chatId];

    if (backendOnline) {
      const streamMsgId = `streaming-${Date.now()}`;
      const initialStreamMsg = {
        id: streamMsgId,
        role: "head-agent" as const,
        author: "Zeto",
        timestamp: nowLabel(),
        text: "",
        thoughtSummary: "",
        thinkingStartedAt: Date.now(),
        thinkingTokens: 0,
        answerTokens: 0,
      };
      sendingChatIdRef.current = chatId;
      setSendingChatId(chatId);
      setChats((prev) =>
        prev.map((c) =>
          c.id === chatId
            ? {
                ...c,
                status: "running",
                messages: opts?.ephemeralInput
                  ? [...c.messages, initialStreamMsg]
                  : [...c.messages, userMessage, initialStreamMsg],
              }
            : c,
        ),
      );

      try {
        if (!(await chatRegistry.whenCreated(chatId))) {
          const prior = (opts?.messagesOverride ?? targetChat.messages).filter(
            (m) => !m.id.startsWith("streaming-"),
          );
          try {
            const res = await chatRegistry.create(chatId, () =>
              api.chats.create(chatCreatePayload(targetChat, prior)),
            );
            setChats((prev) =>
              prev.map((c) => (c.id === chatId ? mergeCreatedChat(c, targetChat, res.chat) : c)),
            );
          } catch (err) {
            if ((queuedByThreadRef.current[chatId]?.length ?? 0) > 0) {
              updateThreadQueue(chatId, () => []);
              showToast("Could not create chat — cleared queued message(s).");
            }
            throw err;
          }
        }
        if (controller.signal.aborted) return;
        const finalChat = await api.chats.sendMessageStream(
          chatId,
          {
            text,
            attachments,
            modelId: targetChat.modelId,
            reasoningEffort: targetChat.reasoningEffort,
            permissionLevel: targetChat.permissionLevel,
            mode: opts?.modeOverride ?? targetChat.mode,
            maxSubAgents: targetChat.maxSubAgents ?? 0,
            compactSizeTokens: targetChat.compactSizeTokens ?? 450_000,
            agentCharacter: targetChat.agentCharacter ?? "balanced",
            ...(targetChat.systemPrompt !== undefined ? { systemPrompt: targetChat.systemPrompt } : {}),
            ...(targetChat.memorySharing ? { memorySharing: targetChat.memorySharing } : {}),
            ...(opts?.ephemeralInput ? { ephemeralInput: true } : {}),
            ...(opts?.edited ? { edited: true } : {}),
            canvas: canvasArtifactRef.current?.content
              ? {
                  title: canvasArtifactRef.current.title,
                  kind: canvasArtifactRef.current.kind,
                  content: canvasArtifactRef.current.content,
                }
              : undefined,
          },
          createChatStreamCallbacks(chatId, streamMsgId, targetChat.workspacePath, (updater) =>
            setChats((prev) => prev.map((c) => (c.id === chatId ? updater(c) : c))),
          ),
          controller.signal,
        );
        if (finalChat && activeRunIdRef.current[chatId] === runId) {
          const mergedFinal = preserveStreamingBtw(chatId, finalChat);
          setChats((prev) => prev.map((c) => (c.id === chatId ? mergedFinal : c)));
        }
      } catch (err) {
        if (isAbortError(controller.signal, err)) {
          return;
        }
        setChats((prev) =>
          prev.map((c) =>
            c.id === chatId
              ? {
                  ...c,
                  status: "idle",
                  messages: [
                    ...c.messages.filter((m) => !m.id.startsWith("streaming-")),
                    {
                      id: `a-err-${Date.now()}`,
                      role: "head-agent",
                      author: "Zeto",
                      timestamp: nowLabel(),
                      isError: true,
                      text: err instanceof Error ? err.message : "Backend request failed",
                    },
                  ],
                }
              : c,
          ),
        );
      } finally {
        if (activeRunIdRef.current[chatId] === runId) {
          sendingChatIdRef.current = null;
          setSendingChatId((prev) => (prev === chatId ? null : prev));
          releaseBrowserForThread(chatId);
          if (targetChat.workspacePath) void refreshGitForWorkspace(targetChat.workspacePath, true);
          const pending = queuedByThreadRef.current[chatId] ?? [];
          if (pending.length > 0) {
            const [nextItem, ...rest] = pending;
            updateThreadQueue(chatId, () => rest);
            window.setTimeout(() => {
              void handleSendMessage(chatId, nextItem.text, nextItem.attachments, {
                forceImmediate: true,
              });
            }, 0);
          }
        }
      }
      return;
    }

    // Offline fallback
    const replyMsgId = `a-${Date.now() + 1}`;
    setChats((prev) =>
      prev.map((c) =>
        c.id === chatId
          ? {
              ...c,
              ...(isDefaultChatTitle(c.title) ? { title: titleFromText(text) } : {}),
              messages: [
                ...c.messages,
                {
                  id: userMsgId,
                  role: "user",
                  author: "You",
                  timestamp: stamp,
                  text,
                  ...(attachments.length > 0 ? { attachments } : {}),
                },
                {
                  id: replyMsgId,
                  role: "head-agent",
                  author: "Head Agent",
                  timestamp: stamp,
                  text: "Local Zeto backend is currently offline. Restart Zeto to enable live LLM, terminal, MCP, Browser, and Computer Skills execution.",
                },
              ],
            }
          : c,
      ),
    );
  }

  function handleStopGeneration(threadKey: string) {
    const existingController = inFlightAbortRef.current[threadKey];
    if (existingController) {
      existingController.abort();
      delete inFlightAbortRef.current[threadKey];
    }
    activeRunIdRef.current[threadKey] = ++runSeqRef.current;

    if (threadKey === ASSISTANT_QUEUE_KEY) {
      activeAssistantClientRunIdRef.current = "";
      activeAssistantStreamMsgIdRef.current = "";
      setMaActivityStatus(null);
      assistantSendingRef.current = false;
      setAssistantSending(false);
      if (backendOnline) {
        void api.assistant.stop().catch(() => undefined);
      }
      setAssistant((prev) => ({
        ...prev,
        messages: prev.messages.filter((m) => !m.id.startsWith("streaming-")),
      }));
    } else {
      sendingChatIdRef.current = null;
      setSendingChatId((prev) => (prev === threadKey ? null : prev));
      releaseBrowserForThread(threadKey);
      setChats((prev) =>
        prev.map((c) =>
          c.id === threadKey
            ? { ...c, status: "idle", messages: finalizeStoppedMessages(c.messages) }
            : c,
        ),
      );
    }
  }

  async function handleEditAndResendMessage(chatId: string, messageId: string, nextText: string) {
    const trimmed = nextText.trim();
    if (!trimmed) return;
    const target = chats.find((c) => c.id === chatId);
    if (!target) return;
    const idx = target.messages.findIndex((m) => m.id === messageId);
    if (idx === -1) return;
    const origAttachments = target.messages[idx].attachments ?? [];
    const prefix = target.messages.slice(0, idx);
    setChats((prev) =>
      prev.map((c) => (c.id === chatId ? { ...c, status: "idle", messages: prefix } : c)),
    );
    if (backendOnline) {
      try {
        await api.chats.update(chatId, { messages: prefix });
      } catch {
        // continue with resend
      }
    }
    void handleSendMessage(chatId, trimmed, origAttachments, {
      forceImmediate: true,
      edited: true,
      messagesOverride: prefix,
    });
  }

  return {
    handleSendMessage,
    handleEditAndResendMessage,
    handleStopGeneration,
  };
}
