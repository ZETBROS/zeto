import { useCallback, useRef, useState } from "react";
import type { Dispatch, MutableRefObject, SetStateAction } from "react";
import { ApiError, api } from "../../lib/api";
import type {
  AssistantProfile,
  BtwEntry,
  ChatItem,
  PowerShellTab,
  QueuedMessageItem,
  UserQuestionAnswer,
  UserQuestionPrompt,
} from "../../types";
import {
  ASSISTANT_QUEUE_KEY,
  applyBtwToMessages,
  removeUserQuestionsInMessages,
  resolveUserQuestionInMessages,
  type BtwMessageOp,
  type SendMessageOptions,
  type StreamingBtwBucket,
  type UserQuestionExtra,
} from "../helpers";

export interface UseChatInteractionsParams {
  readonly backendOnline: boolean;
  readonly chats: readonly ChatItem[];
  readonly setChats: Dispatch<SetStateAction<readonly ChatItem[]>>;
  readonly assistant: AssistantProfile;
  readonly setAssistant: Dispatch<SetStateAction<AssistantProfile>>;
  readonly setPsTabs: Dispatch<SetStateAction<readonly PowerShellTab[]>>;
  readonly activePsId: string;
  readonly setActivePsId: Dispatch<SetStateAction<string>>;
  readonly activeWorkspacePath: string;
  readonly sendingChatIdRef: MutableRefObject<string | null>;
  readonly assistantSendingRef: MutableRefObject<boolean>;
  readonly streamingBtwRef: MutableRefObject<Record<string, StreamingBtwBucket>>;
  readonly inFlightAbortRef: MutableRefObject<Record<string, AbortController>>;
  readonly showToast: (msg: string) => void;
  readonly chatSendRef: MutableRefObject<
    (
      chatId: string,
      text: string,
      attachments: readonly string[],
      opts?: SendMessageOptions,
    ) => Promise<void>
  >;
  readonly assistantSendRef: MutableRefObject<
    (text: string, attachments: readonly string[], opts?: SendMessageOptions) => Promise<void>
  >;
}

export function useChatInteractions({
  backendOnline,
  chats,
  setChats,
  assistant,
  setAssistant,
  setPsTabs,
  activePsId,
  setActivePsId,
  activeWorkspacePath,
  sendingChatIdRef,
  assistantSendingRef,
  streamingBtwRef,
  inFlightAbortRef,
  showToast,
  chatSendRef,
  assistantSendRef,
}: UseChatInteractionsParams) {
  // ── Thread message queues ──────────────────────────────────────────────────
  const [queuedByThread, setQueuedByThread] = useState<
    Readonly<Record<string, readonly QueuedMessageItem[]>>
  >({});
  const queuedByThreadRef = useRef<Readonly<Record<string, readonly QueuedMessageItem[]>>>({});

  const updateThreadQueue = useCallback(
    (
      threadKey: string,
      updater: (prev: readonly QueuedMessageItem[]) => readonly QueuedMessageItem[],
    ) => {
      setQueuedByThread((prev) => {
        const cur = prev[threadKey] ?? [];
        const nextItems = updater(cur);
        const nextMap =
          nextItems.length > 0
            ? { ...prev, [threadKey]: nextItems }
            : (() => {
                const copy = { ...prev };
                delete copy[threadKey];
                return copy;
              })();
        queuedByThreadRef.current = nextMap;
        return nextMap;
      });
    },
    [],
  );

  const handleEditQueuedMessage = useCallback(
    (threadKey: string, itemId: string, nextText: string) => {
      updateThreadQueue(threadKey, (prev) =>
        prev.map((q) => (q.id === itemId ? { ...q, text: nextText } : q)),
      );
    },
    [updateThreadQueue],
  );

  const handleDeleteQueuedMessage = useCallback(
    (threadKey: string, itemId: string) => {
      updateThreadQueue(threadKey, (prev) => prev.filter((q) => q.id !== itemId));
    },
    [updateThreadQueue],
  );

  const handleReorderQueuedMessages = useCallback(
    (threadKey: string, fromIndex: number, toIndex: number) => {
      updateThreadQueue(threadKey, (prev) => {
        if (
          fromIndex < 0 ||
          toIndex < 0 ||
          fromIndex >= prev.length ||
          toIndex >= prev.length ||
          fromIndex === toIndex
        ) {
          return prev;
        }
        const copy = [...prev];
        const [moved] = copy.splice(fromIndex, 1);
        copy.splice(toIndex, 0, moved);
        return copy;
      });
    },
    [updateThreadQueue],
  );

  // ── Ephemeral /btw helpers ─────────────────────────────────────────────────
  function preserveStreamingBtw(sourceKey: string, finalChat: ChatItem): ChatItem {
    const bucket = streamingBtwRef.current[sourceKey];
    delete streamingBtwRef.current[sourceKey];
    if (!bucket || (bucket.entries.length === 0 && bucket.pending.length === 0)) {
      return finalChat;
    }
    if (bucket.pending.length > 0 && sourceKey !== finalChat.id) {
      streamingBtwRef.current[finalChat.id] = {
        entries: [],
        pending: [...bucket.pending],
      };
    }
    let msgs = finalChat.messages;
    for (const entry of bucket.entries) {
      msgs = applyBtwToMessages(msgs, { addEntry: entry });
    }
    for (const q of bucket.pending) {
      msgs = applyBtwToMessages(msgs, { addPending: q });
    }
    return msgs === finalChat.messages ? finalChat : { ...finalChat, messages: msgs };
  }

  async function sendEphemeralBtw(chatId: string, rawQuestion: string) {
    const question = rawQuestion.trim();
    if (!question) {
      showToast("Type a question after /btw (e.g. /btw which file has routes?)");
      return;
    }
    if (!backendOnline) {
      showToast("Backend offline — cannot answer BTW");
      return;
    }
    const isAssistant = chatId === ASSISTANT_QUEUE_KEY || chatId === "head-assistant";
    const sourceChat = chats.find((c) => c.id === chatId);

    const recordPending = (key: string) => {
      const bucket = streamingBtwRef.current[key] ?? { entries: [], pending: [] };
      bucket.pending = [...bucket.pending, question];
      streamingBtwRef.current[key] = bucket;
    };
    const clearPending = (key: string, entry?: BtwEntry) => {
      const bucket = streamingBtwRef.current[key];
      if (!bucket) return;
      const idx = bucket.pending.indexOf(question);
      if (idx !== -1) bucket.pending.splice(idx, 1);
      if (entry && !bucket.entries.some((e) => e.id === entry.id)) {
        bucket.entries.push(entry);
      }
      if (bucket.pending.length === 0 && bucket.entries.length === 0) {
        delete streamingBtwRef.current[key];
      }
    };

    const applyToChat = (op: BtwMessageOp) => {
      if (isAssistant) {
        setAssistant((prev) => ({ ...prev, messages: applyBtwToMessages(prev.messages, op) }));
      } else {
        setChats((prev) =>
          prev.map((c) =>
            c.id === chatId ? { ...c, messages: applyBtwToMessages(c.messages, op) } : c,
          ),
        );
      }
    };

    recordPending(chatId);
    applyToChat({ addPending: question });

    try {
      const res = isAssistant
        ? await api.assistant.sendBtw(question, {
            modelId: assistant.modelId,
            workspacePath: activeWorkspacePath,
          })
        : await api.chats.sendBtw(chatId, question, {
            modelId: sourceChat?.modelId,
            workspacePath: sourceChat?.workspacePath,
          });
      if (res.queued || !res.entry) {
        return;
      }
      clearPending(chatId, res.entry);
      applyToChat({ removePending: question, addEntry: res.entry });
    } catch (err) {
      clearPending(chatId);
      applyToChat({ removePending: question });
      showToast(err instanceof Error ? err.message : "Failed to answer BTW");
    }
  }

  function handleBtwQueuedMessage(threadKey: string, itemId: string) {
    const list = queuedByThreadRef.current[threadKey] ?? [];
    const target = list.find((q) => q.id === itemId);
    if (!target) return;
    updateThreadQueue(threadKey, (prev) => prev.filter((q) => q.id !== itemId));
    const cleaned = target.text.trim().replace(/^\/btw\s+/i, "").trim();
    if (!cleaned) return;
    void sendEphemeralBtw(threadKey, cleaned);
  }

  function handleSteerQueuedMessage(threadKey: string, itemId: string) {
    const list = queuedByThreadRef.current[threadKey] ?? [];
    const target = list.find((q) => q.id === itemId);
    if (!target) return;
    updateThreadQueue(threadKey, (prev) => prev.filter((q) => q.id !== itemId));
    const existingController = inFlightAbortRef.current[threadKey];
    if (existingController) {
      existingController.abort();
      delete inFlightAbortRef.current[threadKey];
    }
    if (threadKey === ASSISTANT_QUEUE_KEY) {
      void assistantSendRef.current(target.text, target.attachments, {
        forceImmediate: true,
      });
    } else {
      void chatSendRef.current(threadKey, target.text, target.attachments, {
        forceImmediate: true,
      });
    }
  }

  // ── Approvals & user questions ─────────────────────────────────────────────
  async function handleDecideApproval(
    chatId: string,
    messageId: string,
    decision: "approved" | "denied",
  ) {
    if (backendOnline) {
      try {
        const res = await api.chats.decideApproval(chatId, messageId, {
          decision,
          tabId: activePsId,
        });
        setChats((prev) => prev.map((c) => (c.id === chatId ? res.chat : c)));
        if (res.psResult?.tab) {
          const updatedTab = res.psResult.tab;
          setPsTabs((prev) => prev.map((t) => (t.id === updatedTab.id ? updatedTab : t)));
          setActivePsId(updatedTab.id);
        }
        return;
      } catch (err) {
        showToast(err instanceof Error ? err.message : "Approval action failed");
        return;
      }
    }

    setChats((prev) =>
      prev.map((c) =>
        c.id === chatId
          ? {
              ...c,
              status: "idle",
              messages: c.messages.map((m) =>
                m.id === messageId && m.approval
                  ? { ...m, approval: { ...m.approval, status: decision } }
                  : m,
              ),
            }
          : c,
      ),
    );
  }

  async function handleAnswerQuestion(
    chatId: string,
    questionId: string,
    payload: { readonly answers?: readonly UserQuestionAnswer[]; readonly skipped?: boolean },
  ) {
    if (!backendOnline) {
      showToast("Backend offline — cannot send answer");
      return;
    }
    const isAssistant = chatId === ASSISTANT_QUEUE_KEY || chatId === "head-assistant";
    const sourceChat = isAssistant ? null : chats.find((c) => c.id === chatId);
    const sourceMessages = isAssistant ? assistant.messages : sourceChat?.messages ?? [];
    const existingPrompt = sourceMessages
      .flatMap((m) => m.userQuestions ?? [])
      .find((q) => q.id === questionId);
    const isFinalIdle =
      existingPrompt?.kind !== "mid" &&
      (isAssistant ? !assistantSendingRef.current : sendingChatIdRef.current !== chatId);
    const optimisticStatus: UserQuestionPrompt["status"] = payload.skipped ? "skipped" : "answered";
    const applyPatch = (status: UserQuestionPrompt["status"], extra?: UserQuestionExtra) => {
      const targetAnswers = status === "pending" ? undefined : payload.answers;
      if (isAssistant) {
        setAssistant((prev) => ({
          ...prev,
          messages: resolveUserQuestionInMessages(prev.messages, questionId, status, targetAnswers, extra),
        }));
        return;
      }
      setChats((prev) =>
        prev.map((c) =>
          c.id === chatId
            ? {
                ...c,
                messages: resolveUserQuestionInMessages(
                  c.messages,
                  questionId,
                  status,
                  targetAnswers,
                  extra,
                ),
              }
            : c,
        ),
      );
    };

    applyPatch(optimisticStatus, { ephemeralPending: !payload.skipped && !isFinalIdle });

    try {
      const res = isAssistant
        ? await api.assistant.answerQuestion(questionId, {
            ...payload,
            ...(assistant.modelId ? { modelId: assistant.modelId } : {}),
          })
        : await api.chats.answerQuestion(chatId, questionId, {
            ...payload,
            ...(sourceChat?.modelId ? { modelId: sourceChat.modelId } : {}),
          });
      applyPatch(res.status, {
        ephemeralPending: false,
        deliveredToActive: res.deliveredToActive,
        ...(res.ephemeralReply ? { ephemeralReply: res.ephemeralReply } : {}),
        ...(res.ephemeralModelId ? { ephemeralModelId: res.ephemeralModelId } : {}),
        ...(res.followupText ? { followupText: res.followupText } : {}),
      });
      if (res.deliveredToActive) {
        // Inline question card already reflects answered/skipped state.
      } else if (res.wakeAgent && !payload.skipped && res.followupText) {
        if (isAssistant) {
          void assistantSendRef.current(
            `[User Answered Your Question]\n${res.followupText}`,
            [],
            { forceImmediate: false, ephemeralInput: true },
          );
        } else {
          void chatSendRef.current(
            chatId,
            `[User Answered Your Question]\n${res.followupText}`,
            [],
            { forceImmediate: false, ephemeralInput: true },
          );
        }
      }
    } catch (err) {
      if (existingPrompt?.kind === "mid" && err instanceof ApiError && err.status === 404) {
        if (isAssistant) {
          setAssistant((prev) => ({
            ...prev,
            messages: removeUserQuestionsInMessages(prev.messages, [questionId]),
          }));
          return;
        }
        setChats((prev) =>
          prev.map((c) =>
            c.id === chatId
              ? { ...c, messages: removeUserQuestionsInMessages(c.messages, [questionId]) }
              : c,
          ),
        );
        return;
      }
      applyPatch("pending", { ephemeralPending: false });
      showToast(err instanceof Error ? err.message : "Failed to submit answer");
    }
  }

  return {
    queuedByThread,
    queuedByThreadRef,
    updateThreadQueue,
    handleEditQueuedMessage,
    handleDeleteQueuedMessage,
    handleReorderQueuedMessages,
    handleBtwQueuedMessage,
    handleSteerQueuedMessage,
    preserveStreamingBtw,
    sendEphemeralBtw,
    handleDecideApproval,
    handleAnswerQuestion,
  };
}
