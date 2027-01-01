import type {
  ApiProviderItem,
  AssistantProfile,
  AutomationItem,
  BackgroundRunItem,
  CanvasArtifact,
  ChatItem,
  ChatMemorySharing,
  DiffFile,
  ExecutionEnv,
  ExecutionMode,
  GoalItem,
  GroupieProject,
  McpServerItem,
  McpToolCallResult,
  MemoryMode,
  ModelCapabilityItem,
  PermissionLevel,
  PlanItem,
  PluginItem,
  PrimarySection,
  QueuedMessageItem,
  ReasoningEffort,
  RightDeckMode,
  TaskItem,
  UserQuestionAnswer,
  WorkItemInspectorRequest,
} from "../../types";
import type { WorkflowLiveEvent } from "../../lib/api";
import type { MaActivityPhase } from "../../lib/maOrb";

export interface BrowserSpeechRecognitionLike {
  continuous: boolean;
  interimResults: boolean;
  lang: string;
  onresult:
    | ((ev: {
        readonly resultIndex: number;
        readonly results: {
          readonly length: number;
          readonly [index: number]: {
            readonly isFinal: boolean;
            readonly [alt: number]: { readonly transcript: string } | undefined;
          };
        };
      }) => void)
    | null;
  onerror: (() => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
  abort?: () => void;
}

export interface SlashEntry {
  readonly kind: "mode" | "command" | "action";
  readonly id: string;
  readonly label: string;
  readonly slash: string;
  readonly description: string;
}

export interface HubNotice {
  readonly kind: "ok" | "warn" | "err";
  readonly text: string;
}

export interface ToolOutputEntry {
  readonly ok: boolean;
  readonly durationMs?: number;
  readonly output: string;
}

export interface ModelOption {
  readonly value: string;
  readonly label: string;
  readonly hint: string;
}

export interface ReasoningCapInfo {
  readonly levels: readonly { readonly id: ReasoningEffort; readonly label: string }[];
  readonly defaultReasoning: ReasoningEffort | null;
}

export interface CenterWorkspaceProps {
  readonly leftCollapsed: boolean;
  readonly rightCollapsed: boolean;
  readonly popupMode?: boolean;
  readonly backendOnline?: boolean;
  readonly section: PrimarySection;
  readonly groupies: readonly GroupieProject[];
  readonly chats: readonly ChatItem[];
  readonly assistant: AssistantProfile;
  readonly automations: readonly AutomationItem[];
  readonly backgroundRuns?: readonly BackgroundRunItem[];
  readonly onStopBackgroundRun?: (runId: string) => void;
  readonly goals: readonly GoalItem[];
  readonly plans: readonly PlanItem[];
  readonly tasks: readonly TaskItem[];
  readonly plugins: readonly PluginItem[];
  readonly capabilitiesCatalog: readonly string[];
  readonly mcpServers: readonly McpServerItem[];
  readonly apiProviders: readonly ApiProviderItem[];
  readonly modelCapabilities: readonly ModelCapabilityItem[];
  readonly workflowSyncSeq?: number;
  readonly workflowLiveEvent?: WorkflowLiveEvent | null;
  readonly activeChangedFilesOverride: readonly DiffFile[] | null;
  readonly availableBranches: readonly string[];
  readonly sendingChatId: string | null;
  readonly assistantSending: boolean;
  readonly assistantActivityStatus?: {
    readonly phase: MaActivityPhase;
    readonly label: string;
  } | null;
  readonly queuedByThread: Readonly<Record<string, readonly QueuedMessageItem[]>>;
  readonly assistantQueueKey: string;
  readonly onStopGeneration: (threadKey: string) => void;
  readonly onSteerQueued: (threadKey: string, itemId: string) => void;
  readonly onBtwQueued: (threadKey: string, itemId: string) => void;
  readonly onEditQueued: (threadKey: string, itemId: string, nextText: string) => void;
  readonly onDeleteQueued: (threadKey: string, itemId: string) => void;
  readonly onReorderQueued: (threadKey: string, fromIndex: number, toIndex: number) => void;
  readonly onNotify?: (message: string, tone?: "info" | "ok" | "warn" | "err") => void;
  readonly statusToast: string | null;
  readonly onExpandLeft: () => void;
  readonly onOpenRightPanel: (mode?: RightDeckMode) => void;
  readonly onOpenCanvas: (artifact: CanvasArtifact) => void;
  readonly onOpenFile?: (filePath: string, mode?: "file" | "diff") => void;
  readonly onOpenCommand?: (command?: string, cwd?: string, running?: boolean, output?: string) => void;
  readonly onOpenSubAgent?: (
    subAgentId: string,
    name: string,
    agentChatId?: string | null,
  ) => void;
  readonly onOpenWorkItem?: (kind: WorkItemInspectorRequest["kind"], id: string) => void;
  readonly onApprovePlan?: (plan: PlanItem) => void;
  readonly onRequestPlanChanges?: (plan: PlanItem, feedback: string) => void;
  readonly onOpenChatSettings?: () => void;
  readonly onSelectSection: (next: PrimarySection) => void;
  readonly onSendMessage: (
    chatId: string,
    text: string,
    attachments: readonly string[],
  ) => void;
  readonly onEditMessage: (chatId: string, messageId: string, nextText: string) => void;
  readonly onEditAssistantMessage: (messageId: string, nextText: string) => void;
  readonly onForkAtMessage: (
    source: "chat" | "assistant",
    chatId: string,
    messageId: string,
  ) => void;
  readonly onUpdateChatMode: (chatId: string, mode: ExecutionMode) => void;
  readonly onUpdateChatMemorySharing?: (
    chatId: string,
    memorySharing: ChatMemorySharing,
  ) => void;
  readonly onUpdateChatModel: (chatId: string, modelId: string) => void;
  readonly onUpdateChatReasoning: (chatId: string, reasoningEffort: ReasoningEffort) => void;
  readonly onUpdateChatPermission: (chatId: string, permissionLevel: PermissionLevel) => void;
  readonly onUpdateChatEnv: (chatId: string, env: ExecutionEnv) => void;
  readonly onUpdateChatWorkspace: (
    chatId: string,
    workspacePath: string,
    workspaceName: string,
  ) => void;
  readonly onUpdateChatBranch: (chatId: string, branch: string) => void;
  readonly onCommitActiveChat: (chatId: string) => void;
  readonly onOpenExternalWorkspace: (
    workspacePath: string,
    app: "vscode" | "explorer",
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
  readonly onUpdateGroupie: (
    groupieId: string,
    patch: Partial<
      Pick<
        GroupieProject,
        "name" | "description" | "workspacePath" | "memoryType" | "agentInstructions"
      >
    >,
  ) => void;
  readonly onAddGroupieMemory: (
    groupieId: string,
    title: string,
    content: string,
    tier?: "user_profile" | "preference" | "episodic",
  ) => void;
  readonly onToggleGroupieMemoryPin: (groupieId: string, memoryId: string) => void;
  readonly onDeleteGroupieMemory: (groupieId: string, memoryId: string) => void;
  readonly onAddGroupieSourceFile: (
    groupieId: string,
    name: string,
    path: string,
    snippet: string,
    contentBase64?: string,
    sizeBytes?: number,
  ) => Promise<void> | void;
  readonly onDeleteGroupieSourceFile: (groupieId: string, fileId: string) => void;
  readonly onCreateChatInGroupie: (groupieId: string | null) => void;
  readonly openAssistantSettingsSeq?: number;
  readonly hasHeadState?: boolean;
  readonly onRequestEraseAssistantContext?: () => void;
  readonly onAssistantVoiceListeningChange?: (listening: boolean) => void;
  readonly onUpdateAssistant: (patch: Partial<Omit<AssistantProfile, "messages">>) => void;
  readonly onSendAssistantMessage: (
    text: string,
    attachments: readonly string[],
    opts?: {
      readonly voiceCall?: boolean;
      readonly onCallToken?: (delta: string) => void;
      readonly onCallFinish?: () => void;
    },
  ) => void;
  readonly onDecideAssistantApproval: (
    messageId: string,
    decision: "approved" | "denied",
    approvalId?: string,
  ) => void;
  readonly onToggleAutomation: (id: string) => void;
  readonly onRunAutomation: (id: string) => void;
  readonly onCreateAutomation: (payload: {
    readonly name: string;
    readonly schedule: string;
    readonly prompt: string;
    readonly targetGroupie: string;
  }) => Promise<void>;
  readonly onDeleteAutomation: (id: string) => void;
  readonly onCreateGoal: (payload: {
    readonly title: string;
    readonly description: string;
    readonly targetDate: string;
  }) => Promise<void>;
  readonly onUpdateGoal: (id: string, patch: Partial<GoalItem>) => void;
  readonly onDeleteGoal: (id: string) => void;
  readonly onCreatePlan: (payload: {
    readonly title: string;
    readonly summary: string;
    readonly steps: PlanItem["steps"];
  }) => Promise<void>;
  readonly onUpdatePlan: (id: string, patch: Partial<PlanItem>) => void;
  readonly onDeletePlan: (id: string) => void;
  readonly onCreateTask: (payload: {
    readonly title: string;
    readonly description: string;
    readonly priority: TaskItem["priority"];
    readonly dueDate: string;
  }) => Promise<void>;
  readonly onUpdateTask: (id: string, patch: Partial<TaskItem>) => void;
  readonly onDeleteTask: (id: string) => void;
  readonly onRefreshPluginsAndMcp: () => Promise<void>;
  readonly onCreateMcpServer: (payload: {
    readonly name: string;
    readonly transport: "stdio" | "http" | "sse";
    readonly command?: string;
    readonly args?: readonly string[];
    readonly env?: Readonly<Record<string, string>>;
    readonly cwd?: string;
    readonly url?: string;
    readonly headers?: Readonly<Record<string, string>>;
    readonly description?: string;
    readonly autoConnect?: boolean;
  }) => Promise<void>;
  readonly onImportMcpJson: (jsonText: string) => Promise<{
    readonly importedCount: number;
    readonly skippedCount: number;
  }>;
  readonly onToggleMcpServer: (id: string, enabled: boolean) => Promise<void>;
  readonly onConnectMcpServer: (id: string) => Promise<{
    readonly connected: boolean;
    readonly toolCount: number;
    readonly latencyMs?: number;
    readonly error?: string;
  }>;
  readonly onDisconnectMcpServer: (id: string) => Promise<void>;
  readonly onDeleteMcpServer: (id: string) => Promise<void>;
  readonly onCallMcpTool: (
    serverId: string,
    toolName: string,
    args: Record<string, unknown>,
  ) => Promise<McpToolCallResult>;
  readonly onInstallPlugin: (payload: {
    readonly mode: "local" | "scaffold" | "npm";
    readonly localPath?: string;
    readonly copy?: boolean;
    readonly name?: string;
    readonly id?: string;
    readonly description?: string;
    readonly npmPackage?: string;
    readonly capabilities?: readonly string[];
    readonly isolationTier?: "isolated" | "in-process";
  }) => Promise<void>;
  readonly onUpdatePlugin: (
    id: string,
    patch: {
      readonly enabled?: boolean;
      readonly isolationTier?: "isolated" | "in-process";
      readonly toggleCapability?: { readonly capability: string };
    },
  ) => Promise<void>;
  readonly onDeletePlugin: (id: string) => Promise<void>;
  readonly onCallPlugin: (id: string) => Promise<Record<string, unknown>>;
  readonly onOpenSettings?: (tab?: "api-keys" | "oauth") => void;
}

export type GroupiePatch = Partial<
  Pick<
    GroupieProject,
    "name" | "description" | "workspacePath" | "memoryType" | "agentInstructions"
  >
>;

export type MemoryTier = "user_profile" | "preference" | "episodic";
export type MemoryFilterTier = "all" | MemoryTier;
export type GroupieMemoryType = MemoryMode;
