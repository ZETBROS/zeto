import { useMemo, useRef, useState } from "react";
import { AssistantRightPanel } from "./components/AssistantRightPanel";
import { CenterWorkspace } from "./components/CenterWorkspace";
import type { PendingPermanentDelete } from "./components/ConfirmDeleteModal";
import { LeftSidebar } from "./components/LeftSidebar";
import { RightWorkbench } from "./components/RightWorkbench";
import { WallpaperBackdrop } from "./components/WallpaperBackdrop";
import { WindowTitleBar } from "./components/WindowTitleBar";
import {
  INITIAL_API_PROVIDERS,
  INITIAL_ASSISTANT_PROFILE,
  INITIAL_AUTOMATIONS,
  INITIAL_CHATS,
  INITIAL_GROUPIES,
  INITIAL_HEAD_AGENT_MEMORIES,
  INITIAL_MODEL_ROUTING,
  INITIAL_OAUTH_CONNECTIONS,
  INITIAL_PLUGINS,
  INITIAL_POWERSHELL_TABS,
} from "./data/seed";
import { api, type WorkflowLiveEvent } from "./lib/api";
import { billingApi } from "./lib/api/apiBilling";
import type {
  ApiProviderItem,
  AssistantProfile,
  AutomationItem,
  BackgroundRunItem,
  ChatItem,
  ExecutionEnv,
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
  PermissionLevel,
  PlanItem,
  PluginItem,
  PowerShellTab,
  PrimarySection,
  SettingsTab,
  TaskItem,
} from "./types";
import { AppModals } from "./app/AppModals";
import {
  ASSISTANT_QUEUE_KEY,
  DEFAULT_CAPABILITIES_CATALOG,
  getMaxRightWidth,
  readPopupChatId,
  type MaActivityStatus,
  type SendMessageOptions,
  type StreamingBtwBucket,
} from "./app/helpers";
import { useAssistantActions } from "./app/hooks/useAssistantActions";
import { useBootstrapAndEvents } from "./app/hooks/useBootstrapAndEvents";
import { useChatInteractions } from "./app/hooks/useChatInteractions";
import { useChatMessaging } from "./app/hooks/useChatMessaging";
import { useChatsAndGroupies } from "./app/hooks/useChatsAndGroupies";
import { useLayoutAndPanels } from "./app/hooks/useLayoutAndPanels";
import { useWorkspaceFeatures } from "./app/hooks/useWorkspaceFeatures";
import { useWorkspaceTools } from "./app/hooks/useWorkspaceTools";

export function App() {
  const popupChatId = useMemo(() => readPopupChatId(), []);
  const isPopupWindow = popupChatId !== null;
  const [workflowSyncSeq, setWorkflowSyncSeq] = useState(0);
  const [workflowLiveEvent, setWorkflowLiveEvent] = useState<WorkflowLiveEvent | null>(null);

  const [section, setSection] = useState<PrimarySection>(() => {
    const pid = readPopupChatId();
    return pid ? { kind: "chat", chatId: pid } : { kind: "assistant" };
  });
  const sectionRef = useRef(section);
  sectionRef.current = section;

  const [maActivityStatus, setMaActivityStatus] = useState<MaActivityStatus | null>(null);
  const activeAssistantClientRunIdRef = useRef("");
  const activeAssistantStreamMsgIdRef = useRef("");

  const [settingsOpen, setSettingsOpen] = useState<SettingsTab | null>(null);
  const [newGroupieOpen, setNewGroupieOpen] = useState(false);
  const [editingGroupieId, setEditingGroupieId] = useState<string | null>(null);
  const [pendingDelete, setPendingDelete] = useState<PendingPermanentDelete | null>(null);
  const [chatSettingsOpen, setChatSettingsOpen] = useState(false);

  // Core persisted entities (hydrated from /api/bootstrap with seed fallback)
  const [backendOnline, setBackendOnline] = useState(false);
  const [assistantVoiceListening, setAssistantVoiceListening] = useState(false);
  const [harnessBridge, setHarnessBridge] = useState<HarnessBridgeStatus | null>(null);

  const [groupies, setGroupies] = useState<readonly GroupieProject[]>(INITIAL_GROUPIES);
  const [chats, setChats] = useState<readonly ChatItem[]>(INITIAL_CHATS);
  const chatsRef = useRef(chats);
  chatsRef.current = chats;
  const [assistant, setAssistant] = useState<AssistantProfile>(INITIAL_ASSISTANT_PROFILE);
  const [headAgentMemories, setHeadAgentMemories] = useState<readonly MemoryEntry[]>(
    INITIAL_HEAD_AGENT_MEMORIES,
  );
  const [headState, setHeadState] = useState<HeadStateCard>({
    northStar: "",
    decisions: [],
    checklist: [],
    updatedAt: "",
  });
  const [openAssistantSettingsSeq, setOpenAssistantSettingsSeq] = useState(0);
  const [automations, setAutomations] = useState<readonly AutomationItem[]>(INITIAL_AUTOMATIONS);
  const [goals, setGoals] = useState<readonly GoalItem[]>([]);
  const [plans, setPlans] = useState<readonly PlanItem[]>([]);
  const [tasks, setTasks] = useState<readonly TaskItem[]>([]);
  const [plugins, setPlugins] = useState<readonly PluginItem[]>(INITIAL_PLUGINS);
  const [capabilitiesCatalog, setCapabilitiesCatalog] = useState<readonly string[]>(
    DEFAULT_CAPABILITIES_CATALOG,
  );
  const [mcpServers, setMcpServers] = useState<readonly McpServerItem[]>([]);
  const [apiProviders, setApiProviders] =
    useState<readonly ApiProviderItem[]>(INITIAL_API_PROVIDERS);
  const [modelCapabilities, setModelCapabilities] = useState<readonly ModelCapabilityItem[]>([]);
  const [oauthConnections, setOAuthConnections] = useState<readonly OAuthConnectionItem[]>(
    INITIAL_OAUTH_CONNECTIONS,
  );
  const [routing, setRouting] = useState<ModelRoutingConfig>(INITIAL_MODEL_ROUTING);
  const [psTabs, setPsTabs] = useState<readonly PowerShellTab[]>(INITIAL_POWERSHELL_TABS);
  const [activePsId, setActivePsId] = useState<string>(INITIAL_POWERSHELL_TABS[0].id);
  const [browserHeadless, setBrowserHeadless] = useState(true);
  const browserHeadlessRef = useRef(true);
  browserHeadlessRef.current = browserHeadless;
  const [signedIn, setSignedIn] = useState(false);
  const [nickname, setNickname] = useState("");
  const [userEmail, setUserEmail] = useState("");
  const [homeDir, setHomeDir] = useState("");
  const [computerSkillEnabled, setComputerSkillEnabled] = useState(true);
  const [browserSkillEnabled, setBrowserSkillEnabled] = useState(true);
  const [notifyOnComplete, setNotifyOnComplete] = useState(true);
  const [notifyOnApproval, setNotifyOnApproval] = useState(true);
  const [notifySound, setNotifySound] = useState(false);
  const [autoArchiveDays, setAutoArchiveDays] = useState<number | null>(null);
  const [autoDeleteArchivedDays, setAutoDeleteArchivedDays] = useState<number | null>(null);
  const [defaultChatSystemPrompt, setDefaultChatSystemPrompt] = useState<string>("");
  const [defaultChatFolder, setDefaultChatFolder] = useState<string>("");
  const [backgroundRuns, setBackgroundRuns] = useState<readonly BackgroundRunItem[]>([]);

  // Live run & streaming refs
  const [sendingChatId, setSendingChatId] = useState<string | null>(null);
  const [assistantSending, setAssistantSending] = useState(false);
  const sendingChatIdRef = useRef<string | null>(null);
  const assistantSendingRef = useRef(false);
  const streamingBtwRef = useRef<Record<string, StreamingBtwBucket>>({});
  const inFlightAbortRef = useRef<Record<string, AbortController>>({});
  const activeRunIdRef = useRef<Record<string, number>>({});
  const runSeqRef = useRef(0);

  const popupAgentChat =
    isPopupWindow && popupChatId ? chats.find((c) => c.id === popupChatId) ?? null : null;

  const activeChatForRight =
    section.kind === "chat"
      ? chats.find((c) => c.id === section.chatId) ?? chats[0]
      : chats[0];

  const activeGroupieForWorkspace =
    section.kind === "groupie" ? groupies.find((g) => g.id === section.groupieId) : undefined;

  const defaultWorkspacePath =
    defaultChatFolder.trim() || homeDir || groupies[0]?.workspacePath || psTabs[0]?.cwd || "";

  const activeWorkspacePath =
    section.kind === "groupie" && activeGroupieForWorkspace
      ? activeGroupieForWorkspace.workspacePath
      : activeChatForRight?.workspacePath || defaultWorkspacePath;

  const layout = useLayoutAndPanels({
    isPopupWindow,
    popupAgentChat,
    section,
    sectionRef,
    setSection,
    chats,
    chatsRef,
    groupies,
    homeDir,
    psTabs,
    setPsTabs,
    backendOnline,
    sendingChatId,
    assistantSending,
  });

  const crud = useChatsAndGroupies({
    backendOnline,
    section,
    setSection,
    groupies,
    setGroupies,
    chats,
    chatsRef,
    setChats,
    assistant,
    routing,
    defaultChatFolder,
    defaultChatSystemPrompt,
    defaultWorkspacePath,
    activeWorkspacePath,
    editingGroupieId,
    setEditingGroupieId,
    setPendingDelete,
    showToast: layout.showToast,
  });

  const workspace = useWorkspaceTools({
    backendOnline,
    setBackendOnline,
    activeWorkspacePath,
    activeChatForRight,
    chats,
    setChats,
    psTabs,
    setPsTabs,
    activePsId,
    setActivePsId,
    handleUpdateChatPatch: crud.handleUpdateChatPatch,
    showToast: layout.showToast,
  });

  const features = useWorkspaceFeatures({
    sectionKind: section.kind,
    settingsOpen,
    backendOnline,
    automations,
    setAutomations,
    setGoals,
    setPlans,
    setTasks,
    setHeadAgentMemories,
    setBackgroundRuns,
    plugins,
    setPlugins,
    setCapabilitiesCatalog,
    mcpServers,
    setMcpServers,
    setHarnessBridge,
    setOAuthConnections,
    setDefaultChatSystemPrompt,
    setPendingDelete,
    showToast: layout.showToast,
  });

  const chatSendRef = useRef<
    (
      chatId: string,
      text: string,
      attachments: readonly string[],
      opts?: SendMessageOptions,
    ) => Promise<void>
  >(async () => {});
  const assistantSendRef = useRef<
    (text: string, attachments: readonly string[], opts?: SendMessageOptions) => Promise<void>
  >(async () => {});

  const interactions = useChatInteractions({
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
    showToast: layout.showToast,
    chatSendRef,
    assistantSendRef,
  });

  const messaging = useChatMessaging({
    backendOnline,
    chats,
    setChats,
    setAssistant,
    setPsTabs,
    browserHeadlessRef,
    canvasArtifactRef: layout.canvasArtifactRef,
    setRightCollapsed: layout.setRightCollapsed,
    setRightDeckMode: layout.setRightDeckMode,
    setBrowserRefreshReq: layout.setBrowserRefreshReq,
    browserRefreshSeqRef: layout.browserRefreshSeqRef,
    navNewTabOpenedRef: layout.navNewTabOpenedRef,
    setAgentBrowserByThread: layout.setAgentBrowserByThread,
    setBrowserCursorReq: layout.setBrowserCursorReq,
    browserCursorSeqRef: layout.browserCursorSeqRef,
    releaseBrowserForThread: layout.releaseBrowserForThread,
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
    queuedByThreadRef: interactions.queuedByThreadRef,
    updateThreadQueue: interactions.updateThreadQueue,
    preserveStreamingBtw: interactions.preserveStreamingBtw,
    sendEphemeralBtw: interactions.sendEphemeralBtw,
    refreshWorkItems: features.refreshWorkItems,
    refreshGitForWorkspace: workspace.refreshGitForWorkspace,
    showToast: layout.showToast,
  });

  chatSendRef.current = messaging.handleSendMessage;

  const asst = useAssistantActions({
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
    canvasArtifactRef: layout.canvasArtifactRef,
    setAssistantSending,
    assistantSendingRef,
    setMaActivityStatus,
    activeAssistantClientRunIdRef,
    activeAssistantStreamMsgIdRef,
    assistantPanelManuallyClosedRef: layout.assistantPanelManuallyClosedRef,
    setRightOpenByThread: layout.setRightOpenByThread,
    setAgentBrowserByThread: layout.setAgentBrowserByThread,
    setBrowserCursorReq: layout.setBrowserCursorReq,
    streamingBtwRef,
    queuedByThreadRef: interactions.queuedByThreadRef,
    updateThreadQueue: interactions.updateThreadQueue,
    inFlightAbortRef,
    activeRunIdRef,
    runSeqRef,
    sendEphemeralBtw: interactions.sendEphemeralBtw,
    setPendingDelete,
    showToast: layout.showToast,
  });

  assistantSendRef.current = asst.handleSendAssistantMessage;

  const wakeSendHandlersRef = useRef({
    sendAssistant: asst.handleSendAssistantMessage,
    sendChat: messaging.handleSendMessage,
  });
  wakeSendHandlersRef.current = {
    sendAssistant: asst.handleSendAssistantMessage,
    sendChat: messaging.handleSendMessage,
  };

  useBootstrapAndEvents({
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
    setTheme: layout.setTheme,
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
    setRightOpenByThread: layout.setRightOpenByThread,
    activeAssistantClientRunIdRef,
    activeAssistantStreamMsgIdRef,
    assistantPanelManuallyClosedRef: layout.assistantPanelManuallyClosedRef,
    sendingChatIdRef,
    assistantSendingRef,
    streamingBtwRef,
    refreshWorkItems: features.refreshWorkItems,
    showToast: layout.showToast,
    wakeSendHandlersRef,
  });

  const liveAgentCommandForRight = useMemo(() => {
    if (!activeChatForRight || sendingChatId !== activeChatForRight.id) return null;
    const msgs = activeChatForRight.messages;
    for (let i = msgs.length - 1; i >= 0; i--) {
      const act = msgs[i]?.activeActivity;
      if (act?.kind === "command" && act.command) {
        return {
          command: act.command,
          cwd: act.cwd || activeChatForRight.workspacePath || undefined,
        };
      }
    }
    return null;
  }, [activeChatForRight, sendingChatId]);

  const visibleGroupies = useMemo(() => groupies.filter((g) => !g.archived), [groupies]);
  const archivedGroupies = useMemo(() => groupies.filter((g) => Boolean(g.archived)), [groupies]);
  const visibleChats = useMemo(() => chats.filter((c) => !c.archived), [chats]);
  const archivedChats = useMemo(() => chats.filter((c) => Boolean(c.archived)), [chats]);

  const activeChatForSettings =
    section.kind === "chat"
      ? chats.find((c) => c.id === section.chatId) ?? null
      : null;

  const anyModalOpen =
    settingsOpen !== null ||
    chatSettingsOpen ||
    newGroupieOpen ||
    editingGroupieId !== null ||
    pendingDelete !== null;

  const isAssistantSection = section.kind === "assistant";
  const hasRightPanel = !isPopupWindow && (section.kind === "chat" || isAssistantSection);
  const rightOpenEffective = hasRightPanel && !layout.rightCollapsed;
  const rightMaxEffective = hasRightPanel && !isAssistantSection && layout.rightMaximized && rightOpenEffective;
  const hasHeadState =
    Boolean(headState.northStar.trim()) ||
    headState.decisions.length > 0 ||
    headState.checklist.length > 0;

  return (
    <div className={`zbAppFrame${isPopupWindow ? " zbAppFrame--popup" : ""}`}>
      {!isPopupWindow ? <WallpaperBackdrop appearance={layout.appearance} theme={layout.theme} /> : null}
      <WindowTitleBar
        theme={layout.theme}
        leftCollapsed={isPopupWindow ? true : layout.leftCollapsed}
        rightCollapsed={!rightOpenEffective}
        hideRightToggle={!hasRightPanel}
        popupTitle={
          isPopupWindow ? popupAgentChat?.title || popupAgentChat?.agentName || "Chat" : undefined
        }
        popupEmoji={isPopupWindow ? popupAgentChat?.agentEmoji ?? undefined : undefined}
        signedIn={signedIn}
        backendOnline={backendOnline}
        onNewChat={() => crud.handleCreateChat(null)}
        onNewGroupie={() => setNewGroupieOpen(true)}
        onOpenSettings={(tab) => setSettingsOpen(tab ?? "account")}
        onToggleLeft={() => {
          if (!isPopupWindow) layout.setLeftCollapsed((prev) => !prev);
        }}
        onToggleRight={() => {
          if (hasRightPanel) layout.setRightCollapsed((prev) => !prev);
        }}
        onToggleTheme={() => layout.persistTheme(layout.theme === "dark" ? "light" : "dark")}
        onNotify={layout.showToast}
      />
      <div
        className={`zbShell${layout.dragging ? " zbShell--resizing" : ""}${anyModalOpen ? " zbShell--modalOpen" : ""}`}
      >
        {/* LEFT SIDEBAR (Collapsible via Spinning ZetBros O, Drag-Resizable, Smooth Transition) */}
        {!isPopupWindow && !rightMaxEffective ? (
          <>
            <div
              className={`zbPanelSlot${layout.leftCollapsed ? " zbPanelSlot--closed" : ""}`}
              style={{ width: layout.leftCollapsed ? 0 : layout.leftWidth }}
              aria-hidden={layout.leftCollapsed}
            >
              <LeftSidebar
                width={layout.leftWidth}
                theme={layout.theme}
                signedIn={signedIn}
                nickname={nickname}
                email={userEmail}
                assistantName={assistant.name || "My Assistant"}
                section={section}
                groupies={visibleGroupies}
                chats={visibleChats}
                sendingChatId={sendingChatId}
                onToggleLeftCollapse={() => layout.setLeftCollapsed(true)}
                onSelectSection={crud.handleSelectSection}
                onOpenNewGroupie={() => setNewGroupieOpen(true)}
                onEditGroupie={(gid) => setEditingGroupieId(gid)}
                onArchiveGroupie={crud.handleArchiveGroupie}
                onDeleteGroupie={crud.handleDeleteGroupie}
                onCreateChat={(gid) => {
                  crud.handleCreateChat(gid);
                }}
                onRenameChat={crud.handleRenameChat}
                onBranchChat={(cid) => {
                  void crud.handleBranchChat(cid);
                }}
                onMoveChatToProject={crud.handleMoveChatToProject}
                onPopoutChat={(chatId, title) => {
                  layout.handlePopoutAgentChat(chatId, title);
                }}
                onArchiveChat={crud.handleArchiveChat}
                onDeleteChat={crud.handleDeleteChat}
                onOpenSettings={() => setSettingsOpen("account")}
                onToggleTheme={() => layout.persistTheme(layout.theme === "dark" ? "light" : "dark")}
                onLogout={() => {
                  setSignedIn(false);
                  setUserEmail("");
                  if (backendOnline) {
                    void billingApi.logoutDesktopAccount().then((res) => {
                      setOAuthConnections(res.connections);
                    }).catch(() => undefined);
                  }
                  layout.showToast("Signed out — keeping your preferred name in local mode.");
                }}
              />
            </div>
            {!layout.leftCollapsed ? (
              <div
                role="separator"
                aria-orientation="vertical"
                aria-label="Resize left sidebar"
                className={`zbSplitterV${layout.dragging === "left" ? " zbSplitterV--active" : ""}`}
                onMouseDown={layout.startDragLeft}
                onDoubleClick={() => layout.setLeftWidth(272)}
              />
            ) : null}
          </>
        ) : null}

        {/* MIDDLE MAIN WORKSPACE */}
        {!rightMaxEffective ? (
          <CenterWorkspace
            leftCollapsed={isPopupWindow ? true : layout.leftCollapsed}
            rightCollapsed={!rightOpenEffective}
            popupMode={isPopupWindow}
            backendOnline={backendOnline}
            section={section}
            groupies={groupies}
            chats={chats}
            assistant={assistant}
            automations={automations}
            backgroundRuns={backgroundRuns}
            onStopBackgroundRun={(runId) => {
              void features.handleStopBackgroundRun(runId);
            }}
            goals={goals}
            plans={plans}
            tasks={tasks}
            plugins={plugins}
            capabilitiesCatalog={capabilitiesCatalog}
            mcpServers={mcpServers}
            apiProviders={apiProviders}
            modelCapabilities={modelCapabilities}
            workflowSyncSeq={workflowSyncSeq}
            workflowLiveEvent={workflowLiveEvent}
            activeChangedFilesOverride={backendOnline ? workspace.effectiveChangedFiles : null}
            availableBranches={workspace.effectiveBranches}
            sendingChatId={sendingChatId}
            assistantSending={assistantSending}
            assistantActivityStatus={maActivityStatus}
            queuedByThread={interactions.queuedByThread}
            assistantQueueKey={ASSISTANT_QUEUE_KEY}
            onStopGeneration={messaging.handleStopGeneration}
            onSteerQueued={interactions.handleSteerQueuedMessage}
            onBtwQueued={interactions.handleBtwQueuedMessage}
            onEditQueued={interactions.handleEditQueuedMessage}
            onDeleteQueued={interactions.handleDeleteQueuedMessage}
            onReorderQueued={interactions.handleReorderQueuedMessages}
            onNotify={layout.showToast}
            statusToast={layout.statusToast}
            onExpandLeft={() => layout.setLeftCollapsed(false)}
            onOpenRightPanel={layout.handleOpenRightPanel}
            onOpenCanvas={layout.handleOpenCanvas}
            onOpenFile={layout.handleOpenFileInRightPanel}
            onOpenCommand={layout.handleOpenCommandInRightPanel}
            onOpenSubAgent={layout.handleOpenSubAgent}
            onOpenWorkItem={layout.handleOpenWorkItem}
            onApprovePlan={(plan) => {
              void features.handleUpdatePlan(plan.id, { status: "approved" });
              if (plan.chatId) { crud.handleUpdateChatPatch(plan.chatId, { mode: "task" }); void messaging.handleSendMessage(plan.chatId, `[PLAN APPROVED] Plan "${plan.title}" (ID: ${plan.id}) is approved by the user. Proceed with executing the plan now.\nApproach: ${plan.summary}\nOutline:\n${plan.steps.map((s, i) => `${i + 1}. ${s.title}`).join("\n")}`, [], { modeOverride: "task", forceImmediate: true, ephemeralInput: true }); }
            }}
            onRequestPlanChanges={(plan, fb) => {
              if (plan.chatId) { void messaging.handleSendMessage(plan.chatId, `Please revise draft plan "${plan.title}" (ID: ${plan.id}) using update_plan (keep status "draft"): ${fb}`, [], { modeOverride: "plan", forceImmediate: true }); }
            }}
            onOpenChatSettings={() => setChatSettingsOpen(true)}
            onSelectSection={crud.handleSelectSection}
            onSendMessage={(chatId, text, attachments) => {
              void messaging.handleSendMessage(chatId, text, attachments);
            }}
            onEditMessage={(chatId, messageId, nextText) => {
              void messaging.handleEditAndResendMessage(chatId, messageId, nextText);
            }}
            onEditAssistantMessage={(messageId, nextText) => {
              void asst.handleEditAndResendAssistantMessage(messageId, nextText);
            }}
            onForkAtMessage={(source, chatId, messageId) => {
              void crud.handleForkAtMessage(source, chatId, messageId);
            }}
            onUpdateChatMode={(chatId, mode: ExecutionMode) =>
              crud.handleUpdateChatPatch(chatId, { mode })
            }
            onUpdateChatMemorySharing={(chatId, memorySharing) =>
              crud.handleUpdateChatPatch(chatId, { memorySharing })
            }
            onUpdateChatModel={(chatId, modelId) =>
              crud.handleUpdateChatPatch(chatId, { modelId })
            }
            onUpdateChatReasoning={(chatId, reasoningEffort) =>
              crud.handleUpdateChatPatch(chatId, { reasoningEffort })
            }
            onUpdateChatPermission={(chatId, permissionLevel: PermissionLevel) =>
              crud.handleUpdateChatPatch(chatId, { permissionLevel })
            }
            onUpdateChatEnv={(chatId, executionEnv: ExecutionEnv) =>
              crud.handleUpdateChatPatch(chatId, { executionEnv })
            }
            onUpdateChatWorkspace={(chatId, workspacePath, workspaceName) =>
              crud.handleUpdateChatPatch(chatId, { workspacePath, workspaceName })
            }
            onUpdateChatBranch={(chatId, gitBranch: string) => {
              const target = chats.find((c) => c.id === chatId);
              void workspace.handleCheckoutBranch(
                chatId,
                target?.workspacePath ?? activeWorkspacePath,
                gitBranch,
              );
            }}
            onCommitActiveChat={(chatId) => {
              void workspace.handleCommitActiveChat(chatId);
            }}
            onOpenExternalWorkspace={(wsPath, app) => {
              void workspace.handleOpenExternalWorkspace(wsPath, app);
            }}
            onDecideApproval={(chatId, messageId, decision) => {
              void interactions.handleDecideApproval(chatId, messageId, decision);
            }}
            onAnswerQuestion={(chatId, questionId, payload) =>
              interactions.handleAnswerQuestion(chatId, questionId, payload)
            }
            onUpdateGroupie={crud.handleUpdateGroupie}
            onAddGroupieMemory={(groupieId, title, content, tier) => {
              void crud.handleAddGroupieMemory(groupieId, title, content, tier);
            }}
            onToggleGroupieMemoryPin={(groupieId, memoryId) => {
              void crud.handleToggleGroupieMemoryPin(groupieId, memoryId);
            }}
            onDeleteGroupieMemory={(groupieId, memoryId) => {
              void crud.handleDeleteGroupieMemory(groupieId, memoryId);
            }}
            onAddGroupieSourceFile={(groupieId, name, path, snippet, contentBase64, sizeBytes) =>
              crud.handleAddGroupieSourceFile(groupieId, name, path, snippet, contentBase64, sizeBytes)
            }
            onDeleteGroupieSourceFile={(groupieId, fileId) => {
              void crud.handleDeleteGroupieSourceFile(groupieId, fileId);
            }}
            onCreateChatInGroupie={(groupieId) => {
              void crud.handleCreateChat(groupieId);
            }}
            openAssistantSettingsSeq={openAssistantSettingsSeq}
            hasHeadState={hasHeadState}
            onAssistantVoiceListeningChange={setAssistantVoiceListening}
            onRequestEraseAssistantContext={asst.handleRequestEraseAssistantContext}
            onUpdateAssistant={asst.handleUpdateAssistant}
            onSendAssistantMessage={(text, attachments, opts) => {
              void asst.handleSendAssistantMessage(text, attachments, opts);
            }}
            onDecideAssistantApproval={(messageId, decision, approvalId) => {
              void asst.handleDecideAssistantApproval(messageId, decision, approvalId);
            }}
            onToggleAutomation={(id) => {
              void features.handleToggleAutomation(id);
            }}
            onRunAutomation={(id) => {
              void features.handleRunAutomation(id);
            }}
            onCreateAutomation={features.handleCreateAutomation}
            onDeleteAutomation={(id) => {
              void features.handleDeleteAutomation(id);
            }}
            onCreateGoal={features.handleCreateGoal}
            onUpdateGoal={(id, patch) => {
              void features.handleUpdateGoal(id, patch);
            }}
            onDeleteGoal={(id) => {
              void features.handleDeleteGoal(id);
            }}
            onCreatePlan={features.handleCreatePlan}
            onUpdatePlan={(id, patch) => {
              void features.handleUpdatePlan(id, patch);
            }}
            onDeletePlan={(id) => {
              void features.handleDeletePlan(id);
            }}
            onCreateTask={features.handleCreateTask}
            onUpdateTask={(id, patch) => {
              void features.handleUpdateTask(id, patch);
            }}
            onDeleteTask={(id) => {
              void features.handleDeleteTask(id);
            }}
            onRefreshPluginsAndMcp={features.handleRefreshPluginsAndMcp}
            onCreateMcpServer={features.handleCreateMcpServer}
            onImportMcpJson={features.handleImportMcpJson}
            onToggleMcpServer={features.handleToggleMcpServer}
            onConnectMcpServer={features.handleConnectMcpServer}
            onDisconnectMcpServer={features.handleDisconnectMcpServer}
            onDeleteMcpServer={features.handleDeleteMcpServer}
            onCallMcpTool={features.handleCallMcpTool}
            onInstallPlugin={features.handleInstallPlugin}
            onUpdatePlugin={features.handleUpdatePlugin}
            onDeletePlugin={features.handleDeletePlugin}
            onCallPlugin={features.handleCallPlugin}
            onOpenSettings={(tab) => {
              setSettingsOpen(tab ?? "api-keys");
            }}
          />
        ) : null}

        {/* RIGHT PANEL: ONLY ON CHATS AND MAIN ASSISTANT */}
        {!hasRightPanel ? null : isAssistantSection ? (
          <div
            className={`zbPanelSlot${!rightOpenEffective ? " zbPanelSlot--closed" : ""}`}
            style={{ width: rightOpenEffective ? Math.min(Math.max(layout.rightWidth, 296), 360) : 0 }}
            aria-hidden={!rightOpenEffective}
          >
            <AssistantRightPanel
              width={Math.min(Math.max(layout.rightWidth, 296), 360)}
              assistant={assistant}
              backendOnline={backendOnline}
              assistantSending={assistantSending}
              voiceListening={assistantVoiceListening}
              automations={automations}
              chats={chats}
              tasks={tasks}
              goals={goals}
              headState={headState}
              hasHeadState={hasHeadState}
              memories={headAgentMemories}
              onClose={() => layout.setRightCollapsed(true)}
              onOpenSettings={() => setOpenAssistantSettingsSeq((n) => n + 1)}
              onUpdateAssistant={asst.handleUpdateAssistant}
              onRequestEraseAssistantContext={asst.handleRequestEraseAssistantContext}
              onOpenAgentChat={layout.handleOpenSubAgent}
              onPopoutAgentChat={(chatId, name) => {
                layout.handlePopoutAgentChat(chatId, name);
              }}
              onArchiveAgentChat={crud.handleArchiveChat}
              onOpenAutomations={() => setSection({ kind: "automations" })}
              onDeleteMemory={(memoryId) => {
                void asst.handleDeleteHeadMemory(memoryId);
              }}
              onEditMemory={asst.handleEditHeadMemory}
            />
          </div>
        ) : (
          <>
            {rightOpenEffective && !rightMaxEffective ? (
              <div
                role="separator"
                aria-orientation="vertical"
                aria-label="Resize right workbench"
                className={`zbSplitterV${layout.dragging === "right" ? " zbSplitterV--active" : ""}`}
                onMouseDown={layout.startDragRight}
                onDoubleClick={() => layout.setRightWidth(Math.min(470, getMaxRightWidth()))}
              />
            ) : null}
            <div
              className={`zbPanelSlot${!rightOpenEffective ? " zbPanelSlot--closed" : ""}`}
              style={{
                width: !rightOpenEffective ? 0 : rightMaxEffective ? "100%" : layout.rightWidth,
              }}
              aria-hidden={!rightOpenEffective}
            >
              <RightWorkbench
                threadKey={isPopupWindow ? `popup:${layout.activeRightKey}` : layout.activeRightKey}
                width={layout.rightWidth}
                maximized={rightMaxEffective}
                overlayBlocked={anyModalOpen || !rightOpenEffective}
                onToggleMaximize={() => layout.setRightMaximized((v) => !v)}
                deckMode={layout.rightDeckMode}
                deckOpenSeq={layout.deckOpenSeq}
                onChangeDeckMode={layout.setRightDeckMode}
                browserRatio={layout.browserRatio}
                onBrowserRatioChange={layout.setBrowserRatio}
                onCollapseRight={() => {
                  layout.setRightMaximized(false);
                  layout.setRightCollapsed(true);
                }}
                workspacePath={activeWorkspacePath}
                changedFiles={workspace.effectiveChangedFiles}
                gitStatus={workspace.gitStatus}
                gitLoading={workspace.gitLoading}
                activeBranch={workspace.effectiveBranch}
                availableBranches={workspace.effectiveBranches}
                onRefreshGit={() => void workspace.refreshGitForWorkspace(activeWorkspacePath, true)}
                onClearTrackedDiffs={() => void workspace.handleClearTrackedDiffs(activeWorkspacePath)}
                onCheckoutBranch={(branch) => {
                  if (activeChatForRight) void workspace.handleCheckoutBranch(activeChatForRight.id, activeWorkspacePath, branch);
                }}
                onToggleStageFile={(fileId, filePath, nextStaged) => {
                  if (activeChatForRight) void workspace.handleToggleStageFile(activeChatForRight.id, fileId, filePath, nextStaged);
                }}
                onCommitChanges={(message) => {
                  if (activeChatForRight) void workspace.handleCommitActiveChat(activeChatForRight.id, message);
                }}
                onOpenExternal={(app) => {
                  void workspace.handleOpenExternalWorkspace(activeWorkspacePath, app);
                }}
                onSendDiffComment={(filePath, comment) => {
                  if (activeChatForRight) {
                    setSection({ kind: "chat", chatId: activeChatForRight.id });
                    void messaging.handleSendMessage(
                      activeChatForRight.id,
                      `[Diff review on ${filePath}] ${comment}`,
                      [],
                    );
                  }
                }}
                browserHeadless={browserHeadless}
                onBrowserHeadlessChange={(next) => {
                  setBrowserHeadless(next);
                  if (backendOnline) {
                    void api.settings.update({ browserHeadless: next }).catch(() => undefined);
                  }
                }}
                activePermissionLevel={activeChatForRight?.permissionLevel ?? "standard"}
                psTabs={psTabs}
                activePsId={activePsId}
                psRunning={workspace.psRunningTabId === activePsId}
                onSelectPsTab={setActivePsId}
                onCreatePsTab={workspace.handleCreatePsTab}
                onClosePsTab={(id) => {
                  void workspace.handleClosePsTab(id);
                }}
                onClearPsTab={(id) => {
                  void workspace.handleClearPsTab(id);
                }}
                onRunPsCommand={(tabId, command) => {
                  void workspace.handleRunPsCommand(tabId, command);
                }}
                canvasArtifact={layout.canvasArtifact}
                canvasOpenSeq={layout.canvasOpenSeq}
                onUpdateCanvasArtifact={layout.handleOpenCanvas}
                onSyncCanvasContent={layout.handleSyncCanvasContent}
                openFileRequest={layout.openFileRequest}
                openCommandRequest={layout.openCommandRequest}
                goals={goals}
                plans={plans}
                tasks={tasks}
                automations={automations}
                openWorkItemRequest={layout.openWorkItemRequest}
                onUpdateGoal={(id, patch) => { void features.handleUpdateGoal(id, patch); }}
                onDeleteGoal={(id) => { void features.handleDeleteGoal(id); }}
                onUpdatePlan={(id, patch) => { void features.handleUpdatePlan(id, patch); }}
                onApprovePlan={(plan) => {
                  void features.handleUpdatePlan(plan.id, { status: "approved" });
                  if (plan.chatId) { crud.handleUpdateChatPatch(plan.chatId, { mode: "task" }); void messaging.handleSendMessage(plan.chatId, `[PLAN APPROVED] Plan "${plan.title}" (ID: ${plan.id}) is approved by the user. Proceed with executing the plan now.\nApproach: ${plan.summary}\nOutline:\n${plan.steps.map((s, i) => `${i + 1}. ${s.title}`).join("\n")}`, [], { modeOverride: "task", forceImmediate: true, ephemeralInput: true }); }
                }}
                onRequestPlanChanges={(plan, fb) => { if (plan.chatId) { void messaging.handleSendMessage(plan.chatId, `Please revise draft plan "${plan.title}" (ID: ${plan.id}) using update_plan (keep status "draft"): ${fb}`, [], { modeOverride: "plan", forceImmediate: true }); } }}
                onDeletePlan={(id) => { void features.handleDeletePlan(id); }}
                onUpdateTask={(id, patch) => { void features.handleUpdateTask(id, patch); }}
                onDeleteTask={(id) => { void features.handleDeleteTask(id); }}
                onToggleAutomation={(id) => { void features.handleToggleAutomation(id); }}
                onDeleteAutomation={(id) => { void features.handleDeleteAutomation(id); }}
                liveAgentCommand={liveAgentCommandForRight}
                subAgents={(activeChatForRight?.messages ?? []).flatMap((m) => m.subAgents ?? [])}
                openSubAgentRequest={layout.openSubAgentRequest}
                browserRefreshReq={layout.browserRefreshReq}
                agentBrowserControlling={layout.agentBrowserControlling}
                browserCursorReq={layout.browserCursorReq}
                onTakeBrowserControl={() => {
                  layout.setAgentBrowserByThread((prev) => ({
                    ...prev,
                    [layout.activeRightKey]: false,
                  }));
                  if (backendOnline) {
                    void api.browser.config({ agentControl: false }).catch(() => undefined);
                  }
                  layout.showToast("You took control of the browser");
                }}
              />
            </div>
          </>
        )}

        <AppModals
          chatSettingsOpen={chatSettingsOpen}
          setChatSettingsOpen={setChatSettingsOpen}
          activeChatForSettings={activeChatForSettings}
          defaultChatSystemPrompt={defaultChatSystemPrompt}
          onUpdateChatPatch={crud.handleUpdateChatPatch}
          onSaveDefaultSystemPrompt={features.handleSaveDefaultSystemPrompt}
          newGroupieOpen={newGroupieOpen}
          setNewGroupieOpen={setNewGroupieOpen}
          defaultWorkspacePath={defaultWorkspacePath}
          onCreateGroupie={crud.handleCreateGroupie}
          editingGroupieId={editingGroupieId}
          setEditingGroupieId={setEditingGroupieId}
          groupies={groupies}
          onUpdateGroupie={crud.handleUpdateGroupie}
          onAddGroupieSourceFile={crud.handleAddGroupieSourceFile}
          onDeleteGroupieSourceFile={crud.handleDeleteGroupieSourceFile}
          onDeleteGroupie={crud.handleDeleteGroupie}
          settingsOpen={settingsOpen}
          setSettingsOpen={setSettingsOpen}
          pendingDelete={pendingDelete}
          setPendingDelete={setPendingDelete}
          signedIn={signedIn}
          setSignedIn={setSignedIn}
          userEmail={userEmail}
          setUserEmail={setUserEmail}
          nickname={nickname}
          setNickname={setNickname}
          apiProviders={apiProviders}
          setApiProviders={setApiProviders}
          setModelCapabilities={setModelCapabilities}
          oauthConnections={oauthConnections}
          setOAuthConnections={setOAuthConnections}
          archivedChats={archivedChats} archivedGroupies={archivedGroupies}
          computerSkillEnabled={computerSkillEnabled}
          setComputerSkillEnabled={setComputerSkillEnabled}
          browserSkillEnabled={browserSkillEnabled}
          setBrowserSkillEnabled={setBrowserSkillEnabled}
          notifyOnComplete={notifyOnComplete}
          setNotifyOnComplete={setNotifyOnComplete}
          notifyOnApproval={notifyOnApproval}
          setNotifyOnApproval={setNotifyOnApproval}
          notifySound={notifySound}
          setNotifySound={setNotifySound}
          autoArchiveDays={autoArchiveDays}
          setAutoArchiveDays={setAutoArchiveDays}
          autoDeleteArchivedDays={autoDeleteArchivedDays}
          setAutoDeleteArchivedDays={setAutoDeleteArchivedDays}
          defaultChatFolder={defaultChatFolder}
          setDefaultChatFolder={setDefaultChatFolder}
          homeDir={homeDir}
          backendOnline={backendOnline}
          setBackendOnline={setBackendOnline}
          harnessBridge={harnessBridge}
          onRestoreArchivedChat={crud.handleRestoreArchivedChat}
          onDeleteArchivedChat={crud.handleDeleteChat}
          onRestoreArchivedGroupie={crud.handleRestoreArchivedGroupie}
          onDeleteArchivedGroupie={crud.handleDeleteGroupie}
          onRefreshOAuth={features.handleRefreshOAuth}
          showToast={layout.showToast} notifications={layout.notifications} onDismissNotification={layout.dismissNotification}
          theme={layout.theme} appearance={layout.appearance} onSelectThemeMode={layout.persistTheme} onSelectWallpaper={layout.selectWallpaper} onUpdateAppearance={layout.updateAppearance}
        />
      </div>
    </div>
  );
}
