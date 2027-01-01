import { useEffect, useRef } from "react";
import type { Dispatch, MutableRefObject, SetStateAction } from "react";
import { api, ensureApiConnection, resolveAuthenticatedUrl, type WorkflowLiveEvent } from "../../lib/api";
import type { MaActivityPhase } from "../../lib/maOrb";
import type {
  ApiProviderItem,
  AssistantProfile,
  AutomationItem,
  BackgroundRunItem,
  ChatItem,
  ExecutionMode,
  GoalItem,
  GroupieProject,
  HarnessBridgeStatus,
  HeadStateCard,
  McpServerItem,
  MemoryEntry,
  ModelCapabilityItem,
  ModelRoutingConfig,
  OAuthConnectionItem,
  PendingApproval,
  PlanItem,
  PluginItem,
  PowerShellTab,
  PrimarySection,
  ScheduleAlertItem,
  SubAgentRecord,
  TaskItem,
  ThemeMode,
  UserQuestionAnswer,
  UserQuestionPrompt,
} from "../../types";
import {
  ASSISTANT_QUEUE_KEY,
  patchSubAgentInMessages,
  removeUserQuestionsInMessages,
  resolveUserQuestionInMessages,
  upsertApprovalInMessages,
  upsertSubAgentInMessages,
  upsertUserQuestionInMessages,
  type MaActivityStatus,
  type StreamingBtwBucket,
  type WorkItemKind,
} from "../helpers";
import { chatRegistry } from "../../lib/chatCreation";

export interface UseBootstrapAndEventsParams {
  readonly isPopupWindow: boolean;
  readonly popupChatId: string | null;
  readonly backendOnline: boolean;
  readonly setBackendOnline: Dispatch<SetStateAction<boolean>>;
  readonly setHomeDir: Dispatch<SetStateAction<string>>;
  readonly setGroupies: Dispatch<SetStateAction<readonly GroupieProject[]>>;
  readonly chats: readonly ChatItem[];
  readonly setChats: Dispatch<SetStateAction<readonly ChatItem[]>>;
  readonly setSection: Dispatch<SetStateAction<PrimarySection>>;
  readonly sectionRef: MutableRefObject<PrimarySection>;
  readonly setAssistant: Dispatch<SetStateAction<AssistantProfile>>;
  readonly setHeadState: Dispatch<SetStateAction<HeadStateCard>>;
  readonly setHeadAgentMemories: Dispatch<SetStateAction<readonly MemoryEntry[]>>;
  readonly setAutomations: Dispatch<SetStateAction<readonly AutomationItem[]>>;
  readonly setBackgroundRuns: Dispatch<SetStateAction<readonly BackgroundRunItem[]>>;
  readonly setGoals: Dispatch<SetStateAction<readonly GoalItem[]>>;
  readonly setPlans: Dispatch<SetStateAction<readonly PlanItem[]>>;
  readonly setTasks: Dispatch<SetStateAction<readonly TaskItem[]>>;
  readonly setPlugins: Dispatch<SetStateAction<readonly PluginItem[]>>;
  readonly setCapabilitiesCatalog: Dispatch<SetStateAction<readonly string[]>>;
  readonly setMcpServers: Dispatch<SetStateAction<readonly McpServerItem[]>>;
  readonly setApiProviders: Dispatch<SetStateAction<readonly ApiProviderItem[]>>;
  readonly setModelCapabilities: Dispatch<SetStateAction<readonly ModelCapabilityItem[]>>;
  readonly setOAuthConnections: Dispatch<SetStateAction<readonly OAuthConnectionItem[]>>;
  readonly setRouting: Dispatch<SetStateAction<ModelRoutingConfig>>;
  readonly setPsTabs: Dispatch<SetStateAction<readonly PowerShellTab[]>>;
  readonly setActivePsId: Dispatch<SetStateAction<string>>;
  readonly setSignedIn: Dispatch<SetStateAction<boolean>>;
  readonly setNickname: Dispatch<SetStateAction<string>>;
  readonly setUserEmail: Dispatch<SetStateAction<string>>;
  readonly setTheme: Dispatch<SetStateAction<ThemeMode>>;
  readonly setBrowserHeadless: Dispatch<SetStateAction<boolean>>;
  readonly setComputerSkillEnabled: Dispatch<SetStateAction<boolean>>;
  readonly setBrowserSkillEnabled: Dispatch<SetStateAction<boolean>>;
  readonly setNotifyOnComplete: Dispatch<SetStateAction<boolean>>;
  readonly setNotifyOnApproval: Dispatch<SetStateAction<boolean>>;
  readonly setNotifySound: Dispatch<SetStateAction<boolean>>;
  readonly setAutoArchiveDays: Dispatch<SetStateAction<number | null>>;
  readonly setAutoDeleteArchivedDays: Dispatch<SetStateAction<number | null>>;
  readonly setDefaultChatSystemPrompt: Dispatch<SetStateAction<string>>;
  readonly setDefaultChatFolder: Dispatch<SetStateAction<string>>;
  readonly setHarnessBridge: Dispatch<SetStateAction<HarnessBridgeStatus | null>>;
  readonly setWorkflowSyncSeq: Dispatch<SetStateAction<number>>;
  readonly setWorkflowLiveEvent: Dispatch<SetStateAction<WorkflowLiveEvent | null>>;
  readonly setMaActivityStatus: Dispatch<SetStateAction<MaActivityStatus | null>>;
  readonly setRightOpenByThread: Dispatch<SetStateAction<Readonly<Record<string, boolean>>>>;
  readonly activeAssistantClientRunIdRef: MutableRefObject<string>;
  readonly activeAssistantStreamMsgIdRef: MutableRefObject<string>;
  readonly assistantPanelManuallyClosedRef: MutableRefObject<boolean>;
  readonly sendingChatIdRef: MutableRefObject<string | null>;
  readonly assistantSendingRef: MutableRefObject<boolean>;
  readonly streamingBtwRef: MutableRefObject<Record<string, StreamingBtwBucket>>;
  readonly refreshWorkItems: (kind: WorkItemKind) => Promise<void>;
  readonly showToast: (msg: string) => void;
  readonly wakeSendHandlersRef: MutableRefObject<{
    sendAssistant: (
      text: string,
      attachments: readonly string[],
      opts?: { readonly forceImmediate?: boolean; readonly ephemeralInput?: boolean },
    ) => Promise<void>;
    sendChat: (
      chatId: string,
      text: string,
      attachments: readonly string[],
      opts?: { readonly forceImmediate?: boolean; readonly ephemeralInput?: boolean },
    ) => Promise<void>;
  }>;
}

export function useBootstrapAndEvents({
  isPopupWindow,
  popupChatId,
  backendOnline,
  setBackendOnline,
  setHomeDir,
  setGroupies,
  chats,
  setChats,
  setSection,
  sectionRef,
  setAssistant,
  setHeadState,
  setHeadAgentMemories,
  setAutomations,
  setBackgroundRuns,
  setGoals,
  setPlans,
  setTasks,
  setPlugins,
  setCapabilitiesCatalog,
  setMcpServers,
  setApiProviders,
  setModelCapabilities,
  setOAuthConnections,
  setRouting,
  setPsTabs,
  setActivePsId,
  setSignedIn,
  setNickname,
  setUserEmail,
  setTheme,
  setBrowserHeadless,
  setComputerSkillEnabled,
  setBrowserSkillEnabled,
  setNotifyOnComplete,
  setNotifyOnApproval,
  setNotifySound,
  setAutoArchiveDays,
  setAutoDeleteArchivedDays,
  setDefaultChatSystemPrompt,
  setDefaultChatFolder,
  setHarnessBridge,
  setWorkflowSyncSeq,
  setWorkflowLiveEvent,
  setMaActivityStatus,
  setRightOpenByThread,
  activeAssistantClientRunIdRef,
  activeAssistantStreamMsgIdRef,
  assistantPanelManuallyClosedRef,
  sendingChatIdRef,
  assistantSendingRef,
  streamingBtwRef,
  refreshWorkItems,
  showToast,
  wakeSendHandlersRef,
}: UseBootstrapAndEventsParams) {
  const wokenTimerIdsRef = useRef<Set<string>>(new Set());
  const handleWakeFromTimerRef = useRef<(wake: ScheduleAlertItem) => void>(() => {});
  handleWakeFromTimerRef.current = (wake) => {
    if (!wake.id || wokenTimerIdsRef.current.has(wake.id)) return;
    const cid = wake.chatId?.trim();
    if (!cid) {
      wokenTimerIdsRef.current.add(wake.id);
      if (backendOnline) {
        void api.automations.update(wake.id, { acknowledged: true }).catch(() => undefined);
      }
      return;
    }
    const isAsst = cid === "head-assistant" || cid === ASSISTANT_QUEUE_KEY;
    const isBusy = isAsst ? assistantSendingRef.current : sendingChatIdRef.current !== null;
    if (isBusy) {
      window.setTimeout(() => {
        handleWakeFromTimerRef.current(wake);
      }, 700);
      return;
    }
    wokenTimerIdsRef.current.add(wake.id);
    const isRunOrSubWake = wake.id.startsWith("run-wake-") || wake.id.startsWith("sa-wake-");
    if (backendOnline) {
      if (isRunOrSubWake) {
        void api.wakes.ack(wake.id).catch(() => undefined);
      } else {
        void api.automations.update(wake.id, { acknowledged: true }).catch(() => undefined);
      }
    }
    const wakePrompt = isRunOrSubWake
      ? wake.message
      : `[Scheduled Timer Fired: ${wake.name}]\n${wake.message}\n\n(This timer fired automatically to wake you up — it was not shown to the user. Carry out the instruction above now, calling any needed tools, and respond to the user if appropriate.)`;
    if (isAsst) {
      void wakeSendHandlersRef.current.sendAssistant(wakePrompt, [], {
        forceImmediate: false,
        ephemeralInput: true,
      });
      return;
    }
    const exists = chats.some((c) => c.id === cid);
    if (!exists) return;
    void wakeSendHandlersRef.current.sendChat(cid, wakePrompt, [], {
      forceImmediate: false,
      ephemeralInput: true,
    });
  };

  // ── 1. HYDRATE FULL STATE FROM LOCAL RUST BACKEND ON MOUNT (WITH RETRY) ───
  useEffect(() => {
    let cancelled = false;
    let retryTimer: number | null = null;

    async function hydrate(attempt = 0) {
      await ensureApiConnection();
      const [bootRes, healthRes, bridgeRes, pluginsRes] = await Promise.allSettled([
        api.bootstrap(),
        api.health(),
        api.harnessBridgeStatus(),
        api.plugins.list(),
      ]);

      if (cancelled) return;

      if (!(bootRes.status === "fulfilled" && bootRes.value.ok)) {
        if (attempt < 15) {
          retryTimer = window.setTimeout(() => {
            void hydrate(attempt + 1);
          }, 450);
        }
        return;
      }

      if (bootRes.status === "fulfilled" && bootRes.value.ok) {
        const b = bootRes.value;
        setBackendOnline(true);
        if (typeof b.homeDir === "string" && b.homeDir.trim()) {
          setHomeDir(b.homeDir.trim());
        }
        if (Array.isArray(b.groupies)) setGroupies(b.groupies);
        if (Array.isArray(b.chats)) {
          setChats((prev) => {
            const loadedById = new Map(
              prev
                .filter((c) => c.messagesLoaded !== false && c.messages.length > 0)
                .map((c) => [c.id, c]),
            );
            const incomingChats = b.chats.map((incoming) => {
              const existing = loadedById.get(incoming.id);
              if (existing && incoming.messagesLoaded === false) {
                return { ...incoming, messages: existing.messages, messagesLoaded: true };
              }
              return incoming;
            });
            return chatRegistry.mergeChats(prev, incomingChats);
          });
          if (isPopupWindow && popupChatId) {
            setSection({ kind: "chat", chatId: popupChatId });
          } else {
            // Stay on Main Agent ("assistant") on startup; chats load lazily when clicked.
            setSection((prev) => {
              if (
                prev.kind === "chat" &&
                !chatRegistry.isKept(prev.chatId) &&
                !b.chats.some((c) => c.id === prev.chatId)
              ) {
                return { kind: "assistant" };
              }
              return prev;
            });
          }
        }
        if (b.assistant) setAssistant(b.assistant);
        if (b.headState) setHeadState(b.headState);
        const asstMems = (b.assistant as { readonly memories?: readonly MemoryEntry[] } | undefined)
          ?.memories;
        if (Array.isArray(b.headAgentMemories)) {
          setHeadAgentMemories(b.headAgentMemories);
        } else if (Array.isArray(asstMems)) {
          setHeadAgentMemories(asstMems);
        }
        if (Array.isArray(b.automations)) {
          setAutomations(b.automations);
          const nowMs = Date.now();
          const recentUnack = b.automations.filter(
            (a) =>
              a.kind === "timer" &&
              a.status === "fired" &&
              a.acknowledged === false &&
              typeof a.fireAtMs === "number" &&
              nowMs - a.fireAtMs < 5 * 60_000,
          );
          if (!isPopupWindow && recentUnack.length > 0) {
            window.setTimeout(() => {
              for (const a of recentUnack) {
                handleWakeFromTimerRef.current({
                  id: a.id,
                  name: a.name,
                  message: a.alertMessage || a.prompt || a.summary || a.name,
                  schedule: a.schedule,
                  firedAt: a.lastRun,
                  chatId: a.chatId,
                });
              }
            }, 250);
          }
        }
        if (Array.isArray(b.backgroundRuns)) setBackgroundRuns(b.backgroundRuns);
        if (!isPopupWindow && Array.isArray(b.pendingWakes) && b.pendingWakes.length > 0) {
          const wakes = b.pendingWakes;
          window.setTimeout(() => {
            for (const w of wakes) {
              handleWakeFromTimerRef.current(w);
            }
          }, 300);
        }
        if (Array.isArray(b.goals)) setGoals(b.goals);
        if (Array.isArray(b.plans)) setPlans(b.plans);
        if (Array.isArray(b.tasks)) setTasks(b.tasks);
        if (Array.isArray(b.plugins)) setPlugins(b.plugins);
        if (Array.isArray(b.mcpServers)) setMcpServers(b.mcpServers);
        if (Array.isArray(b.apiProviders) && b.apiProviders.length > 0) {
          setApiProviders(b.apiProviders);
        }
        if (Array.isArray(b.modelCapabilities) && b.modelCapabilities.length > 0) {
          setModelCapabilities(b.modelCapabilities);
        }
        if (Array.isArray(b.oauthConnections) && b.oauthConnections.length > 0) {
          setOAuthConnections(b.oauthConnections);
        }
        if (b.routing) setRouting(b.routing);
        if (Array.isArray(b.psTabs) && b.psTabs.length > 0) {
          setPsTabs(b.psTabs);
          setActivePsId((prev) => (b.psTabs.some((t) => t.id === prev) ? prev : b.psTabs[0].id));
        }
        if (b.account) {
          setSignedIn(Boolean(b.account.signedIn));
          setNickname(typeof b.account.nickname === "string" ? b.account.nickname.trim() : "");
          setUserEmail(typeof b.account.email === "string" ? b.account.email.trim() : "");
        }
        if (b.settings) {
          if (b.settings.theme === "dark" || b.settings.theme === "light") {
            setTheme(b.settings.theme);
          }
          if (typeof b.settings.browserHeadless === "boolean") {
            setBrowserHeadless(b.settings.browserHeadless);
          }
          if (!b.account && typeof b.settings.nickname === "string" && b.settings.nickname.trim()) {
            setNickname(b.settings.nickname.trim());
          }
          if (!b.account && typeof b.settings.email === "string" && b.settings.email.trim()) {
            setUserEmail(b.settings.email.trim());
          }
          if (typeof b.settings.computerSkillEnabled === "boolean") {
            setComputerSkillEnabled(b.settings.computerSkillEnabled);
          }
          if (typeof b.settings.browserSkillEnabled === "boolean") {
            setBrowserSkillEnabled(b.settings.browserSkillEnabled);
          }
          if (typeof b.settings.notifyOnComplete === "boolean") {
            setNotifyOnComplete(b.settings.notifyOnComplete);
          }
          if (typeof b.settings.notifyOnApproval === "boolean") {
            setNotifyOnApproval(b.settings.notifyOnApproval);
          }
          if (typeof b.settings.notifySound === "boolean") {
            setNotifySound(b.settings.notifySound);
          }
          if (
            b.settings.autoArchiveDays === null ||
            typeof b.settings.autoArchiveDays === "number"
          ) {
            setAutoArchiveDays(b.settings.autoArchiveDays);
          }
          if (
            b.settings.autoDeleteArchivedDays === null ||
            typeof b.settings.autoDeleteArchivedDays === "number"
          ) {
            setAutoDeleteArchivedDays(b.settings.autoDeleteArchivedDays);
          }
          if (typeof b.settings.defaultChatSystemPrompt === "string") {
            setDefaultChatSystemPrompt(b.settings.defaultChatSystemPrompt);
          }
          if (typeof b.settings.defaultChatFolder === "string") {
            const dcf = b.settings.defaultChatFolder.trim();
            setDefaultChatFolder(dcf);
            if (dcf) {
              try { window.localStorage.setItem("zeto:default-folder-configured", "1"); } catch { /* ignore */ }
            }
          }
          if (b.settings.defaultFolderConfigured === true) {
            try { window.localStorage.setItem("zeto:default-folder-configured", "1"); } catch { /* ignore */ }
          }
        }
      }

      if (healthRes.status === "fulfilled" && healthRes.value.ok) {
        setBackendOnline(true);
      }
      if (bridgeRes.status === "fulfilled") {
        setHarnessBridge(bridgeRes.value);
      }
      if (pluginsRes.status === "fulfilled" && pluginsRes.value.ok) {
        setPlugins(pluginsRes.value.plugins);
        if (Array.isArray(pluginsRes.value.capabilitiesCatalog)) {
          setCapabilitiesCatalog(pluginsRes.value.capabilitiesCatalog);
        }
      }
    }

    void hydrate();
    return () => {
      cancelled = true;
      if (retryTimer !== null) window.clearTimeout(retryTimer);
    };
  }, []);

  // Global real-time SSE events (silent timer wake-ups & auto-saved memories)
  useEffect(() => {
    if (!backendOnline) return;
    let es: EventSource | null = null;
    try {
      es = new EventSource(resolveAuthenticatedUrl("/api/events"));
      es.addEventListener("schedule_wake", (ev) => {
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly wake?: ScheduleAlertItem;
            readonly automations?: readonly AutomationItem[];
          };
          if (Array.isArray(data.automations)) {
            setAutomations(data.automations);
          }
          if (!isPopupWindow && data.wake && data.wake.id) {
            handleWakeFromTimerRef.current(data.wake);
          }
        } catch {
          // ignore malformed event
        }
      });
      es.addEventListener("background_run_updated", (ev) => {
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly runs?: readonly BackgroundRunItem[];
          };
          if (Array.isArray(data.runs)) {
            setBackgroundRuns(data.runs);
          }
        } catch {
          // ignore
        }
      });
      es.addEventListener("sub_agent_updated", (ev) => {
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly chatId?: string;
            readonly subAgent?: SubAgentRecord;
          };
          const sa = data.subAgent;
          if (!sa || !sa.id) return;
          if (data.chatId === "head-assistant") {
            setAssistant((prev) => ({ ...prev, messages: patchSubAgentInMessages(prev.messages, sa) }));
          } else if (data.chatId) {
            setChats((prev) =>
              prev.map((c) =>
                c.id === data.chatId ? { ...c, messages: patchSubAgentInMessages(c.messages, sa) } : c,
              ),
            );
          }
        } catch {
          // ignore
        }
      });
      es.addEventListener("chats_updated", (ev) => {
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly chats?: readonly ChatItem[];
          };
          if (!Array.isArray(data.chats)) return;
          const incoming = data.chats;
          const streamingId = sendingChatIdRef.current;
          setChats((prev) =>
            chatRegistry.mergeChats(
              prev,
              incoming.map((c) => {
                if (streamingId && c.id === streamingId) {
                  const existing = prev.find((p) => p.id === c.id);
                  if (existing) {
                    return { ...c, status: existing.status, messages: existing.messages };
                  }
                }
                return c;
              }),
            ),
          );
          const curSec = sectionRef.current;
          if (curSec.kind === "chat") {
            const matchedChat = incoming.find((c) => c.id === curSec.chatId);
            const gone = !matchedChat && !chatRegistry.isKept(curSec.chatId);
            if (gone || (isPopupWindow && matchedChat?.archived)) {
              if (isPopupWindow) {
                const w = window as unknown as { zetbrosWindow?: { close?: () => void } };
                if (w.zetbrosWindow?.close) w.zetbrosWindow.close();
                else window.close();
              } else {
                setSection({ kind: "assistant" });
              }
            }
          }
        } catch {
          // ignore
        }
      });
      es.addEventListener("workflows_updated", () => {
        setWorkflowSyncSeq((n) => n + 1);
      });
      es.addEventListener("workflow_execution_updated", () => {
        setWorkflowSyncSeq((n) => n + 1);
      });
      es.addEventListener("workflow_run_state", (ev) => {
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            workflowId?: string;
            executionId?: string;
            running?: boolean;
          };
          if (typeof data.workflowId === "string" && typeof data.running === "boolean") {
            setWorkflowLiveEvent({
              kind: "run",
              seq: Date.now() + Math.random(),
              workflowId: data.workflowId,
              executionId: data.executionId || "",
              running: data.running,
            });
          }
        } catch {
          // ignore malformed event
        }
      });
      es.addEventListener("workflow_node_status", (ev) => {
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            workflowId?: string;
            executionId?: string;
            nodeId?: string;
            status?: "running" | "success" | "error" | "cancelled";
            durationMs?: number;
            error?: string;
          };
          if (
            typeof data.workflowId === "string" &&
            typeof data.nodeId === "string" &&
            data.status
          ) {
            setWorkflowLiveEvent({
              kind: "node",
              seq: Date.now() + Math.random(),
              workflowId: data.workflowId,
              executionId: data.executionId || "",
              nodeId: data.nodeId,
              status: data.status,
              durationMs: data.durationMs,
              error: data.error,
            });
          }
        } catch {
          // ignore malformed event
        }
      });
      es.addEventListener("workflow_notify", (ev) => {
        if (isPopupWindow) return;
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly title?: string;
            readonly message?: string;
          };
          const msg = [data.title, data.message].filter(Boolean).join(": ");
          if (msg) showToast(msg.slice(0, 120));
        } catch {
          // ignore
        }
      });
      es.addEventListener("work_sync", (ev) => {
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly sync?: WorkItemKind;
            readonly item?: { readonly id?: string };
            readonly deletedIds?: readonly string[];
          };
          if (data.sync === "tasks" && Array.isArray(data.deletedIds) && data.deletedIds.length > 0) {
            const drop = new Set(data.deletedIds);
            setTasks((prev) => prev.filter((t) => !drop.has(t.id)));
          }
          if (data.sync && data.item && typeof data.item.id === "string") {
            const incoming = data.item;
            const upsertById = <T extends { readonly id: string }>(
              prev: readonly T[],
              next: T,
            ) =>
              prev.some((x) => x.id === next.id)
                ? prev.map((x) => (x.id === next.id ? next : x))
                : [next, ...prev];
            if (data.sync === "goals") {
              setGoals((prev) => upsertById(prev, incoming as unknown as GoalItem));
            } else if (data.sync === "plans") {
              setPlans((prev) => upsertById(prev, incoming as unknown as PlanItem));
            } else if (data.sync === "tasks") {
              setTasks((prev) => upsertById(prev, incoming as unknown as TaskItem));
            } else if (data.sync === "automations") {
              setAutomations((prev) => upsertById(prev, incoming as unknown as AutomationItem));
            }
          }
          if (data.sync) {
            void refreshWorkItems(data.sync);
          }
        } catch {
          // ignore
        }
      });
      es.addEventListener("head_state_updated", (ev) => {
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly headState?: HeadStateCard;
          };
          if (data.headState) {
            setHeadState(data.headState);
          }
        } catch {
          // ignore
        }
      });
      es.addEventListener("assistant_voice_updated", (ev) => {
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly voiceId?: string;
            readonly voiceName?: string;
          };
          if (data.voiceId) {
            setAssistant((prev) => ({ ...prev, voiceId: data.voiceId }));
            if (data.voiceName && !isPopupWindow) {
              showToast(`Zeto voice changed to ${data.voiceName}`);
            }
          }
        } catch {
          // ignore
        }
      });
      es.addEventListener("memories_updated", (ev) => {
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly memories?: readonly MemoryEntry[];
          };
          if (Array.isArray(data.memories)) {
            setHeadAgentMemories(data.memories);
          }
        } catch {
          // ignore
        }
      });
      es.addEventListener("learn_skill_created", (ev) => {
        if (isPopupWindow) return;
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly review?: { readonly name?: string };
          };
          const sname = data.review?.name || "New skill";
          showToast(`Learn Mode created "${sname}" — review in Assistant Settings`);
          void api.assistant.get().then((res) => {
            if (res.assistant) setAssistant(res.assistant);
          }).catch(() => {});
        } catch {
          // ignore
        }
      });
      es.addEventListener("assistant_call_control", (ev) => {
        if (isPopupWindow) return;
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly action?: "start" | "end";
          };
          if (data.action === "start" || data.action === "end") {
            window.dispatchEvent(
              new CustomEvent("zeto:call-control", { detail: { action: data.action } }),
            );
          }
        } catch {
          // ignore
        }
      });
      es.addEventListener("assistant_call_summary", (ev) => {
        if (isPopupWindow) return;
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly assistant?: AssistantProfile;
          };
          if (data.assistant) {
            setAssistant(data.assistant);
          }
        } catch {
          // ignore
        }
      });
      es.addEventListener("assistant_status", (ev) => {
        if (isPopupWindow) return;
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly clientRunId?: string;
            readonly phase?: MaActivityPhase;
            readonly kind?: string;
            readonly label?: string;
          };
          const activeRun = activeAssistantClientRunIdRef.current;
          if (data.clientRunId && activeRun && data.clientRunId !== activeRun) return;
          if (data.clientRunId && !activeRun) return;
          const phase = data.phase ?? "idle";
          const label = (data.label ?? "").trim();
          if (phase === "idle") {
            setMaActivityStatus(null);
            return;
          }
          setMaActivityStatus({
            phase,
            label: label || (phase === "typing" ? "Typing…" : "Working…"),
          });
          const streamMsgId = activeAssistantStreamMsgIdRef.current;
          if (streamMsgId) {
            const actKind =
              phase === "typing" ? "typing" : phase === "browser" ? "browser" : data.kind || phase;
            setAssistant((prev) => ({
              ...prev,
              messages: prev.messages.map((m) =>
                m.id === streamMsgId
                  ? {
                      ...m,
                      activeActivity: {
                        kind: actKind,
                        label: label || (phase === "typing" ? "Typing…" : "Working…"),
                      },
                    }
                  : m,
              ),
            }));
          }
        } catch {
          // ignore
        }
      });
      es.addEventListener("assistant_turn_event", (ev) => {
        if (isPopupWindow) return;
        try {
          const parsed = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly clientRunId?: string;
            readonly event?: string;
            readonly sync?: WorkItemKind | null;
            readonly chatMode?: ExecutionMode | null;
            readonly btwQuestion?: string | null;
            readonly data?: unknown;
          };
          const activeRun = activeAssistantClientRunIdRef.current;
          if (!activeRun || parsed.clientRunId !== activeRun) return;
          const streamMsgId = activeAssistantStreamMsgIdRef.current;
          if (!streamMsgId) return;
          if (parsed.event === "step") {
            if (parsed.sync) {
              void refreshWorkItems(parsed.sync);
              if (parsed.sync === "automations" && !assistantPanelManuallyClosedRef.current) {
                setRightOpenByThread((prev) => ({ ...prev, assistant: true }));
              }
            }
            if (parsed.chatMode) {
              const nextMode = parsed.chatMode;
              setAssistant((prev) => ({ ...prev, mode: nextMode }));
            }
            if (parsed.btwQuestion) {
              const q = parsed.btwQuestion;
              const b = streamingBtwRef.current[ASSISTANT_QUEUE_KEY];
              if (b) {
                b.pending = b.pending.filter((item) => item !== q);
                if (b.pending.length === 0 && b.entries.length === 0) {
                  delete streamingBtwRef.current[ASSISTANT_QUEUE_KEY];
                }
              }
              setAssistant((prev) => ({
                ...prev,
                messages: prev.messages.map((m) =>
                  m.id === streamMsgId && m.pendingBtw
                    ? { ...m, pendingBtw: m.pendingBtw.filter((item) => item !== q) }
                    : m,
                ),
              }));
            }
          } else if (parsed.event === "question" && parsed.data) {
            const prompt = parsed.data as UserQuestionPrompt;
            if (typeof prompt.id === "string") {
              setAssistant((prev) => ({
                ...prev,
                messages: upsertUserQuestionInMessages(prev.messages, streamMsgId, prompt),
              }));
            }
          } else if (parsed.event === "question_resolved" && parsed.data) {
            const qEv = parsed.data as {
              readonly id?: string;
              readonly status?: "answered" | "skipped" | "cancelled";
              readonly answers?: readonly UserQuestionAnswer[];
            };
            if (qEv.id && qEv.status) {
              const qId = qEv.id;
              const qStatus = qEv.status;
              setAssistant((prev) => ({
                ...prev,
                messages: resolveUserQuestionInMessages(prev.messages, qId, qStatus, qEv.answers),
              }));
            }
          } else if (parsed.event === "questions_dismissed" && parsed.data) {
            const dEv = parsed.data as { readonly ids?: readonly unknown[] };
            const ids = Array.isArray(dEv.ids)
              ? dEv.ids.filter((x): x is string => typeof x === "string")
              : [];
            if (ids.length > 0) {
              setAssistant((prev) => ({
                ...prev,
                messages: removeUserQuestionsInMessages(prev.messages, ids),
              }));
            }
          } else if (parsed.event === "sub_agent" && parsed.data) {
            const agent = parsed.data as SubAgentRecord;
            if (typeof agent.id === "string") {
              if (!assistantPanelManuallyClosedRef.current) {
                setRightOpenByThread((prev) => ({ ...prev, assistant: true }));
              }
              setAssistant((prev) => ({
                ...prev,
                messages: upsertSubAgentInMessages(prev.messages, streamMsgId, agent),
              }));
            }
          } else if (parsed.event === "approval" && parsed.data) {
            const approval = parsed.data as PendingApproval;
            if (typeof approval.id === "string") {
              setAssistant((prev) => ({
                ...prev,
                messages: upsertApprovalInMessages(prev.messages, streamMsgId, approval),
              }));
            }
          }
        } catch {
          // ignore
        }
      });
      es.addEventListener("groupie_updated", (ev) => {
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly groupie?: GroupieProject;
          };
          const updated = data.groupie;
          if (updated && typeof updated.id === "string") {
            setGroupies((prev) => prev.map((g) => (g.id === updated.id ? updated : g)));
          }
        } catch {
          // ignore
        }
      });
      const emitKanbanSync = () => {
        window.dispatchEvent(new CustomEvent("zeto:kanban_updated"));
      };
      es.addEventListener("kanban_updated", emitKanbanSync);
      es.addEventListener("org_task_updated", emitKanbanSync);
      es.addEventListener("account_auth_changed", (ev) => {
        try {
          const data = JSON.parse((ev as MessageEvent<string>).data) as {
            readonly signedIn?: boolean;
            readonly email?: string;
            readonly flowState?: string;
            readonly error?: string;
            readonly billing?: unknown;
          };
          if (typeof data.signedIn === "boolean") {
            setSignedIn(data.signedIn);
            setUserEmail(data.signedIn && typeof data.email === "string" ? data.email : "");
          }
          window.dispatchEvent(new CustomEvent("zeto-account-auth-changed", { detail: data }));
        } catch {
          // ignore
        }
      });
    } catch {
      // ignore
    }
    return () => {
      es?.close();
    };
  }, [backendOnline]);
}
