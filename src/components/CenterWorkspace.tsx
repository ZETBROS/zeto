import { useEffect, useRef, useState, type CSSProperties } from "react";
import { Loader2 } from "lucide-react";
import type { ExecutionMode } from "../types";
import type { ChatCanvasDoc } from "./ChatMarkdownCanvas";
import { AutomationStudio } from "./AutomationStudio";
import {
  DEFAULT_CAPABILITIES_CATALOG,
  INITIAL_EXPANDED_TRACES,
  NEW_CHAT_GREETINGS,
  PERMISSION_LEVELS,
  SLASH_ENTRIES,
} from "./center/constants";
import {
  buildBranchOptions,
  buildModelOptions,
  filterVisiblePlugins,
  getReasoningLevelsForModel,
  pickFolderFromSystem,
} from "./center/helpers";
import type { CenterWorkspaceProps } from "./center/types";
import { useAutoScroll } from "./center/hooks/useAutoScroll";
import { useChatFind } from "./center/hooks/useChatFind";
import { useGroupieFormState } from "./center/hooks/useGroupieFormState";
import { useHubState } from "./center/hooks/useHubState";
import { useMentionCatalog } from "./center/hooks/useMentionCatalog";
import { usePasteAttachments } from "./center/hooks/usePasteAttachments";
import { useStreamClock } from "./center/hooks/useStreamClock";
import { useVoiceAndSpeech } from "./center/hooks/useVoiceAndSpeech";
import { AssistantCallStage, type CallTurnEntry } from "./center/AssistantCallStage";
import { AssistantComposer } from "./center/AssistantComposer";
import { AssistantMessageList } from "./center/AssistantMessageList";
import { api } from "../lib/api";
import { AssistantSettingsModal } from "./center/AssistantSettingsModal";
import { ChatComposer } from "./center/ChatComposer";
import { ChatFindBar } from "./center/ChatFindBar";
import { ChatMessageList } from "./center/ChatMessageList";
import { ChatNewHero } from "./center/ChatNewHero";
import { GroupieHubView } from "./center/GroupieHubView";
import { HubView } from "./center/HubView";
import { TopBar } from "./center/TopBar";
import { MessengerView } from "./messenger/MessengerView";
import { KanbanBoardView } from "./kanban/KanbanBoardView";
import { MyOrgView } from "./org/MyOrgView";
import { OrgWgoPage } from "./org/OrgWgoPage";

export function CenterWorkspace({
  leftCollapsed,
  rightCollapsed,
  popupMode = false,
  backendOnline = true,
  section,
  groupies,
  chats,
  assistant,
  automations,
  backgroundRuns = [],
  onStopBackgroundRun,
  goals,
  plans,
  tasks,
  plugins,
  capabilitiesCatalog,
  mcpServers,
  apiProviders,
  modelCapabilities,
  workflowSyncSeq = 0,
  workflowLiveEvent = null,
  activeChangedFilesOverride,
  availableBranches,
  sendingChatId,
  assistantSending,
  assistantActivityStatus = null,
  queuedByThread,
  assistantQueueKey,
  onStopGeneration,
  onSteerQueued,
  onBtwQueued,
  onEditQueued,
  onDeleteQueued,
  onReorderQueued,
  onNotify,
  statusToast,
  onExpandLeft,
  onOpenRightPanel,
  onOpenCanvas,
  onOpenFile,
  onOpenCommand,
  onOpenSubAgent,
  onOpenWorkItem,
  onApprovePlan,
  onRequestPlanChanges,
  onOpenChatSettings,
  onSelectSection,
  onSendMessage,
  onEditMessage,
  onEditAssistantMessage,
  onForkAtMessage,
  onUpdateChatMode,
  onUpdateChatMemorySharing,
  onUpdateChatModel,
  onUpdateChatReasoning,
  onUpdateChatPermission,
  onUpdateChatEnv,
  onUpdateChatWorkspace,
  onUpdateChatBranch,
  onCommitActiveChat,
  onDecideApproval,
  onAnswerQuestion,
  onUpdateGroupie,
  onAddGroupieMemory,
  onToggleGroupieMemoryPin,
  onDeleteGroupieMemory,
  onAddGroupieSourceFile,
  onDeleteGroupieSourceFile,
  onCreateChatInGroupie,
  openAssistantSettingsSeq,
  onAssistantVoiceListeningChange,
  onUpdateAssistant,
  onSendAssistantMessage,
  onDecideAssistantApproval,
  onRefreshPluginsAndMcp,
  onCreateMcpServer,
  onImportMcpJson,
  onToggleMcpServer,
  onConnectMcpServer,
  onDisconnectMcpServer,
  onDeleteMcpServer,
  onCallMcpTool,
  onUpdatePlugin,
  onDeletePlugin,
  onCallPlugin,
  onOpenSettings,
}: CenterWorkspaceProps) {
  const [prompt, setPrompt] = useState("");
  const [chatAttachments, setChatAttachments] = useState<readonly string[]>([]);
  const [chatPlusMenuOpen, setChatPlusMenuOpen] = useState(false);
  const streamNowMs = useStreamClock(Boolean(sendingChatId || assistantSending));
  const [noModelPopoverOpen, setNoModelPopoverOpen] = useState(false);
  const [chatSlashIndex, setChatSlashIndex] = useState(0);
  const [chatSelectedModeChip, setChatSelectedModeChip] = useState<ExecutionMode | null>(null);
  const [greetingIndex, setGreetingIndex] = useState<number>(() =>
    Math.floor(Math.random() * NEW_CHAT_GREETINGS.length),
  );
  const [chatZoom, setChatZoom] = useState<number>(() => {
    try {
      const saved = Number(window.localStorage.getItem("zetbros:chat-zoom"));
      if (Number.isFinite(saved) && saved >= 80 && saved <= 150) return saved;
    } catch {
      // ignore
    }
    return 100;
  });

  useEffect(() => {
    try {
      window.localStorage.setItem("zetbros:chat-zoom", String(chatZoom));
    } catch {
      // ignore
    }
  }, [chatZoom]);

  const chatZoomStyle = { "--chat-zoom": chatZoom / 100 } as CSSProperties;
  const [assistantPrompt, setAssistantPrompt] = useState("");
  const [assistantAttachments, setAssistantAttachments] = useState<readonly string[]>([]);
  const [assistantPlusMenuOpen, setAssistantPlusMenuOpen] = useState(false);
  const [assistantSlashIndex, setAssistantSlashIndex] = useState(0);
  const [assistantSelectedModeChip, setAssistantSelectedModeChip] =
    useState<ExecutionMode | null>(null);
  const [assistantSettingsOpen, setAssistantSettingsOpen] = useState(false);
  const [assistantCallActive, setAssistantCallActive] = useState(false);
  const [callMuted, setCallMuted] = useState(false);
  const [showCallTranscript, setShowCallTranscript] = useState(false);
  const [callBusy, setCallBusy] = useState(false);
  const [pendingAgentEnd, setPendingAgentEnd] = useState(false);
  const [callStatusLabel, setCallStatusLabel] = useState("Listening…");
  const [callMessages, setCallMessages] = useState<readonly CallTurnEntry[]>([]);
  const callIdRef = useRef<string | null>(null);
  const callAbortRef = useRef<AbortController | null>(null);
  const assistantCallActiveRef = useRef(false);
  useEffect(() => {
    assistantCallActiveRef.current = assistantCallActive;
  }, [assistantCallActive]);
  const [canvasOpenByThread, setCanvasOpenByThread] = useState<Readonly<Record<string, boolean>>>(
    {},
  );
  const [canvasDocsByThread, setCanvasDocsByThread] = useState<
    Readonly<Record<string, ChatCanvasDoc>>
  >({});
  const [copiedMsgId, setCopiedMsgId] = useState<string | null>(null);
  const [editingMsgId, setEditingMsgId] = useState<string | null>(null);
  const [editingMsgDraft, setEditingMsgDraft] = useState("");
  const [expandedUserMsgs, setExpandedUserMsgs] = useState<Readonly<Record<string, boolean>>>({});
  const [expandedTraces, setExpandedTraces] = useState<Readonly<Record<string, boolean>>>(
    INITIAL_EXPANDED_TRACES,
  );

  const chatPlusMenuRef = useRef<HTMLDivElement>(null);
  const assistantPlusMenuRef = useRef<HTMLDivElement>(null);
  const chatInputRef = useRef<HTMLTextAreaElement>(null);
  const assistantInputRef = useRef<HTMLTextAreaElement>(null);
  const chatFileInputRef = useRef<HTMLInputElement>(null);
  const chatWorkspaceInputRef = useRef<HTMLInputElement>(null);
  const assistantFileInputRef = useRef<HTMLInputElement>(null);

  const {
    voiceListeningTarget,
    speakingMsgId,
    callSpeaking,
    callLiveCaption,
    stopVoiceListening,
    handleToggleVoiceTyping,
    handleToggleSpeak,
    startCallListening,
    stopCallListening,
    pushCallSpeechDelta,
    flushCallSpeech,
    stopCallSpeech,
  } = useVoiceAndSpeech({
    chatInputRef,
    assistantInputRef,
    setPrompt,
    setAssistantPrompt,
    assistantVoiceId: assistant.voiceId,
    onAssistantVoiceListeningChange,
  });

  const handlePasteImages = usePasteAttachments(setChatAttachments, setAssistantAttachments);
  const groupieFormState = useGroupieFormState();
  const hub = useHubState(onCallMcpTool);

  const handleCallBargeIn = () => {
    stopCallSpeech();
    if (callAbortRef.current) {
      callAbortRef.current.abort();
      callAbortRef.current = null;
    }
    setCallBusy(false);
    setCallStatusLabel("Listening…");
  };

  useEffect(() => {
    if (!assistantCallActive) return;
    const onKeyDown = (ev: KeyboardEvent) => {
      if (ev.code !== "Space") return;
      const tag = (ev.target as HTMLElement | null)?.tagName?.toLowerCase();
      if (tag === "input" || tag === "textarea" || (ev.target as HTMLElement | null)?.isContentEditable) {
        return;
      }
      ev.preventDefault();
      if (callSpeaking || callBusy) {
        handleCallBargeIn();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [assistantCallActive, callSpeaking, callBusy]);

  const sendVoiceCallUtterance = (utterance: string) => {
    const clean = utterance.trim();
    if (!clean) return;
    if (callAbortRef.current) {
      callAbortRef.current.abort();
    }
    const ctrl = new AbortController();
    callAbortRef.current = ctrl;
    const tempUserId = `cu-local-${Date.now()}`;
    setCallMessages((prev) => [
      ...prev,
      { id: tempUserId, role: "user", author: "You", text: clean },
    ]);
    setCallBusy(true);
    setCallStatusLabel("Thinking…");
    void api.assistant
      .streamCallTurn(
        {
          callId: callIdRef.current,
          text: clean,
          modelId: assistant.modelId || undefined,
          reasoningEffort: assistant.reasoning,
        },
        {
          onToken: (delta) => {
            setCallStatusLabel("Speaking…");
            pushCallSpeechDelta(delta);
          },
          onActivity: (act) => {
            if (act.label) setCallStatusLabel(act.label);
            else if (act.clear) setCallStatusLabel("Thinking…");
          },
          onDone: (res) => {
            callIdRef.current = res.callId;
            if (Array.isArray(res.callMessages)) {
              setCallMessages(res.callMessages);
            }
          },
        },
        ctrl.signal,
      )
      .catch(() => undefined)
      .finally(() => {
        if (callAbortRef.current === ctrl) {
          callAbortRef.current = null;
          if (!ctrl.signal.aborted) {
            flushCallSpeech();
          }
          setCallBusy(false);
          setCallStatusLabel("Listening…");
        }
      });
  };

  const sendCallUtteranceRef = useRef(sendVoiceCallUtterance);
  sendCallUtteranceRef.current = sendVoiceCallUtterance;
  const forwardCallUtterance = (u: string) => sendCallUtteranceRef.current(u);
  const handleToggleCall = () => {
    if (!assistantCallActive) {
      setAssistantCallActive(true);
      setCallMuted(false);
      setShowCallTranscript(false);
      setCallMessages([]);
      setCallStatusLabel("Connecting…");
      void api.assistant
        .startCall()
        .then((res) => {
          callIdRef.current = res.callId;
          setCallStatusLabel("Listening…");
        })
        .catch(() => {
          callIdRef.current = null;
          setCallStatusLabel("Listening…");
        });
      startCallListening(forwardCallUtterance, handleCallBargeIn);
    } else {
      const endingCallId = callIdRef.current;
      callIdRef.current = null;
      if (callAbortRef.current) {
        callAbortRef.current.abort();
        callAbortRef.current = null;
      }
      stopCallListening();
      stopCallSpeech();
      setAssistantCallActive(false);
      setCallMuted(false);
      setCallBusy(false);
      setPendingAgentEnd(false);
      setShowCallTranscript(false);
      if (voiceListeningTarget === "assistant") {
        stopVoiceListening(true);
      }
      if (speakingMsgId && speakingMsgId !== "__call__") {
        handleToggleSpeak(speakingMsgId, "", true);
      }
      void api.assistant.endCall(endingCallId).catch(() => undefined);
    }
  };

  const handleToggleCallMute = () => {
    if (pendingAgentEnd) return;
    setCallMuted((prev) => {
      const next = !prev;
      if (next) stopCallListening();
      else if (assistantCallActiveRef.current) startCallListening(forwardCallUtterance, handleCallBargeIn);
      return next;
    });
  };

  useEffect(() => {
    if (!assistantCallActive) return;
    if (pendingAgentEnd) setCallStatusLabel(callSpeaking ? "Wrapping up…" : "Ending call…");
    else if (callSpeaking) setCallStatusLabel("Speaking…");
    else if (!callBusy) setCallStatusLabel("Listening…");
  }, [assistantCallActive, callSpeaking, callBusy, pendingAgentEnd]);

  // Wait for TTS goodbye to finish speaking before closing an agent-initiated end_voice_call.
  useEffect(() => {
    if (!assistantCallActive || !pendingAgentEnd || callBusy || callSpeaking) return;
    const t = window.setTimeout(() => {
      if (assistantCallActiveRef.current) toggleCallRef.current();
    }, 450);
    return () => window.clearTimeout(t);
  }, [assistantCallActive, pendingAgentEnd, callBusy, callSpeaking]);

  const toggleCallRef = useRef(handleToggleCall);
  toggleCallRef.current = handleToggleCall;
  useEffect(() => {
    const onControl = (ev: Event) => {
      const action = (ev as CustomEvent<{ action?: "start" | "end" }>).detail?.action;
      if (action === "start" && !assistantCallActiveRef.current) toggleCallRef.current();
      else if (action === "end" && assistantCallActiveRef.current) { stopCallListening(); setPendingAgentEnd(true); }
    };
    window.addEventListener("zeto:call-control", onControl);
    return () => window.removeEventListener("zeto:call-control", onControl);
  }, []);

  function handleCopyMessage(msgId: string, text: string) {
    void navigator.clipboard?.writeText(text).then(() => {
      setCopiedMsgId(msgId);
      window.setTimeout(() => {
        setCopiedMsgId((cur) => (cur === msgId ? null : cur));
      }, 1500);
    });
  }

  function openInlineCanvasFor(threadKey: string, defaultTitle: string) {
    setCanvasDocsByThread((prev) =>
      prev[threadKey]
        ? prev
        : {
            ...prev,
            [threadKey]: {
              title: defaultTitle,
              content: `# ${defaultTitle}\n\nWrite or edit your Markdown notes here…\n`,
            },
          },
    );
    setCanvasOpenByThread((prev) => ({ ...prev, [threadKey]: true }));
  }

  useEffect(() => {
    if (!chatPlusMenuOpen && !assistantPlusMenuOpen) return;
    function onDown(e: MouseEvent) {
      if (chatPlusMenuRef.current && !chatPlusMenuRef.current.contains(e.target as Node)) {
        setChatPlusMenuOpen(false);
      }
      if (
        assistantPlusMenuRef.current &&
        !assistantPlusMenuRef.current.contains(e.target as Node)
      ) {
        setAssistantPlusMenuOpen(false);
      }
    }
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") {
        setChatPlusMenuOpen(false);
        setAssistantPlusMenuOpen(false);
      }
    }
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [chatPlusMenuOpen, assistantPlusMenuOpen]);

  const chatSlashMatch = /^\/([a-z]*)$/i.exec(prompt.trimStart());
  const mentionEntries = useMentionCatalog({ backendOnline, plugins, mcpServers });
  const chatSlashMatches = chatSlashMatch
    ? SLASH_ENTRIES.filter(
        (m) =>
          m.id.startsWith(chatSlashMatch[1].toLowerCase()) ||
          m.label.toLowerCase().startsWith(chatSlashMatch[1].toLowerCase()),
      )
    : [];

  const assistantSlashMatch = /^\/([a-z]*)$/i.exec(assistantPrompt.trimStart());
  const assistantSlashMatches = assistantSlashMatch
    ? SLASH_ENTRIES.filter(
        (m) =>
          m.id !== "compact" &&
          (m.id.startsWith(assistantSlashMatch[1].toLowerCase()) ||
            m.label.toLowerCase().startsWith(assistantSlashMatch[1].toLowerCase())),
      )
    : [];

  useEffect(() => {
    if (openAssistantSettingsSeq && openAssistantSettingsSeq > 0) {
      setAssistantSettingsOpen(true);
    }
  }, [openAssistantSettingsSeq]);

  useEffect(() => {
    if (!assistantSettingsOpen) return;
    function handleEsc(e: KeyboardEvent) {
      if (e.key === "Escape") setAssistantSettingsOpen(false);
    }
    window.addEventListener("keydown", handleEsc);
    return () => window.removeEventListener("keydown", handleEsc);
  }, [assistantSettingsOpen]);

  const activeChat =
    section.kind === "chat" ? chats.find((c) => c.id === section.chatId) ?? chats[0] : undefined;

  const {
    chatScrollRef,
    chatStickToBottomRef,
    assistantScrollRef,
    assistantStickToBottomRef,
  } = useAutoScroll({
    section,
    activeChat,
    assistant,
    assistantSending,
    assistantActivityPhase: assistantActivityStatus?.phase,
  });

  const chatFind = useChatFind({
    section,
    chats,
    assistantMessagesLength: assistant.messages.length,
    sendingChatId,
    assistantSending,
    chatScrollRef,
    assistantScrollRef,
  });

  const prevSyncedChatRef = useRef<{ id: string | undefined; mode: ExecutionMode | undefined }>({
    id: undefined,
    mode: undefined,
  });
  useEffect(() => {
    const cid = activeChat?.id;
    const cmode = activeChat?.mode;
    const prev = prevSyncedChatRef.current;
    if (prev.id !== cid) {
      prevSyncedChatRef.current = { id: cid, mode: cmode };
      setChatSelectedModeChip(cmode && cmode !== "task" ? cmode : null);
    } else if (prev.mode !== cmode) {
      prevSyncedChatRef.current = { id: cid, mode: cmode };
      setChatSelectedModeChip(cmode && cmode !== "task" ? cmode : null);
    }
  }, [activeChat?.id, activeChat?.mode]);

  useEffect(() => {
    if (section.kind === "chat" && activeChat && activeChat.messages.length === 0) {
      setGreetingIndex((prev) => {
        let next = Math.floor(Math.random() * NEW_CHAT_GREETINGS.length);
        if (next === prev) next = (prev + 1) % NEW_CHAT_GREETINGS.length;
        return next;
      });
    }
  }, [section.kind, activeChat?.id, activeChat?.groupieId, activeChat?.createdAt]);

  const activeGroupie =
    section.kind === "groupie"
      ? groupies.find((g) => g.id === section.groupieId) ?? groupies[0]
      : activeChat?.groupieId
        ? groupies.find((g) => g.id === activeChat.groupieId)
        : undefined;

  const activeChangedFiles = activeChangedFilesOverride ?? activeChat?.changedFiles ?? [];
  const totalAdd = activeChangedFiles.reduce((sum, f) => sum + f.added, 0);
  const totalDel = activeChangedFiles.reduce((sum, f) => sum + f.removed, 0);

  const modelOptions = buildModelOptions(apiProviders, modelCapabilities);
  const getReasoningForModel = (modelId: string | undefined) =>
    getReasoningLevelsForModel(modelId, modelOptions, modelCapabilities);

  const effectiveChatModelId =
    activeChat?.modelId &&
    modelOptions.some((o) => o.value.toLowerCase() === activeChat.modelId.toLowerCase())
      ? activeChat.modelId
      : (modelOptions[0]?.value ?? "");
  const activeChatReasoning = getReasoningForModel(effectiveChatModelId);
  const reasoningOptions = activeChatReasoning.levels.map((r) => ({
    value: r.id,
    label: r.label,
  }));
  const effectiveChatReasoning =
    activeChat?.reasoningEffort &&
    activeChatReasoning.levels.some((r) => r.id === activeChat.reasoningEffort)
      ? activeChat.reasoningEffort
      : (activeChatReasoning.defaultReasoning ?? activeChatReasoning.levels[0]?.id ?? "medium");

  const assistantReasoningCap = getReasoningForModel(assistant.modelId || modelOptions[0]?.value);

  const permissionOptions = PERMISSION_LEVELS.map((p) => ({
    value: p.id,
    label: p.label,
    description: p.description,
  }));

  const branchOptions = buildBranchOptions(availableBranches, activeChat?.gitBranch);
  const capCatalog =
    capabilitiesCatalog.length > 0 ? capabilitiesCatalog : DEFAULT_CAPABILITIES_CATALOG;
  const visiblePlugins = filterVisiblePlugins(plugins);

  function headerTitle(): string {
    if (section.kind === "assistant") return assistant.name || "My Assistant";
    if (section.kind === "automations") return "Automations";
    if (section.kind === "hub") return "MCP / Plugins";
    if (section.kind === "messenger") return "Messenger";
    if (section.kind === "org") return "My Org";
    if (section.kind === "wgo") return "WGO";
    if (section.kind === "kanban") return "Workboard";
    if (section.kind === "groupie" && activeGroupie) return activeGroupie.name;
    return activeChat?.title ?? "New thread";
  }

  function submitPrompt() {
    if (!activeChat || (!prompt.trim() && chatAttachments.length === 0)) return;
    if (voiceListeningTarget === "chat") stopVoiceListening(false);
    onSendMessage(
      activeChat.id,
      prompt.trim() || `Attached ${chatAttachments.length} file(s)`,
      chatAttachments,
    );
    setPrompt("");
    setChatAttachments([]);
  }

  function submitAssistantPrompt() {
    if (!assistantPrompt.trim() && assistantAttachments.length === 0) return;
    if (voiceListeningTarget === "assistant") {
      stopCallListening();
      stopVoiceListening(false);
    }
    const clean = assistantPrompt.trim() || `Attached ${assistantAttachments.length} file(s)`;
    if (assistantCallActive) {
      onSendAssistantMessage(clean, assistantAttachments, {
        voiceCall: true,
        onCallToken: (delta) => pushCallSpeechDelta(delta),
        onCallFinish: () => flushCallSpeech(),
      });
    } else {
      onSendAssistantMessage(clean, assistantAttachments);
    }
    setAssistantPrompt("");
    setAssistantAttachments([]);
  }

  function handleBrowseChatWorkspace(chatId: string) {
    void pickFolderFromSystem(
      (picked) => {
        const base = picked.split(/[\\/]/).filter(Boolean).pop() || picked;
        onUpdateChatWorkspace(chatId, picked, base);
      },
      () => chatWorkspaceInputRef.current?.click(),
    );
  }

  return (
    <main className="zbMiddlePane" aria-label="Main workspace">
      {chatFind.chatFindOpen && chatFind.isSearchableChatView ? (
        <ChatFindBar
          isAssistant={section.kind === "assistant"}
          inputRef={chatFind.chatFindInputRef}
          query={chatFind.chatFindQuery}
          matchCount={chatFind.chatFindMatchCount}
          index={chatFind.chatFindIndex}
          onChangeQuery={chatFind.setChatFindQuery}
          onJump={chatFind.jumpChatFind}
          onClose={chatFind.closeChatFind}
        />
      ) : null}

      {/* ── COMPACT 48px TOP BAR (hidden on frameless Main Assistant & compact Popups) ── */}
      {section.kind !== "assistant" && !popupMode ? (
        <TopBar
          section={section}
          leftCollapsed={leftCollapsed}
          rightCollapsed={rightCollapsed}
          popupMode={popupMode}
          title={headerTitle()}
          activeChat={activeChat}
          activeGroupie={activeGroupie}
          backgroundRuns={backgroundRuns}
          onStopBackgroundRun={onStopBackgroundRun}
          statusToast={statusToast}
          chatZoom={chatZoom}
          setChatZoom={setChatZoom}
          activeChangedFiles={activeChangedFiles}
          totalAdd={totalAdd}
          totalDel={totalDel}
          onExpandLeft={onExpandLeft}
          onOpenRightPanel={onOpenRightPanel}
          onOpenChatSettings={onOpenChatSettings}
          onSelectSection={onSelectSection}
          onCommitActiveChat={onCommitActiveChat}
        />
      ) : null}

      {/* ── VIEW 1: CONVERSATION THREAD OR CENTERED NEW CHAT STAGE ── */}
      {section.kind === "chat" && activeChat
        ? (() => {
            const isAgentChat = Boolean(
              activeChat.isAgentChat || activeChat.id.startsWith("agent-"),
            );
            const isLoadingChat = activeChat.messagesLoaded === false;
            const isEmptyNewChat =
              !isLoadingChat && activeChat.messages.length === 0 && sendingChatId !== activeChat.id;
            const workspaceFolderName =
              activeChat.workspacePath
                .replace(/[\\/]+$/, "")
                .split(/[\\/]/)
                .pop()
                ?.trim() ||
              activeChat.workspaceName ||
              "Workspace";

            return (
              <div
                className={isEmptyNewChat ? "zbNewChatStage" : "zbChatThreadLayout"}
                style={chatZoomStyle}
              >
                <input
                  ref={chatWorkspaceInputRef}
                  type="file"
                  style={{ display: "none" }}
                  {...({ webkitdirectory: "", directory: "" } as Record<string, string>)}
                  onChange={(e) => {
                    const first = e.target.files?.[0] as
                      | (File & { readonly webkitRelativePath?: string })
                      | undefined;
                    const folderName = first?.webkitRelativePath?.split("/")[0] || first?.name;
                    if (folderName) {
                      onUpdateChatWorkspace(activeChat.id, folderName, folderName);
                    }
                    e.target.value = "";
                  }}
                />

                {isLoadingChat ? (
                  <div
                    style={{
                      flex: 1,
                      display: "flex",
                      flexDirection: "column",
                      alignItems: "center",
                      justifyContent: "center",
                      gap: 10,
                      color: "var(--ink-muted)",
                      fontSize: 13.5,
                    }}
                  >
                    <Loader2 size={20} className="zbSpin" style={{ color: "var(--accent)" }} />
                    <span>Loading chat…</span>
                  </div>
                ) : isEmptyNewChat ? (
                  <ChatNewHero
                    greetingIndex={greetingIndex}
                    activeChat={activeChat}
                    activeGroupie={activeGroupie}
                    isAgentChat={isAgentChat}
                    onUpdateChatMemorySharing={onUpdateChatMemorySharing}
                  />
                ) : (
                  <ChatMessageList
                    activeChat={activeChat}
                    chatScrollRef={chatScrollRef}
                    chatStickToBottomRef={chatStickToBottomRef}
                    sendingChatId={sendingChatId}
                    streamNowMs={streamNowMs}
                    activeChangedFiles={activeChangedFiles}
                    totalAdd={totalAdd}
                    totalDel={totalDel}
                    editingMsgId={editingMsgId}
                    editingMsgDraft={editingMsgDraft}
                    setEditingMsgId={setEditingMsgId}
                    setEditingMsgDraft={setEditingMsgDraft}
                    expandedUserMsgs={expandedUserMsgs}
                    setExpandedUserMsgs={setExpandedUserMsgs}
                    expandedTraces={expandedTraces}
                    setExpandedTraces={setExpandedTraces}
                    copiedMsgId={copiedMsgId}
                    speakingMsgId={speakingMsgId}
                    onCopyMessage={handleCopyMessage}
                    onToggleSpeak={handleToggleSpeak}
                    onEditMessage={onEditMessage}
                    onForkAtMessage={onForkAtMessage}
                    onDecideApproval={onDecideApproval}
                    onAnswerQuestion={onAnswerQuestion}
                    onOpenCanvas={onOpenCanvas}
                    onOpenFile={onOpenFile}
                    onOpenCommand={onOpenCommand}
                    onOpenSubAgent={onOpenSubAgent}
                    onOpenRightPanel={onOpenRightPanel}
                  />
                )}

                <ChatComposer
                  activeChat={activeChat}
                  activeGroupie={activeGroupie}
                  isAgentChat={isAgentChat}
                  isEmptyNewChat={isEmptyNewChat}
                  popupMode={popupMode}
                  workspaceFolderName={workspaceFolderName}
                  canvasOpenByThread={canvasOpenByThread}
                  setCanvasOpenByThread={setCanvasOpenByThread}
                  canvasDocsByThread={canvasDocsByThread}
                  setCanvasDocsByThread={setCanvasDocsByThread}
                  openInlineCanvasFor={openInlineCanvasFor}
                  queuedItems={queuedByThread[activeChat.id] ?? []}
                  onSteerQueued={onSteerQueued}
                  onBtwQueued={onBtwQueued}
                  onEditQueued={onEditQueued}
                  onDeleteQueued={onDeleteQueued}
                  onReorderQueued={onReorderQueued}
                  onBrowseChatWorkspace={handleBrowseChatWorkspace}
                  prompt={prompt}
                  setPrompt={setPrompt}
                  chatAttachments={chatAttachments}
                  setChatAttachments={setChatAttachments}
                  chatSlashMatches={chatSlashMatches}
                  mentionEntries={mentionEntries}
                  chatSlashIndex={chatSlashIndex}
                  setChatSlashIndex={setChatSlashIndex}
                  chatSelectedModeChip={chatSelectedModeChip}
                  setChatSelectedModeChip={setChatSelectedModeChip}
                  chatPlusMenuOpen={chatPlusMenuOpen}
                  setChatPlusMenuOpen={setChatPlusMenuOpen}
                  chatPlusMenuRef={chatPlusMenuRef}
                  chatInputRef={chatInputRef}
                  chatFileInputRef={chatFileInputRef}
                  noModelPopoverOpen={noModelPopoverOpen}
                  setNoModelPopoverOpen={setNoModelPopoverOpen}
                  modelOptions={modelOptions}
                  reasoningOptions={reasoningOptions}
                  effectiveChatReasoning={effectiveChatReasoning}
                  getReasoningForModel={getReasoningForModel}
                  permissionOptions={permissionOptions}
                  branchOptions={branchOptions}
                  voiceListeningTarget={voiceListeningTarget}
                  stopVoiceListening={stopVoiceListening}
                  onToggleVoiceTyping={handleToggleVoiceTyping}
                  onPasteImages={handlePasteImages}
                  sendingChatId={sendingChatId}
                  onStopGeneration={onStopGeneration}
                  onSubmitPrompt={submitPrompt}
                  onCompactChat={() => onSendMessage(activeChat.id, "/compact", [])}
                  onUpdateChatMode={onUpdateChatMode}
                  onUpdateChatModel={onUpdateChatModel}
                  onUpdateChatReasoning={onUpdateChatReasoning}
                  onUpdateChatPermission={onUpdateChatPermission}
                  onUpdateChatEnv={onUpdateChatEnv}
                  onUpdateChatBranch={onUpdateChatBranch}
                  onOpenSettings={onOpenSettings}
                  chatGoals={goals.filter(
                    (g) => g.chatId === activeChat.id && g.status !== "completed",
                  )}
                  chatPlans={plans.filter(
                    (p) => p.chatId === activeChat.id && p.status !== "completed",
                  )}
                  chatTasks={tasks.filter((t) => t.chatId === activeChat.id)}
                  chatAutomations={automations.filter(
                    (a) =>
                      a.chatId === activeChat.id &&
                      (a.enabled || a.status === "scheduled"),
                  )}
                  onOpenWorkItem={onOpenWorkItem}
                  onApprovePlan={onApprovePlan}
                  onRequestPlanChanges={onRequestPlanChanges}
                />
              </div>
            );
          })()
        : null}

      {/* ── VIEW 2: GROUPIE (PROJECT) HUB — EDIT PROJECT, INSTRUCTIONS, MEMORY & SOURCE FILES ── */}
      {section.kind === "groupie" && activeGroupie ? (
        <GroupieHubView
          activeGroupie={activeGroupie}
          chats={chats}
          formState={groupieFormState}
          onSelectSection={onSelectSection}
          onUpdateGroupie={onUpdateGroupie}
          onAddGroupieMemory={onAddGroupieMemory}
          onToggleGroupieMemoryPin={onToggleGroupieMemoryPin}
          onDeleteGroupieMemory={onDeleteGroupieMemory}
          onAddGroupieSourceFile={onAddGroupieSourceFile}
          onDeleteGroupieSourceFile={onDeleteGroupieSourceFile}
          onCreateChatInGroupie={onCreateChatInGroupie}
        />
      ) : null}

      {/* ── VIEW 3: MY ASSISTANT (FRAMELESS CANVAS + FLOATING ANIMATED "O") ── */}
      {section.kind === "assistant" ? (
        <div
          className="zbChatThreadLayout zbChatThreadLayout--assistant"
          style={{ ...chatZoomStyle, position: "relative" }}
        >
          {assistantCallActive ? (
            <AssistantCallStage
              assistantName={assistant.name || "Zeto"}
              orbState={callSpeaking ? "speaking" : callBusy ? "working" : callMuted ? "idle" : "listening"}
              orbLabel={callStatusLabel}
              muted={callMuted}
              showTranscript={showCallTranscript}
              callMessages={callMessages}
              liveCaption={callLiveCaption}
              onToggleMute={handleToggleCallMute}
              onToggleTranscript={() => setShowCallTranscript((v) => !v)}
              onInterrupt={handleCallBargeIn}
              onEndCall={handleToggleCall}
            />
          ) : null}
          <AssistantMessageList
            leftCollapsed={leftCollapsed}
            rightCollapsed={rightCollapsed}
            backendOnline={backendOnline}
            statusToast={statusToast}
            assistant={assistant}
            chats={chats}
            assistantSending={assistantSending}
            assistantActivityStatus={assistantActivityStatus}
            assistantQueueKey={assistantQueueKey}
            voiceListeningTarget={voiceListeningTarget}
            callActive={assistantCallActive}
            onToggleCall={handleToggleCall}
            assistantScrollRef={assistantScrollRef}
            assistantStickToBottomRef={assistantStickToBottomRef}
            editingMsgId={editingMsgId}
            editingMsgDraft={editingMsgDraft}
            setEditingMsgId={setEditingMsgId}
            setEditingMsgDraft={setEditingMsgDraft}
            expandedUserMsgs={expandedUserMsgs}
            setExpandedUserMsgs={setExpandedUserMsgs}
            copiedMsgId={copiedMsgId}
            speakingMsgId={speakingMsgId}
            onCopyMessage={handleCopyMessage}
            onToggleSpeak={(id, text) => handleToggleSpeak(id, text, true)}
            onExpandLeft={onExpandLeft}
            onOpenRightPanel={onOpenRightPanel}
            onOpenCanvas={onOpenCanvas}
            onOpenFile={onOpenFile}
            onOpenSubAgent={onOpenSubAgent}
            onEditAssistantMessage={onEditAssistantMessage}
            onAnswerQuestion={onAnswerQuestion}
            onDecideAssistantApproval={onDecideAssistantApproval}
          />

          <AssistantComposer
            assistant={assistant}
            assistantQueueKey={assistantQueueKey}
            canvasOpenByThread={canvasOpenByThread}
            setCanvasOpenByThread={setCanvasOpenByThread}
            canvasDocsByThread={canvasDocsByThread}
            setCanvasDocsByThread={setCanvasDocsByThread}
            openInlineCanvasFor={openInlineCanvasFor}
            queuedItems={queuedByThread[assistantQueueKey] ?? []}
            onSteerQueued={onSteerQueued}
            onBtwQueued={onBtwQueued}
            onEditQueued={onEditQueued}
            onDeleteQueued={onDeleteQueued}
            onReorderQueued={onReorderQueued}
            assistantPrompt={assistantPrompt}
            setAssistantPrompt={setAssistantPrompt}
            assistantAttachments={assistantAttachments}
            setAssistantAttachments={setAssistantAttachments}
            assistantSlashMatches={assistantSlashMatches}
            mentionEntries={mentionEntries}
            assistantSlashIndex={assistantSlashIndex}
            setAssistantSlashIndex={setAssistantSlashIndex}
            assistantSelectedModeChip={assistantSelectedModeChip}
            setAssistantSelectedModeChip={setAssistantSelectedModeChip}
            assistantPlusMenuOpen={assistantPlusMenuOpen}
            setAssistantPlusMenuOpen={setAssistantPlusMenuOpen}
            assistantPlusMenuRef={assistantPlusMenuRef}
            assistantInputRef={assistantInputRef}
            assistantFileInputRef={assistantFileInputRef}
            voiceListeningTarget={voiceListeningTarget}
            stopVoiceListening={stopVoiceListening}
            onToggleVoiceTyping={handleToggleVoiceTyping}
            onPasteImages={handlePasteImages}
            assistantSending={assistantSending}
            onStopGeneration={onStopGeneration}
            onSubmitAssistantPrompt={submitAssistantPrompt}
            onUpdateAssistant={onUpdateAssistant}
          />

          {assistantSettingsOpen ? (
            <AssistantSettingsModal
              assistant={assistant}
              modelOptions={modelOptions}
              assistantReasoningCap={assistantReasoningCap}
              onUpdateAssistant={onUpdateAssistant}
              onOpenSettings={onOpenSettings}
              onClose={() => setAssistantSettingsOpen(false)}
            />
          ) : null}
        </div>
      ) : null}

      {/* ── VIEW 4: AUTOMATIONS STUDIO (VISUAL WORKFLOW BUILDER) ────────────── */}
      {section.kind === "automations" ? (
        <AutomationStudio
          backendOnline={backendOnline}
          apiProviders={apiProviders}
          modelCapabilities={modelCapabilities}
          syncSeq={workflowSyncSeq}
          liveEvent={workflowLiveEvent}
        />
      ) : null}

      {/* ── VIEW 5: HUB / MESSENGER / MY ORG ──────────────────────────────── */}
      {section.kind === "hub" ? (
        <HubView initialTab={section.tab} mcpServers={mcpServers} visiblePlugins={visiblePlugins} capCatalog={capCatalog} hub={hub} onRefreshPluginsAndMcp={onRefreshPluginsAndMcp} onCreateMcpServer={onCreateMcpServer} onImportMcpJson={onImportMcpJson} onToggleMcpServer={onToggleMcpServer} onConnectMcpServer={onConnectMcpServer} onDisconnectMcpServer={onDisconnectMcpServer} onDeleteMcpServer={onDeleteMcpServer} onCreatePlugin={() => { onCreateChatInGroupie(null); setPrompt("@plugin-creator lets create a plugin"); window.setTimeout(() => { chatInputRef.current?.focus(); }, 60); }} onUpdatePlugin={onUpdatePlugin} onDeletePlugin={onDeletePlugin} onCallPlugin={onCallPlugin} />
      ) : null}
      {section.kind === "messenger" ? <MessengerView /> : null}
      {section.kind === "org" ? (
        <MyOrgView backendOnline={backendOnline} modelCapabilities={modelCapabilities} initialTab={section.tab} initialChatId={section.chatId} onSelectSection={onSelectSection} />
      ) : null}
      {section.kind === "wgo" ? (
        <OrgWgoPage backendOnline={backendOnline} onSelectSection={onSelectSection} />
      ) : null}
      {section.kind === "kanban" ? <KanbanBoardView backendOnline={backendOnline} onNotify={onNotify} /> : null}
    </main>
  );
}
