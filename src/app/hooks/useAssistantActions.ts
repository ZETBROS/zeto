import { useRef } from "react";
import type { Dispatch, MutableRefObject, SetStateAction } from "react";
import type { PendingPermanentDelete } from "../../components/ConfirmDeleteModal";
import { api } from "../../lib/api";
import { chatRegistry } from "../../lib/chatCreation";
import type {
  AssistantProfile,
  CanvasArtifact,
  ChatItem,
  HeadStateCard,
  MemoryEntry,
  PowerShellTab,
  QueuedMessageItem,
} from "../../types";
import {
  ASSISTANT_QUEUE_KEY,
  applyBtwToMessages,
  isAbortError,
  nowDateLabel,
  nowLabel,
  type BrowserCursorRequest,
  type MaActivityStatus,
  type SendMessageOptions,
  type StreamingBtwBucket,
} from "../helpers";

export interface UseAssistantActionsParams {
  readonly backendOnline: boolean;
  readonly assistant: AssistantProfile;
  readonly setAssistant: Dispatch<SetStateAction<AssistantProfile>>;
  readonly setHeadAgentMemories: Dispatch<SetStateAction<readonly MemoryEntry[]>>;
  readonly setHeadState: Dispatch<SetStateAction<HeadStateCard>>;
  readonly setChats: Dispatch<SetStateAction<readonly ChatItem[]>>;
  readonly setPsTabs: Dispatch<SetStateAction<readonly PowerShellTab[]>>;
  readonly activePsId: string;
  readonly setActivePsId: Dispatch<SetStateAction<string>>;
  readonly activeWorkspacePath: string;
  readonly canvasArtifactRef: MutableRefObject<CanvasArtifact | null>;
  readonly setAssistantSending: Dispatch<SetStateAction<boolean>>;
  readonly assistantSendingRef: MutableRefObject<boolean>;
  readonly setMaActivityStatus: Dispatch<SetStateAction<MaActivityStatus | null>>;
  readonly activeAssistantClientRunIdRef: MutableRefObject<string>;
  readonly activeAssistantStreamMsgIdRef: MutableRefObject<string>;
  readonly assistantPanelManuallyClosedRef: MutableRefObject<boolean>;
  readonly setRightOpenByThread: Dispatch<SetStateAction<Readonly<Record<string, boolean>>>>;
  readonly setAgentBrowserByThread: Dispatch<SetStateAction<Readonly<Record<string, boolean>>>>;
  readonly setBrowserCursorReq: Dispatch<SetStateAction<BrowserCursorRequest | null>>;
  readonly streamingBtwRef: MutableRefObject<Record<string, StreamingBtwBucket>>;
  readonly queuedByThreadRef: MutableRefObject<
    Readonly<Record<string, readonly QueuedMessageItem[]>>
  >;
  readonly updateThreadQueue: (
    threadKey: string,
    updater: (prev: readonly QueuedMessageItem[]) => readonly QueuedMessageItem[],
  ) => void;
  readonly inFlightAbortRef: MutableRefObject<Record<string, AbortController>>;
  readonly activeRunIdRef: MutableRefObject<Record<string, number>>;
  readonly runSeqRef: MutableRefObject<number>;
  readonly sendEphemeralBtw: (chatId: string, rawQuestion: string) => Promise<void>;
  readonly setPendingDelete: Dispatch<SetStateAction<PendingPermanentDelete | null>>;
  readonly showToast: (msg: string) => void;
}

export function useAssistantActions({
  backendOnline,
  assistant,
  setAssistant,
  setHeadAgentMemories,
  setHeadState,
  setChats,
  setPsTabs,
  activePsId,
  setActivePsId,
  activeWorkspacePath,
  canvasArtifactRef,
  setAssistantSending,
  assistantSendingRef,
  setMaActivityStatus,
  activeAssistantClientRunIdRef,
  activeAssistantStreamMsgIdRef,
  assistantPanelManuallyClosedRef,
  setRightOpenByThread,
  setAgentBrowserByThread,
  setBrowserCursorReq,
  streamingBtwRef,
  queuedByThreadRef,
  updateThreadQueue,
  inFlightAbortRef,
  activeRunIdRef,
  runSeqRef,
  sendEphemeralBtw,
  setPendingDelete,
  showToast,
}: UseAssistantActionsParams) {
  const assistantTimerRef = useRef<number | null>(null);
  const assistantPendingPatchRef = useRef<Partial<Omit<AssistantProfile, "messages">>>({});

  function handleUpdateAssistant(patch: Partial<Omit<AssistantProfile, "messages">>) {
    setAssistant((prev) => ({ ...prev, ...patch }));
    if (!backendOnline) return;
    const isTextOnly =
      (patch.name !== undefined || patch.instructions !== undefined) &&
      patch.modelId === undefined &&
      patch.reasoning === undefined &&
      patch.mode === undefined &&
      patch.permissionLevel === undefined &&
      patch.maxSubAgents === undefined &&
      patch.compactSizeTokens === undefined &&
      patch.agentCharacter === undefined;

    if (!isTextOnly) {
      if (assistantTimerRef.current !== null) {
        window.clearTimeout(assistantTimerRef.current);
        assistantTimerRef.current = null;
      }
      const merged = { ...assistantPendingPatchRef.current, ...patch };
      assistantPendingPatchRef.current = {};
      void api.assistant.update(merged).catch(() => undefined);
      return;
    }
    assistantPendingPatchRef.current = { ...assistantPendingPatchRef.current, ...patch };
    if (assistantTimerRef.current !== null) window.clearTimeout(assistantTimerRef.current);
    assistantTimerRef.current = window.setTimeout(() => {
      assistantTimerRef.current = null;
      const merged = assistantPendingPatchRef.current;
      assistantPendingPatchRef.current = {};
      void api.assistant.update(merged).catch(() => undefined);
    }, 320);
  }

  async function handleSendAssistantMessage(
    text: string,
    attachments: readonly string[],
    opts?: SendMessageOptions,
  ) {
    const btwMatch = /^\/btw(?:\s+([\s\S]+))?$/i.exec(text.trim());
    if (btwMatch && !opts?.forceImmediate) {
      void sendEphemeralBtw(ASSISTANT_QUEUE_KEY, btwMatch[1] ?? "");
      return;
    }

    // For Main Assistant, sending a message while busy steers it directly (instead of queueing).
    if (!opts?.forceImmediate && assistantSendingRef.current) {
      const existingController = inFlightAbortRef.current[ASSISTANT_QUEUE_KEY];
      if (existingController) {
        existingController.abort();
        delete inFlightAbortRef.current[ASSISTANT_QUEUE_KEY];
      }
      setAssistant((prev) => ({
        ...prev,
        messages: prev.messages.filter((m) => !m.id.startsWith("streaming-")),
      }));
      void handleSendAssistantMessage(text, attachments, {
        ...opts,
        forceImmediate: true,
      });
      return;
    }

    const stamp = nowLabel();
    if (backendOnline) {
      const runId = ++runSeqRef.current;
      const clientRunId = `ma-${Date.now()}-${runId}`;
      const controller = new AbortController();
      inFlightAbortRef.current[ASSISTANT_QUEUE_KEY] = controller;
      activeRunIdRef.current[ASSISTANT_QUEUE_KEY] = runId;
      assistantSendingRef.current = true;
      setAssistantSending(true);
      setMaActivityStatus({ phase: "thinking", label: "Working…" });
      const streamMsgId = `streaming-${Date.now()}`;
      activeAssistantClientRunIdRef.current = clientRunId;
      activeAssistantStreamMsgIdRef.current = streamMsgId;
      const userMessage = {
        id: `au-${Date.now()}`,
        role: "user" as const,
        author: "You",
        timestamp: stamp,
        text,
        ...(opts?.edited ? { edited: true } : {}),
        ...(attachments.length > 0 ? { attachments } : {}),
      };
      // Hidden placeholder only for mid-turn BTW / questions / approvals / orb status (no partial text is ever rendered).
      const initialStreamMsg = {
        id: streamMsgId,
        role: "head-agent" as const,
        author: assistant.name || "Zeto",
        timestamp: stamp,
        text: "",
        thoughtSummary: "",
        activeActivity: { kind: "thinking", label: "Working…" },
      };
      setAssistant((prev) => ({
        ...prev,
        messages: opts?.ephemeralInput
          ? [...prev.messages, initialStreamMsg]
          : [...prev.messages, userMessage, initialStreamMsg],
      }));
      try {
        const basePayload = {
          text,
          attachments,
          modelId: assistant.modelId || undefined,
          reasoningEffort: assistant.reasoning,
          permissionLevel: assistant.permissionLevel ?? "full",
          mode: assistant.mode ?? "task",
          maxSubAgents: assistant.maxSubAgents ?? 4,
          compactSizeTokens: assistant.compactSizeTokens ?? 200_000,
          agentCharacter: assistant.agentCharacter ?? "balanced",
          workspacePath: activeWorkspacePath,
          clientRunId,
          ...(opts?.ephemeralInput ? { ephemeralInput: true } : {}),
          ...(opts?.edited ? { edited: true } : {}),
          ...(opts?.voiceCall ? { voiceCall: true } : {}),
          canvas: canvasArtifactRef.current?.content
            ? {
                title: canvasArtifactRef.current.title,
                kind: canvasArtifactRef.current.kind,
                content: canvasArtifactRef.current.content,
              }
            : undefined,
        };
        const res = opts?.voiceCall
          ? await api.assistant.sendMessageStream(
              basePayload,
              {
                onToken: (delta) => {
                  opts.onCallToken?.(delta);
                },
                onActivity: (act) => {
                  if (activeRunIdRef.current[ASSISTANT_QUEUE_KEY] !== runId) return;
                  if (act.clear) {
                    setMaActivityStatus({ phase: "thinking", label: "Working…" });
                  } else if (act.label) {
                    const phase =
                      act.kind === "search" || act.kind === "browser"
                        ? "browser"
                        : act.kind === "tool" || act.kind === "command"
                          ? "tool"
                          : "thinking";
                    setMaActivityStatus({ phase, label: act.label });
                  }
                },
              },
              controller.signal,
            )
          : await api.assistant.sendMessage(basePayload, controller.signal);
        if (activeRunIdRef.current[ASSISTANT_QUEUE_KEY] === runId && res?.assistant) {
          const bucket = streamingBtwRef.current[ASSISTANT_QUEUE_KEY];
          delete streamingBtwRef.current[ASSISTANT_QUEUE_KEY];
          let finalMsgs = res.assistant.messages;
          if (bucket && (bucket.entries.length > 0 || bucket.pending.length > 0)) {
            for (const ent of bucket.entries) {
              finalMsgs = applyBtwToMessages(finalMsgs, { addEntry: ent });
            }
            for (const q of bucket.pending) {
              finalMsgs = applyBtwToMessages(finalMsgs, { addPending: q });
            }
          }
          setAssistant({ ...res.assistant, messages: finalMsgs });
          if (Array.isArray(res.memories)) {
            setHeadAgentMemories(res.memories);
          }
        }
      } catch (err) {
        if (isAbortError(controller.signal, err)) {
          setAssistant((prev) => ({
            ...prev,
            messages: prev.messages.filter((m) => m.id !== streamMsgId),
          }));
          return;
        }
        setAssistant((prev) => ({
          ...prev,
          messages: [
            ...prev.messages.filter((m) => m.id !== streamMsgId),
            {
              id: `aa-err-${Date.now()}`,
              role: "head-agent",
              author: prev.name || "My Assistant",
              timestamp: nowLabel(),
              isError: true,
              text: err instanceof Error ? err.message : "Request failed",
            },
          ],
        }));
      } finally {
        const isCurrentRun = activeRunIdRef.current[ASSISTANT_QUEUE_KEY] === runId;
        if (isCurrentRun) {
          if (opts?.voiceCall) {
            opts.onCallFinish?.();
          }
          setAgentBrowserByThread((prev) => (prev.assistant ? { ...prev, assistant: false } : prev));
          setBrowserCursorReq(null);
          activeAssistantClientRunIdRef.current = "";
          activeAssistantStreamMsgIdRef.current = "";
          setMaActivityStatus(null);
          assistantSendingRef.current = false;
          setAssistantSending(false);
          const pending = queuedByThreadRef.current[ASSISTANT_QUEUE_KEY] ?? [];
          if (pending.length > 0) {
            const [nextItem, ...rest] = pending;
            updateThreadQueue(ASSISTANT_QUEUE_KEY, () => rest);
            window.setTimeout(() => {
              void handleSendAssistantMessage(nextItem.text, nextItem.attachments, {
                forceImmediate: true,
              });
            }, 0);
          }
        }
      }
      return;
    }

    setAssistant((prev) => ({
      ...prev,
      messages: [
        ...prev.messages,
        {
          id: `au-${Date.now()}`,
          role: "user",
          author: "You",
          timestamp: stamp,
          text,
          ...(attachments.length > 0 ? { attachments } : {}),
        },
        {
          id: `aa-${Date.now() + 1}`,
          role: "head-agent",
          author: prev.name || "My Assistant",
          timestamp: stamp,
          text: "Local Zeto backend is offline. Restart the app or check backend status for live Assistant responses.",
        },
      ],
    }));
  }

  async function handleDecideAssistantApproval(
    messageId: string,
    decision: "approved" | "denied",
    approvalId?: string,
  ) {
    if (backendOnline) {
      try {
        const res = await api.assistant.decideApproval(messageId, {
          decision,
          ...(approvalId ? { approvalId } : {}),
          tabId: activePsId,
        });
        setAssistant(res.assistant);
        if (res.subAgent) {
          showToast(`Created agent: ${res.subAgent.name}`);
          if (!assistantPanelManuallyClosedRef.current) {
            setRightOpenByThread((prev) => ({ ...prev, assistant: true }));
          }
          void api.chats
            .list()
            .then((r) => {
              if (Array.isArray(r.chats)) {
                const listed = r.chats;
                setChats((prev) => chatRegistry.mergeChats(prev, listed));
              }
            })
            .catch(() => undefined);
        } else if (decision === "denied") {
          showToast("Request denied");
        }
        if (res.psResult?.tab) {
          const updatedTab = res.psResult.tab;
          setPsTabs((prev) => prev.map((t) => (t.id === updatedTab.id ? updatedTab : t)));
          setActivePsId(updatedTab.id);
        }
        return;
      } catch (err) {
        showToast(err instanceof Error ? err.message : "Approval failed");
        return;
      }
    }
    setAssistant((prev) => ({
      ...prev,
      messages: prev.messages.map((m) => {
        if (m.id !== messageId) return m;
        if (m.approvals && m.approvals.length > 0) {
          const remaining = m.approvals.filter((a) => (approvalId ? a.id !== approvalId : false));
          return {
            ...m,
            approvals: remaining.length > 0 ? remaining : undefined,
          };
        }
        if (m.approval && (!approvalId || m.approval.id === approvalId)) {
          return { ...m, approval: undefined };
        }
        return m;
      }),
    }));
  }

  async function handleDeleteHeadMemory(memoryId: string) {
    setHeadAgentMemories((prev) => prev.filter((m) => m.id !== memoryId));
    if (backendOnline) {
      try {
        const res = await api.assistant.deleteMemory(memoryId);
        setHeadAgentMemories(res.memories);
      } catch {
        // ignore
      }
    }
  }

  async function handleEditHeadMemory(
    tier: "user_profile" | "preference" | "episodic",
    instruction: string,
  ): Promise<string> {
    if (backendOnline) {
      const res = await api.assistant.editMemory({ tier, instruction });
      setHeadAgentMemories(res.memories);
      return res.summary;
    }
    const label =
      tier === "user_profile" ? "Profile" : tier === "preference" ? "Preference" : "Episodic";
    setHeadAgentMemories((prev) => [
      {
        id: `ham-${Date.now()}`,
        tier,
        title: `${label} Update`,
        content: instruction,
        pinned: tier !== "episodic",
        updatedAt: nowDateLabel(),
      },
      ...prev,
    ]);
    return `Updated ${label} memory.`;
  }

  async function handleEditAndResendAssistantMessage(messageId: string, nextText: string) {
    const trimmed = nextText.trim();
    if (!trimmed) return;
    const idx = assistant.messages.findIndex((m) => m.id === messageId);
    if (idx === -1) return;
    const existingController = inFlightAbortRef.current[ASSISTANT_QUEUE_KEY];
    if (existingController) {
      existingController.abort();
      delete inFlightAbortRef.current[ASSISTANT_QUEUE_KEY];
    }
    const origAttachments = assistant.messages[idx].attachments ?? [];
    const prefix = assistant.messages.slice(0, idx);
    setAssistant((prev) => ({ ...prev, messages: prefix }));
    void handleSendAssistantMessage(trimmed, origAttachments, {
      forceImmediate: true,
      edited: true,
    });
  }

  const handleRequestEraseAssistantContext = () => {
    const label = assistant.name || "Zeto";
    setPendingDelete({
      title: "Erase assistant context?",
      targetName: label,
      warning:
        "This will permanently clear all conversation messages and the active state card for your assistant. Your saved memories (Profile, Preference, Episodic), timers/schedules, and agent chats under Agents will NOT be deleted.",
      confirmLabel: "Erase context",
      onConfirm: async () => {
        const existingController = inFlightAbortRef.current[ASSISTANT_QUEUE_KEY];
        if (existingController) {
          existingController.abort();
          delete inFlightAbortRef.current[ASSISTANT_QUEUE_KEY];
        }
        activeRunIdRef.current[ASSISTANT_QUEUE_KEY] = ++runSeqRef.current;
        activeAssistantClientRunIdRef.current = "";
        activeAssistantStreamMsgIdRef.current = "";
        delete streamingBtwRef.current[ASSISTANT_QUEUE_KEY];
        assistantSendingRef.current = false;
        setAssistantSending(false);
        setMaActivityStatus(null);
        try {
          if (backendOnline) {
            const res = await api.assistant.clearContext();
            if (res.ok && res.assistant) {
              setAssistant(res.assistant);
              if (Array.isArray(res.memories)) setHeadAgentMemories(res.memories);
              if (res.headState) setHeadState(res.headState);
            }
          } else {
            setAssistant((prev) => ({ ...prev, messages: [] }));
            setHeadState({ northStar: "", decisions: [], checklist: [], updatedAt: "" });
          }
          showToast("Assistant context erased (memories kept)");
        } catch {
          showToast("Could not erase assistant context");
        }
      },
    });
  };

  return {
    handleUpdateAssistant,
    handleSendAssistantMessage,
    handleDecideAssistantApproval,
    handleDeleteHeadMemory,
    handleEditHeadMemory,
    handleEditAndResendAssistantMessage,
    handleRequestEraseAssistantContext,
  };
}
