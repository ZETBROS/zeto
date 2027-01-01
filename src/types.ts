export type ThemeMode = "dark" | "light";

export type ExecutionMode = "task" | "plan" | "goal" | "swarm" | "compact";

export type ReasoningEffort = "off" | "minimal" | "low" | "medium" | "high" | "max" | (string & {});

export interface ModelReasoningLevel {
  readonly id: ReasoningEffort;
  readonly label: string;
}

export interface ModelCapabilityItem {
  readonly id: string;
  readonly label: string;
  readonly provider: string;
  readonly hint: string;
  readonly reasoningLevels: readonly ModelReasoningLevel[];
  readonly defaultReasoning: ReasoningEffort | null;
  readonly source: "provider-api" | "provider-spec" | "zetbros-cloud";
  readonly supportsVision?: boolean | null;
}

export type PermissionLevel = "sandbox" | "standard" | "full";

export type ExecutionEnv = "local" | "worktree";

export type RightDeckMode =
  | "diff"
  | "browser"
  | "powershell"
  | "files"
  | "canvas"
  | "subagent"
  | "work";

export interface WorkItemInspectorRequest {
  readonly kind: "goal" | "plan" | "task" | "schedule";
  readonly id: string;
  readonly seq: number;
}

export type AgentCharacter =
  | "balanced"
  | "concise"
  | "detailed"
  | "direct"
  | "analytical"
  | "creative"
  | "mentor";

export interface SubAgentMessage {
  readonly id: string;
  readonly role: "system" | "main" | "assistant" | "ask_agent";
  readonly fromId?: string;
  readonly author: string;
  readonly toId?: string;
  readonly to?: string;
  readonly text: string;
  readonly reply?: string;
  readonly modelId?: string | null;
  readonly timestamp: string;
}

export interface SubAgentStep {
  readonly id: string;
  readonly label: string;
  readonly detail?: string;
  readonly duration?: string;
}

export interface WorkerCompactSummary {
  readonly agent_id?: string;
  readonly status?: "done" | "blocked" | "failed";
  readonly summary?: string;
  readonly files_touched?: readonly string[];
  readonly verified?: readonly string[];
  readonly decisions?: readonly string[];
  readonly open_issues?: readonly string[];
}

export interface HeadStateChecklistItem {
  readonly text: string;
  readonly status: "pending" | "active" | "done";
}

export interface HeadStateCard {
  readonly northStar: string;
  readonly decisions: readonly string[];
  readonly checklist: readonly HeadStateChecklistItem[];
  readonly updatedAt: string;
}

export interface SubAgentRecord {
  readonly id: string;
  readonly name: string;
  readonly emoji?: string | null;
  readonly modelId: string;
  readonly reasoningEffort?: string | null;
  readonly permissionLevel?: PermissionLevel;
  readonly status: "running" | "done" | "stopped" | "error";
  readonly systemPrompt: string;
  readonly question: string;
  readonly reply: string;
  readonly error?: string | null;
  readonly steps: readonly SubAgentStep[];
  readonly messages: readonly SubAgentMessage[];
  readonly startedAt: string;
  readonly finishedAt?: string | null;
  readonly durationMs?: number | null;
  readonly background?: boolean;
  readonly chatId?: string | null;
  readonly compactSummary?: WorkerCompactSummary | null;
}

export type CanvasArtifactKind =
  | "code"
  | "svg"
  | "html"
  | "markdown"
  | "orkas_motion"
  | "pdf"
  | "docx"
  | "xlsx"
  | "csv"
  | "pptx";

export interface CanvasArtifact {
  readonly id: string;
  readonly kind: CanvasArtifactKind;
  readonly title: string;
  readonly subtitle?: string;
  readonly language?: string;
  readonly content?: string;
  readonly filename?: string;
  readonly filePath?: string;
  readonly sizeBytes?: number;
  readonly url?: string;
  readonly downloadUrl?: string;
  readonly preview?: Record<string, unknown>;
}

export interface FsEntry {
  readonly name: string;
  readonly path: string;
  readonly isDir: boolean;
  readonly size: number;
  readonly ext: string;
}

export interface FsListResponse {
  readonly ok: boolean;
  readonly path: string;
  readonly parentPath: string | null;
  readonly entries: readonly FsEntry[];
}

export interface FsReadResponse {
  readonly ok: boolean;
  readonly path: string;
  readonly name: string;
  readonly size: number;
  readonly lines: number;
  readonly content: string;
  readonly version?: string;
}

export type MemoryMode = "default" | "individual";

export type OrgTab = "chart" | "ceo-chat" | "rules" | "plugins-mcp" | "settings";

export type PrimarySection =
  | { readonly kind: "assistant" }
  | { readonly kind: "automations" }
  | { readonly kind: "hub"; readonly tab?: "mcp" | "plugins" }
  | { readonly kind: "messenger" }
  | { readonly kind: "org"; readonly tab?: OrgTab; readonly chatId?: string }
  | { readonly kind: "wgo" }
  | { readonly kind: "kanban" }
  | { readonly kind: "groupie"; readonly groupieId: string }
  | { readonly kind: "chat"; readonly chatId: string };

export type SettingsTab =
  | "account"
  | "billing"
  | "appearance"
  | "skills"
  | "api-keys"
  | "oauth"
  | "notifications"
  | "archived"
  | "usage"
  | "updates";

export interface MemoryEntry {
  readonly id: string;
  readonly tier: "project_shared" | "chat_individual" | "user_profile" | "preference" | "episodic";
  readonly title: string;
  readonly content: string;
  readonly pinned: boolean;
  readonly updatedAt: string;
}

export interface SourceFile {
  readonly id: string;
  readonly name: string;
  readonly path: string;
  readonly kind: "code" | "doc" | "config" | "folder";
  readonly sizeLabel: string;
  readonly addedAt: string;
  readonly snippet: string;
}

export interface GroupieProject {
  readonly id: string;
  readonly name: string;
  readonly description: string;
  readonly workspaceName: string;
  readonly workspacePath: string;
  readonly createdAt: string;
  readonly memoryType: MemoryMode;
  readonly agentInstructions: string;
  readonly sharedMemories: readonly MemoryEntry[];
  readonly sourceFiles: readonly SourceFile[];
  readonly archived?: boolean;
}

export interface WorkerSnapshot {
  readonly id: string;
  readonly name: string;
  readonly role: string;
  readonly status: "running" | "done" | "approval" | "idle";
  readonly summary: string;
  readonly permissions: readonly string[];
  readonly terminalPreview?: string;
}

export interface PendingAgentApprovalRequest {
  readonly name: string;
  readonly role?: string;
  readonly purpose: string;
  readonly emoji?: string | null;
  readonly modelId: string;
  readonly reasoningEffort?: string;
  readonly permissionLevel: PermissionLevel;
  readonly question?: string;
}

export interface PendingApproval {
  readonly id: string;
  readonly kind?: "command" | "spawn_sub_agent";
  readonly command: string;
  readonly target: string;
  readonly status: "pending" | "approved" | "denied";
  readonly agentRequest?: PendingAgentApprovalRequest;
  readonly agentId?: string;
  readonly agentChatId?: string | null;
}

export interface StepTrace {
  readonly id: string;
  readonly kind: "thought" | "command" | "edit" | "browser" | "tool" | "header";
  readonly inlineNote?: boolean;
  readonly label: string;
  readonly duration?: string;
  readonly startedAtMs?: number;
  readonly detail?: string;
  readonly command?: string;
  readonly file?: string;
  readonly added?: number;
  readonly removed?: number;
  readonly sync?: "goals" | "plans" | "tasks" | "automations" | "memories";
  readonly chatMode?: ExecutionMode;
  readonly btwQuestion?: string;
  readonly subAgentId?: string;
  readonly subAgentName?: string;
  readonly subAgentChatId?: string | null;
}

export interface DiffSegment {
  readonly kind: "ctx" | "add" | "del";
  readonly text: string;
}

export interface DiffLine {
  readonly oldNum?: number;
  readonly newNum?: number;
  readonly kind: "ctx" | "add" | "del" | "gap";
  readonly text: string;
  readonly segs?: readonly DiffSegment[];
}

export interface DiffFile {
  readonly id: string;
  readonly path: string;
  readonly added: number;
  readonly removed: number;
  readonly staged: boolean;
  readonly status?: string;
  readonly source?: "git" | "tracked";
  readonly isBinary?: boolean;
  readonly lines: readonly DiffLine[];
}

export interface VaultCheckpointItem {
  readonly id: string;
  readonly label: string;
  readonly trigger: "turn" | "command" | "manual" | "rollback" | string;
  readonly createdAt: string;
  readonly createdAtMs: number;
  readonly filesChanged: number;
  readonly added: number;
  readonly removed: number;
  readonly fileCount: number;
}

export interface VaultStats {
  readonly ok: boolean;
  readonly engine: string;
  readonly workspacePath: string;
  readonly checkpoints: number;
  readonly latestCheckpointId?: string | null;
  readonly trackedFiles: number;
  readonly uniqueBlobs: number;
  readonly logicalBytes: number;
  readonly storedBytes: number;
  readonly dedupSavedPct: number;
}

export interface BtwEntry {
  readonly id: string;
  readonly question: string;
  readonly answer: string;
  readonly modelId?: string;
  readonly timestamp?: string;
  readonly ephemeral: true;
}

export interface UserQuestionOption {
  readonly id: string;
  readonly label: string;
  readonly description?: string;
  readonly recommended?: boolean;
}

export interface UserQuestionItem {
  readonly id: string;
  readonly question: string;
  readonly context?: string;
  readonly multiSelect?: boolean;
  readonly allowCustom?: boolean;
  readonly placeholder?: string;
  readonly options: readonly UserQuestionOption[];
}

export interface UserQuestionAnswer {
  readonly questionId: string;
  readonly question: string;
  readonly selected: readonly string[];
  readonly customText?: string;
}

export interface UserQuestionPrompt {
  readonly id: string;
  readonly chatId?: string;
  readonly kind?: "mid" | "final";
  readonly title?: string;
  readonly status: "pending" | "answered" | "skipped" | "cancelled";
  readonly ephemeral?: boolean;
  readonly questions: readonly UserQuestionItem[];
  readonly answers?: readonly UserQuestionAnswer[];
  readonly ephemeralReply?: string;
  readonly ephemeralModelId?: string;
  readonly ephemeralPending?: boolean;
  readonly deliveredToActive?: boolean;
  readonly followupText?: string;
  readonly createdAt?: string;
  readonly answeredAt?: string;
}

export interface ChatMessage {
  readonly id: string;
  readonly role: "user" | "head-agent" | "system";
  readonly kind?: "context_cleared" | "context_compacted" | "call_summary" | string;
  readonly callStatus?: "summarizing" | "done";
  readonly callTranscript?: string;
  readonly compactStats?: {
    readonly beforeTokens: number;
    readonly afterTokens: number;
    readonly compactedCount: number;
    readonly usedFallback?: boolean;
  };
  readonly author: string;
  readonly timestamp: string;
  readonly sentAt?: string;
  readonly text: string;
  readonly attachments?: readonly string[];
  readonly thoughtSummary?: string;
  readonly thinkingStartedAt?: number;
  /** When the backend began the turn (saved replies). */
  readonly turnStartedAtMs?: number;
  readonly thinkingDurationMs?: number;
  readonly answerStartedAt?: number;
  readonly answerDurationMs?: number;
  readonly thinkingTokens?: number;
  readonly answerTokens?: number;
  readonly activeActivity?: {
    readonly kind?: string;
    readonly label: string;
    readonly command?: string;
    readonly cwd?: string;
    readonly file?: string;
  } | null;
  readonly pendingBtw?: readonly string[];
  readonly btwEntries?: readonly BtwEntry[];
  readonly userQuestions?: readonly UserQuestionPrompt[];
  readonly subAgents?: readonly SubAgentRecord[];
  readonly ephemeral?: boolean;
  readonly edited?: boolean;
  readonly isError?: boolean;
  readonly isAlert?: boolean;
  readonly alertTitle?: string;
  readonly steps?: readonly StepTrace[];
  readonly diff?: { readonly file: string; readonly added: number; readonly removed: number };
  readonly approval?: PendingApproval;
  readonly approvals?: readonly PendingApproval[];
  readonly workers?: readonly WorkerSnapshot[];
}

export interface QueuedMessageItem {
  readonly id: string;
  readonly text: string;
  readonly attachments: readonly string[];
  readonly createdAt: string;
}

export interface ChatMemorySharing {
  readonly profile: boolean;
  readonly preference: boolean;
  readonly episodic: boolean;
}

export interface ChatItem {
  readonly id: string;
  readonly title: string;
  readonly groupieId: string | null;
  readonly workspaceName: string;
  readonly workspacePath: string;
  readonly createdAt: string;
  readonly updatedAgo: string;
  readonly lastUsedAt?: string;
  readonly executionEnv: ExecutionEnv;
  readonly gitBranch: string;
  readonly permissionLevel: PermissionLevel;
  readonly modelId: string;
  readonly reasoningEffort?: ReasoningEffort;
  readonly mode: ExecutionMode;
  readonly maxSubAgents?: number;
  readonly compactSizeTokens?: number;
  readonly agentCharacter?: AgentCharacter;
  readonly systemPrompt?: string;
  readonly memorySharing?: ChatMemorySharing;
  readonly isAgentChat?: boolean;
  readonly isBuiltinAgent?: boolean;
  readonly isOrgChat?: boolean;
  readonly orgRole?: string;
  readonly orgNodeId?: string;
  readonly agentId?: string;
  readonly agentName?: string;
  readonly agentRole?: string;
  readonly agentEmoji?: string | null;
  readonly agentPurpose?: string | null;
  readonly managedByAssistant?: boolean;
  readonly status: "idle" | "running" | "approval";
  readonly archived?: boolean;
  readonly changedFiles?: readonly DiffFile[];
  readonly messagesLoaded?: boolean;
  readonly messageCount?: number;
  readonly lastMessagePreview?: string;
  readonly messages: readonly ChatMessage[];
}

export interface AutomationItem {
  readonly id: string;
  readonly kind?: "schedule" | "timer";
  readonly oneShot?: boolean;
  readonly name: string;
  readonly schedule: string;
  readonly prompt?: string;
  readonly alertMessage?: string;
  readonly fireAtMs?: number;
  readonly fireAtIso?: string;
  readonly status?: "scheduled" | "fired";
  readonly acknowledged?: boolean;
  readonly targetGroupie: string;
  readonly enabled: boolean;
  readonly lastRun: string;
  readonly summary: string;
  readonly chatId?: string;
  readonly createdAt?: string;
}

export interface ScheduleAlertItem {
  readonly id: string;
  readonly name: string;
  readonly message: string;
  readonly schedule?: string;
  readonly firedAt?: string;
  readonly chatId?: string;
}

export interface BackgroundRunItem {
  readonly id: string;
  readonly chatId: string;
  readonly name: string;
  readonly command: string;
  readonly cwd: string;
  readonly logPath: string;
  readonly onComplete?: string;
  readonly wakeOnComplete?: boolean;
  readonly status: "running" | "done" | "failed" | "timed_out" | "stopped";
  readonly exitCode?: number | null;
  readonly startedAt: string;
  readonly finishedAt?: string | null;
  readonly durationMs?: number | null;
  readonly outputTail?: string;
}

export interface GoalItem {
  readonly id: string;
  readonly title: string;
  readonly description: string;
  readonly status: "active" | "completed" | "paused";
  readonly targetDate?: string;
  readonly iteration?: number;
  readonly maxIterations?: number;
  readonly verificationNote?: string;
  readonly chatId?: string;
  readonly groupieId?: string | null;
  readonly createdAt?: string;
  readonly updatedAt?: string;
}

export interface PlanStepItem {
  readonly id: string;
  readonly title: string;
  readonly status: "pending" | "in_progress" | "done" | "skipped";
}

export interface PlanItem {
  readonly id: string;
  readonly title: string;
  readonly summary: string;
  readonly goalId?: string;
  readonly status: "draft" | "approved" | "in_progress" | "completed";
  readonly steps: readonly PlanStepItem[];
  readonly chatId?: string;
  readonly groupieId?: string | null;
  readonly createdAt?: string;
  readonly updatedAt?: string;
}

export interface TaskItem {
  readonly id: string;
  readonly title: string;
  readonly description: string;
  readonly status: "todo" | "in_progress" | "done" | "blocked";
  readonly priority: "low" | "medium" | "high";
  readonly goalId?: string;
  readonly planId?: string;
  readonly dueDate?: string;
  readonly chatId?: string;
  readonly groupieId?: string | null;
  readonly createdAt?: string;
  readonly updatedAt?: string;
}

export interface PluginToolSummary {
  readonly name: string;
  readonly description?: string;
  readonly inputSchema?: Record<string, unknown>;
}

export interface PluginItem {
  readonly id: string;
  readonly name: string;
  readonly kind: "Built-in Core" | "MCP Server" | "Local Tool" | (string & {});
  readonly description: string;
  readonly capabilities: readonly string[];
  readonly enabled: boolean;
  readonly version?: string;
  readonly builtIn?: boolean;
  readonly removable?: boolean;
  readonly isolationTier?: "isolated" | "in-process";
  readonly requestedCapabilities?: readonly string[];
  readonly grantedCapabilities?: readonly string[];
  readonly grants?: Readonly<Record<string, boolean>>;
  readonly source?: string;
  readonly sourcePath?: string;
  readonly manifestType?: string;
  readonly entry?: string;
  readonly unsigned?: boolean;
  readonly integrityVerified?: boolean;
  readonly tools?: readonly PluginToolSummary[];
  readonly updatedAt?: string;
}

export interface McpToolSchema {
  readonly name: string;
  readonly description?: string;
  readonly inputSchema?: Record<string, unknown>;
  readonly annotations?: Record<string, unknown>;
}

export interface McpServerItem {
  readonly id: string;
  readonly name: string;
  readonly transport: "stdio" | "http" | "sse";
  readonly enabled: boolean;
  readonly command?: string;
  readonly args?: readonly string[];
  readonly env?: Readonly<Record<string, string>>;
  readonly cwd?: string;
  readonly url?: string;
  readonly headers?: Readonly<Record<string, string>>;
  readonly timeoutMs?: number;
  readonly description?: string;
  readonly status: "disconnected" | "connected" | "error";
  readonly connected?: boolean;
  readonly lastError?: string | null;
  readonly lastConnectedAt?: string | null;
  readonly serverInfo?: { readonly name?: string; readonly version?: string } | null;
  readonly tools: readonly McpToolSchema[];
  readonly toolCount?: number;
  readonly createdAt?: string;
  readonly updatedAt?: string;
}

export interface McpToolCallResult {
  readonly ok: boolean;
  readonly serverId: string;
  readonly toolName: string;
  readonly isError?: boolean;
  readonly content?: readonly unknown[];
  readonly text?: string;
  readonly truncated?: boolean;
  readonly structuredContent?: unknown;
  readonly durationMs?: number;
  readonly raw?: unknown;
}

export interface GitStatusResponse {
  readonly ok: boolean;
  readonly isGitRepo: boolean;
  readonly workspacePath: string;
  readonly branch: string;
  readonly branches: readonly string[];
  readonly ahead: number;
  readonly behind: number;
  readonly changedFiles: readonly DiffFile[];
  readonly diffSource?: "git" | "tracked";
  readonly vaultStats?: VaultStats;
  readonly message?: string;
}

export interface GitBranchesResponse {
  readonly ok: boolean;
  readonly isGitRepo: boolean;
  readonly workspacePath: string;
  readonly currentBranch: string;
  readonly branches: readonly string[];
  readonly message?: string;
}

export interface BrowserState {
  readonly ok?: boolean;
  readonly running: boolean;
  readonly headless: boolean;
  readonly agentControl: boolean;
  readonly mode?: "internal" | "cdp";
  readonly cdpUrl?: string | null;
  readonly cdpPort?: number | null;
  readonly inAppCdpPort?: number | null;
  readonly frameSeq?: number;
  readonly streaming?: boolean;
  readonly axRefCount?: number;
  readonly currentUrl: string;
  readonly title: string;
  readonly screenshotDataUrl: string | null;
  readonly lastScreenshotAt: string | null;
  readonly viewport: { readonly width: number; readonly height: number };
  readonly browserName?: string;
  readonly executablePath?: string;
  readonly networkCount: number;
  readonly consoleCount: number;
  readonly capturesCount?: number;
  readonly canGoBack: boolean;
  readonly canGoForward: boolean;
  readonly lastError?: string | null;
}

export interface BrowserAxRef {
  readonly ref: string;
  readonly role: string;
  readonly name: string;
  readonly value?: string;
  readonly backendNodeId?: number;
}

export interface BrowserAxSnapshot {
  readonly ok: boolean;
  readonly running: boolean;
  readonly url: string;
  readonly title: string;
  readonly refCount: number;
  readonly snapshot: string;
  readonly refs: readonly BrowserAxRef[];
}

export interface BrowserDiscoverResponse {
  readonly ok: boolean;
  readonly activeMode?: "internal" | "cdp";
  readonly activeCdpUrl?: string;
  readonly activeCdpPort?: number;
  readonly internalPort?: number;
  readonly binaries: readonly {
    readonly id: string;
    readonly name: string;
    readonly path: string;
  }[];
  readonly endpoints: readonly {
    readonly port: number;
    readonly cdpUrl: string;
    readonly browser?: string;
    readonly protocolVersion?: string;
    readonly isInternal?: boolean;
    readonly tabCount: number;
    readonly tabs?: readonly {
      readonly id: string;
      readonly title: string;
      readonly url: string;
    }[];
  }[];
}

export interface BrowserDomElement {
  readonly index: number;
  readonly tag: string;
  readonly role?: string;
  readonly type?: string;
  readonly text: string;
  readonly selector: string;
  readonly placeholder?: string;
  readonly href?: string;
  readonly disabled?: boolean;
  readonly inViewport?: boolean;
  readonly boundingBox?: {
    readonly x: number;
    readonly y: number;
    readonly width: number;
    readonly height: number;
  };
}

export interface BrowserDomSnapshot {
  readonly ok: boolean;
  readonly running: boolean;
  readonly url: string;
  readonly title: string;
  readonly lang?: string;
  readonly viewport?: { readonly width: number; readonly height: number };
  readonly scroll?: { readonly x: number; readonly y: number };
  readonly summary?: {
    readonly headings?: readonly { readonly level: number; readonly text: string }[];
    readonly counts?: Readonly<Record<string, number>>;
  };
  readonly textPreview?: string;
  readonly outline?: string;
  readonly interactiveCount: number;
  readonly elements: readonly BrowserDomElement[];
}

export interface BrowserNetworkEntry {
  readonly id: string;
  readonly method: string;
  readonly url: string;
  readonly status?: number;
  readonly statusText?: string;
  readonly ok?: boolean;
  readonly durationMs?: number;
  readonly resourceType?: string;
  readonly contentType?: string;
  readonly sizeBytes?: number;
  readonly failed?: boolean;
  readonly failureText?: string;
  readonly timestamp?: string;
}

export interface BrowserConsoleEntry {
  readonly id: string;
  readonly level: string;
  readonly text: string;
  readonly location?: string;
  readonly timestamp?: string;
}

export interface BrowserNetworkResponse {
  readonly ok: boolean;
  readonly running: boolean;
  readonly network: readonly BrowserNetworkEntry[];
  readonly console: readonly BrowserConsoleEntry[];
  readonly networkCount: number;
  readonly consoleCount: number;
}

export interface ComputerBounds {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

export interface ComputerWindowInfo {
  readonly hwnd: string;
  readonly title: string;
  readonly processName: string;
  readonly pid: number;
  readonly windowClass?: string;
  readonly focused: boolean;
  readonly minimized: boolean;
  readonly bounds: ComputerBounds;
}

export interface ComputerScreenshot {
  readonly width: number;
  readonly height: number;
  readonly monitorWidth: number;
  readonly monitorHeight: number;
  readonly originX?: number;
  readonly originY?: number;
  readonly region?: ComputerBounds;
  readonly format: string;
  readonly captureMode?: string;
  readonly warning?: string;
  readonly dataUrl: string;
  readonly capturedAt: string;
}

export interface ComputerAuditEntry {
  readonly id?: string;
  readonly timestamp: string;
  readonly action: string;
  readonly target: string;
  readonly dryRun: boolean;
  readonly status: string;
  readonly result: string;
  readonly durationMs?: number;
}

export interface ComputerState {
  readonly ok?: boolean;
  readonly armed: boolean;
  readonly taskLabel?: string;
  readonly armedAt?: string | null;
  readonly armedExpiresAt?: string | null;
  readonly busy?: boolean;
  readonly platform?: string;
  readonly nativeAvailable?: boolean;
  readonly screenResolution?: {
    readonly x: number;
    readonly y: number;
    readonly width: number;
    readonly height: number;
    readonly scale?: number;
  } | null;
  readonly latestScreenshot?: ComputerScreenshot | null;
  readonly recentActions: readonly ComputerAuditEntry[];
  readonly screenAgentDetected: boolean;
  readonly screenAgentPath?: string;
}

export interface ComputerPlanPreviewRow {
  readonly index: number;
  readonly action: string;
  readonly target: string;
  readonly mutating: boolean;
  readonly valid: boolean;
  readonly summary: string;
  readonly warnings: readonly string[];
}

export interface ComputerPlanStepResult {
  readonly index: number;
  readonly action: string;
  readonly target: string;
  readonly status: string;
  readonly durationMs: number;
  readonly error?: string;
  readonly output?: unknown;
}

export interface ComputerPlanResponse {
  readonly ok: boolean;
  readonly dryRun: boolean;
  readonly executed: boolean;
  readonly armed: boolean;
  readonly wouldRequireArm: boolean;
  readonly allValid: boolean;
  readonly aborted: boolean;
  readonly totalSteps: number;
  readonly completedSteps: number;
  readonly preview: readonly ComputerPlanPreviewRow[];
  readonly results: readonly ComputerPlanStepResult[];
  readonly latestScreenshot?: ComputerScreenshot;
  readonly recentActions: readonly ComputerAuditEntry[];
}

export * from "./typesExtended";

export interface UiSettings {
  readonly theme?: ThemeMode;
  readonly nickname?: string;
  readonly email?: string;
  readonly autoApproveSafeShell?: boolean;
  readonly browserHeadless?: boolean;
  readonly computerSkillEnabled?: boolean;
  readonly browserSkillEnabled?: boolean;
  readonly notifyOnComplete?: boolean;
  readonly notifyOnApproval?: boolean;
  readonly notifySound?: boolean;
  readonly autoArchiveDays?: number | null;
  readonly autoDeleteArchivedDays?: number | null;
  readonly defaultChatSystemPrompt?: string;
  readonly defaultChatFolder?: string;
  readonly defaultFolderConfigured?: boolean;
}

export interface AssistantProfile {
  readonly name: string;
  readonly modelId: string;
  readonly reasoning: ReasoningEffort;
  readonly instructions: string;
  readonly mode: ExecutionMode;
  readonly permissionLevel?: PermissionLevel;
  readonly maxSubAgents?: number;
  readonly compactSizeTokens?: number;
  readonly agentCharacter?: AgentCharacter;
  readonly voiceId?: string;
  readonly messages: readonly ChatMessage[];
}
