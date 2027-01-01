import {
  ApiError,
  apiFetch,
  ensureApiConnection,
  getApiAuthHeaders,
  resolveApiUrl,
  type BootstrapResponse,
  type PowerShellRunResponse,
} from "./apiClient";
import { chatRegistry } from "../chatCreation";
import type {
  AgentCharacter,
  AssistantProfile,
  BackendHealthStatus,
  BackgroundRunItem,
  BtwEntry,
  ChatItem,
  ChatMessage,
  ExecutionEnv,
  ExecutionMode,
  GroupieProject,
  HarnessBridgeStatus,
  MemoryEntry,
  MemoryMode,
  ModelCapabilityItem,
  PendingApproval,
  PermissionLevel,
  SubAgentRecord,
  UserQuestionAnswer,
  UserQuestionPrompt,
} from "../../types";

export const coreApi = {
  // Health, Bridge & Bootstrap
  health: () => apiFetch<BackendHealthStatus>("/api/health", { timeoutMs: 8_000 }),
  system: {
    voiceTyping: () =>
      apiFetch<{ readonly ok: boolean; readonly triggered?: boolean }>("/api/system/voice-typing", {
        method: "POST",
        body: {},
        timeoutMs: 4_000,
      }),
  },
  runs: {
    list: () => apiFetch<{ readonly ok: boolean; readonly runs: readonly BackgroundRunItem[] }>("/api/runs"),
    stop: (runId: string) =>
      apiFetch<{ readonly ok: boolean; readonly run: BackgroundRunItem; readonly runs: readonly BackgroundRunItem[] }>(
        `/api/runs/${encodeURIComponent(runId)}/stop`,
        { method: "POST", body: {} },
      ),
  },
  wakes: {
    ack: (wakeId: string) =>
      apiFetch<{ readonly ok: boolean }>(`/api/wakes/${encodeURIComponent(wakeId)}/ack`, {
        method: "POST",
        body: {},
      }),
  },
  harnessBridgeStatus: () =>
    apiFetch<HarnessBridgeStatus>("/api/harness-bridge/status", { timeoutMs: 6_000 }),
  bootstrap: () => apiFetch<BootstrapResponse>("/api/bootstrap", { timeoutMs: 10_000 }),
  models: {
    capabilities: (refresh = false) =>
      apiFetch<{ readonly ok: boolean; readonly models: readonly ModelCapabilityItem[] }>(
        refresh ? "/api/models/capabilities?refresh=1" : "/api/models/capabilities",
        { timeoutMs: 12_000 },
      ),
  },

  // Groupies (Projects)
  groupies: {
    list: () => apiFetch<{ readonly ok: boolean; readonly groupies: readonly GroupieProject[] }>("/api/groupies"),
    create: (payload: {
      readonly name: string;
      readonly workspacePath: string;
      readonly memoryType: MemoryMode;
      readonly description?: string;
      readonly agentInstructions?: string;
    }) =>
      apiFetch<{ readonly ok: boolean; readonly groupie: GroupieProject }>("/api/groupies", {
        method: "POST",
        body: payload,
      }),
    update: (
      groupieId: string,
      patch: Partial<
        Pick<
          GroupieProject,
          "name" | "description" | "workspacePath" | "memoryType" | "agentInstructions"
        >
      >,
    ) =>
      apiFetch<{
        readonly ok: boolean;
        readonly groupie: GroupieProject;
        readonly chats?: readonly ChatItem[];
      }>(`/api/groupies/${encodeURIComponent(groupieId)}`, {
        method: "PATCH",
        body: patch,
      }),
    remove: (groupieId: string) =>
      apiFetch<{ readonly ok: boolean; readonly deleted: boolean }>(
        `/api/groupies/${encodeURIComponent(groupieId)}`,
        { method: "DELETE" },
      ),
    addMemory: (
      groupieId: string,
      payload: {
        readonly title: string;
        readonly content: string;
        readonly tier?: "user_profile" | "preference" | "episodic";
        readonly pinned?: boolean;
      },
    ) =>
      apiFetch<{
        readonly ok: boolean;
        readonly groupie: GroupieProject;
        readonly memory: MemoryEntry;
      }>(`/api/groupies/${encodeURIComponent(groupieId)}/memories`, {
        method: "POST",
        body: payload,
      }),
    updateMemory: (
      groupieId: string,
      memId: string,
      patch: { readonly pinned?: boolean; readonly title?: string; readonly content?: string },
    ) =>
      apiFetch<{ readonly ok: boolean; readonly groupie: GroupieProject }>(
        `/api/groupies/${encodeURIComponent(groupieId)}/memories/${encodeURIComponent(memId)}`,
        { method: "PATCH", body: patch },
      ),
    deleteMemory: (groupieId: string, memId: string) =>
      apiFetch<{ readonly ok: boolean; readonly groupie: GroupieProject }>(
        `/api/groupies/${encodeURIComponent(groupieId)}/memories/${encodeURIComponent(memId)}`,
        { method: "DELETE" },
      ),
    addFile: (
      groupieId: string,
      payload: {
        readonly name: string;
        readonly path: string;
        readonly snippet?: string;
        readonly kind?: string;
        readonly contentBase64?: string;
        readonly sizeBytes?: number;
      },
    ) =>
      apiFetch<{ readonly ok: boolean; readonly groupie: GroupieProject }>(
        `/api/groupies/${encodeURIComponent(groupieId)}/files`,
        { method: "POST", body: payload },
      ),
    deleteFile: (groupieId: string, fileId: string) =>
      apiFetch<{ readonly ok: boolean; readonly groupie: GroupieProject }>(
        `/api/groupies/${encodeURIComponent(groupieId)}/files/${encodeURIComponent(fileId)}`,
        { method: "DELETE" },
      ),
  },

  // Chats
  chats: {
    list: () => apiFetch<{ readonly ok: boolean; readonly chats: readonly ChatItem[] }>("/api/chats"),
    get: (chatId: string) =>
      apiFetch<{ readonly ok: boolean; readonly chat: ChatItem }>(
        `/api/chats/${encodeURIComponent(chatId)}`,
      ),
    create: (payload: {
      readonly id?: string;
      readonly groupieId: string | null;
      readonly title?: string;
      readonly workspacePath?: string;
      readonly workspaceName?: string;
      readonly executionEnv?: ExecutionEnv;
      readonly permissionLevel?: PermissionLevel;
      readonly modelId?: string;
      readonly reasoningEffort?: import("../../types").ReasoningEffort;
      readonly mode?: ExecutionMode;
      readonly maxSubAgents?: number;
      readonly compactSizeTokens?: number;
      readonly agentCharacter?: AgentCharacter;
      readonly systemPrompt?: string;
      readonly memorySharing?: import("../../types").ChatMemorySharing;
      readonly messages?: readonly ChatMessage[];
    }) =>
      apiFetch<{ readonly ok: boolean; readonly chat: ChatItem }>("/api/chats", {
        method: "POST",
        body: payload,
      }),
    update: (
      chatId: string,
      patch: Partial<
        Pick<
          ChatItem,
          | "title"
          | "groupieId"
          | "executionEnv"
          | "gitBranch"
          | "permissionLevel"
          | "modelId"
          | "reasoningEffort"
          | "mode"
          | "maxSubAgents"
          | "compactSizeTokens"
          | "agentCharacter"
          | "systemPrompt"
          | "memorySharing"
          | "status"
          | "archived"
          | "messages"
          | "workspacePath"
          | "workspaceName"
        >
      >,
    ) =>
      apiFetch<{ readonly ok: boolean; readonly chat: ChatItem }>(
        `/api/chats/${encodeURIComponent(chatId)}`,
        { method: "PATCH", body: patch },
      ),
    sendBtw: (
      chatId: string,
      text: string,
      opts?: { readonly modelId?: string; readonly workspacePath?: string },
    ) =>
      apiFetch<{
        readonly ok: boolean;
        readonly chatId: string;
        readonly entry?: BtwEntry;
        readonly queued?: boolean;
        readonly ephemeral: true;
        readonly attachedToActive?: boolean;
      }>(`/api/chats/${encodeURIComponent(chatId)}/btw`, {
        method: "POST",
        body: {
          text,
          ...(opts?.modelId ? { modelId: opts.modelId } : {}),
          ...(opts?.workspacePath ? { workspacePath: opts.workspacePath } : {}),
        },
        timeoutMs: 60_000,
      }),
    answerQuestion: (
      chatId: string,
      questionId: string,
      payload: {
        readonly answers?: readonly UserQuestionAnswer[];
        readonly skipped?: boolean;
        readonly modelId?: string;
      },
    ) =>
      apiFetch<{
        readonly ok: boolean;
        readonly chatId: string;
        readonly questionId: string;
        readonly kind: "mid" | "final";
        readonly status: "answered" | "skipped";
        readonly ephemeral: true;
        readonly deliveredToActive: boolean;
        readonly wakeAgent: boolean;
        readonly ephemeralReply?: string | null;
        readonly ephemeralModelId?: string | null;
        readonly followupText?: string;
      }>(
        `/api/chats/${encodeURIComponent(chatId)}/questions/${encodeURIComponent(questionId)}/answer`,
        { method: "POST", body: payload, timeoutMs: 45_000 },
      ),
    sendMessage: (
      chatId: string,
      payload: { readonly text: string; readonly attachments?: readonly string[] },
      signal?: AbortSignal,
    ) =>
      apiFetch<{
        readonly ok: boolean;
        readonly chat: ChatItem;
        readonly userMessage: ChatMessage;
        readonly assistantMessage: ChatMessage;
        readonly providerUsed?: string;
      }>(`/api/chats/${encodeURIComponent(chatId)}/messages`, {
        method: "POST",
        body: payload,
        timeoutMs: 90_000,
        signal,
      }),
    sendMessageStream: async (
      chatId: string,
      payload: {
        readonly text: string;
        readonly attachments?: readonly string[];
        readonly modelId?: string;
        readonly reasoningEffort?: string;
        readonly permissionLevel?: PermissionLevel;
        readonly mode?: ExecutionMode;
        readonly maxSubAgents?: number;
        readonly compactSizeTokens?: number;
        readonly agentCharacter?: AgentCharacter;
        readonly systemPrompt?: string;
        readonly memorySharing?: import("../../types").ChatMemorySharing;
        readonly ephemeralInput?: boolean;
        readonly edited?: boolean;
        readonly canvas?: {
          readonly title?: string;
          readonly kind?: string;
          readonly content?: string;
        };
      },
      handlers: {
        readonly onThinking?: (delta: string) => void;
        readonly onToken?: (delta: string) => void;
        readonly onTitle?: (title: string) => void;
        readonly onActivity?: (activity: {
          readonly kind?: string;
          readonly label?: string;
          readonly command?: string;
          readonly cwd?: string;
          readonly file?: string;
          readonly clear?: boolean;
          readonly closing?: boolean;
          readonly url?: string;
          readonly newTab?: boolean;
          readonly headless?: boolean;
          readonly openPanel?: boolean;
          readonly cursor?: {
            readonly x?: number | null;
            readonly y?: number | null;
            readonly selector?: string | null;
            readonly text?: string | null;
            readonly label?: string | null;
            readonly clicking?: boolean;
            readonly performClick?: boolean;
          };
        }) => void;
        readonly onStep?: (step: {
          readonly id: string;
          readonly kind: "thought" | "edit" | "command" | "browser" | "tool" | "header";
          readonly inlineNote?: boolean;
          readonly startedAtMs?: number;
          readonly label: string;
          readonly detail?: string;
          readonly duration?: string;
          readonly command?: string;
          readonly file?: string;
          readonly added?: number;
          readonly removed?: number;
          readonly url?: string;
          readonly newTab?: boolean;
          readonly headless?: boolean;
          readonly openPanel?: boolean;
          readonly closeBrowser?: boolean;
          readonly allTabs?: boolean;
          readonly sync?: "goals" | "plans" | "tasks" | "automations" | "memories";
          readonly vaultChanged?: boolean;
          readonly chatMode?: ExecutionMode;
          readonly btwQuestion?: string;
          readonly subAgentId?: string;
          readonly subAgentName?: string;
          readonly subAgentChatId?: string | null;
          readonly cursor?: {
            readonly x?: number | null;
            readonly y?: number | null;
            readonly selector?: string | null;
            readonly text?: string | null;
            readonly label?: string | null;
            readonly clicking?: boolean;
            readonly performClick?: boolean;
          };
        }) => void;
        readonly onQuestion?: (prompt: UserQuestionPrompt) => void;
        readonly onQuestionResolved?: (payload: {
          readonly id: string;
          readonly status: "answered" | "skipped" | "cancelled";
          readonly answers?: readonly UserQuestionAnswer[];
        }) => void;
        readonly onQuestionsDismissed?: (ids: readonly string[]) => void;
        readonly onSubAgent?: (agent: SubAgentRecord) => void;
        readonly onCompactStart?: (payload: { readonly label?: string; readonly auto?: boolean }) => void;
        readonly onCompactDone?: (payload: { readonly marker?: ChatMessage; readonly detail?: string }) => void;
        readonly onCompactError?: (payload: { readonly reason?: string; readonly isError?: boolean }) => void;
        readonly onDone?: (chat: ChatItem) => void;
      },
      signal?: AbortSignal,
    ): Promise<ChatItem | null> => {
      await ensureApiConnection();
      // Wait for a chat that is still being created.
      await chatRegistry.gate(chatId, false, () => Promise.resolve());
      let res: Response;
      try {
        res = await fetch(
          resolveApiUrl(`/api/chats/${encodeURIComponent(chatId)}/messages/stream`),
          {
            method: "POST",
            headers: { "content-type": "application/json", ...getApiAuthHeaders() },
            body: JSON.stringify(payload),
            signal,
          },
        );
      } catch (err) {
        if (signal?.aborted || (err instanceof Error && err.name === "AbortError")) {
          throw new ApiError(0, "ABORTED", "Request aborted");
        }
        throw err;
      }
      if (!res.ok || !res.body) {
        throw new ApiError(res.status, "STREAM_ERROR", `Request failed (HTTP ${res.status})`);
      }
      const reader = res.body.getReader();
      const decoder = new TextDecoder();
      let buffer = "";
      let eventName = "message";
      let finalChat: ChatItem | null = null;

      try {
        while (true) {
          const { value, done } = await reader.read();
          if (done) break;
          buffer += decoder.decode(value, { stream: true });
          let nlIdx: number;
          while ((nlIdx = buffer.indexOf("\n")) !== -1) {
            const rawLine = buffer.slice(0, nlIdx).replace(/\r$/, "");
            buffer = buffer.slice(nlIdx + 1);
            if (rawLine === "") {
              eventName = "message";
              continue;
            }
            if (rawLine.startsWith("event:")) {
              eventName = rawLine.slice(6).trim();
            } else if (rawLine.startsWith("data:")) {
              const rawData = rawLine.slice(5).trim();
              if (!rawData) continue;
              try {
                const parsed = JSON.parse(rawData) as Record<string, unknown>;
                if (eventName === "thinking" && typeof parsed.delta === "string") {
                  handlers.onThinking?.(parsed.delta);
                } else if (eventName === "token" && typeof parsed.delta === "string") {
                  handlers.onToken?.(parsed.delta);
                } else if (eventName === "title" && typeof parsed.title === "string") {
                  handlers.onTitle?.(parsed.title);
                } else if (eventName === "activity") {
                  handlers.onActivity?.(parsed as never);
                } else if (eventName === "step" && typeof parsed.label === "string") {
                  handlers.onStep?.(parsed as never);
                } else if (eventName === "question" && typeof parsed.id === "string") {
                  handlers.onQuestion?.(parsed as unknown as UserQuestionPrompt);
                } else if (eventName === "question_resolved" && typeof parsed.id === "string") {
                  handlers.onQuestionResolved?.(
                    parsed as unknown as {
                      readonly id: string;
                      readonly status: "answered" | "skipped" | "cancelled";
                      readonly answers?: readonly UserQuestionAnswer[];
                    },
                  );
                } else if (eventName === "questions_dismissed" && Array.isArray(parsed.ids)) {
                  handlers.onQuestionsDismissed?.(
                    parsed.ids.filter((x): x is string => typeof x === "string"),
                  );
                } else if (eventName === "sub_agent" && typeof parsed.id === "string") {
                  handlers.onSubAgent?.(parsed as unknown as SubAgentRecord);
                } else if (eventName === "compact_start") {
                  handlers.onCompactStart?.(
                    parsed as unknown as { readonly label?: string; readonly auto?: boolean },
                  );
                } else if (eventName === "compact_done") {
                  handlers.onCompactDone?.(
                    parsed as unknown as { readonly marker?: ChatMessage; readonly detail?: string },
                  );
                } else if (eventName === "compact_error") {
                  handlers.onCompactError?.(
                    parsed as unknown as { readonly reason?: string; readonly isError?: boolean },
                  );
                } else if (eventName === "done" && parsed.chat) {
                  finalChat = parsed.chat as ChatItem;
                  handlers.onDone?.(finalChat);
                } else if (eventName === "error") {
                  throw new ApiError(
                    500,
                    "STREAM_MODEL_ERROR",
                    typeof parsed.error === "string" ? parsed.error : "Model streaming failed.",
                  );
                }
              } catch (err) {
                if (err instanceof ApiError) throw err;
              }
            }
          }
        }
      } catch (err) {
        if (signal?.aborted || (err instanceof Error && err.name === "AbortError")) {
          throw new ApiError(0, "ABORTED", "Request aborted");
        }
        throw err;
      }
      return finalChat;
    },
    decideApproval: (
      chatId: string,
      messageId: string,
      payload: { readonly decision: "approved" | "denied"; readonly tabId?: string },
    ) =>
      apiFetch<{
        readonly ok: boolean;
        readonly chat: ChatItem;
        readonly psResult?: PowerShellRunResponse | null;
      }>(
        `/api/chats/${encodeURIComponent(chatId)}/approvals/${encodeURIComponent(messageId)}`,
        { method: "POST", body: payload, timeoutMs: 60_000 },
      ),
    compact: (chatId: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly compacted: boolean;
        readonly reason?: string;
        readonly chat?: ChatItem;
        readonly beforeTokens?: number;
        readonly afterTokens?: number;
        readonly compactedCount?: number;
        readonly usedFallback?: boolean;
      }>(`/api/chats/${encodeURIComponent(chatId)}/compact`, {
        method: "POST",
        timeoutMs: 90_000,
      }),
    delete: (chatId: string) =>
      apiFetch<{ readonly ok: boolean; readonly deleted: boolean; readonly id: string }>(
        `/api/chats/${encodeURIComponent(chatId)}`,
        { method: "DELETE" },
      ),
  },

  // My Assistant
  assistant: {
    get: () =>
      apiFetch<{
        readonly ok: boolean;
        readonly assistant: AssistantProfile;
        readonly memories: readonly MemoryEntry[];
        readonly headState?: import("../../types").HeadStateCard;
      }>("/api/assistant"),
    clearContext: () =>
      apiFetch<{
        readonly ok: boolean;
        readonly assistant: AssistantProfile;
        readonly memories: readonly MemoryEntry[];
        readonly headState: import("../../types").HeadStateCard;
      }>("/api/assistant/clear-context", { method: "POST" }),
    stopSubAgent: (agentId: string) =>
      apiFetch<{ readonly ok: boolean; readonly stopped: boolean; readonly agentId: string }>(
        `/api/assistant/sub-agents/${encodeURIComponent(agentId)}/stop`,
        { method: "POST" },
      ),
    update: (patch: Partial<Omit<AssistantProfile, "messages">>) =>
      apiFetch<{ readonly ok: boolean; readonly assistant: AssistantProfile }>("/api/assistant", {
        method: "PATCH",
        body: patch,
      }),
    stop: () =>
      apiFetch<{ readonly ok: boolean }>("/api/assistant/stop", { method: "POST" }),
    sendMessage: (
      payload: {
        readonly text: string;
        readonly attachments?: readonly string[];
        readonly modelId?: string;
        readonly reasoningEffort?: string;
        readonly permissionLevel?: PermissionLevel;
        readonly mode?: ExecutionMode;
        readonly maxSubAgents?: number;
        readonly compactSizeTokens?: number;
        readonly agentCharacter?: AgentCharacter;
        readonly workspacePath?: string;
        readonly voiceCall?: boolean;
        readonly ephemeralInput?: boolean;
        readonly edited?: boolean;
        readonly clientRunId?: string;
        readonly canvas?: {
          readonly title?: string;
          readonly kind?: string;
          readonly content?: string;
        };
      },
      signal?: AbortSignal,
    ) =>
      apiFetch<{
        readonly ok: boolean;
        readonly assistant: AssistantProfile;
        readonly memories?: readonly MemoryEntry[];
        readonly modelUsed?: string;
        readonly providerUsed?: string;
      }>("/api/assistant/messages", {
        method: "POST",
        body: payload,
        timeoutMs: 600_000,
        signal,
      }),
    sendBtw: (text: string, opts?: { readonly modelId?: string; readonly workspacePath?: string }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly chatId: string;
        readonly entry?: BtwEntry;
        readonly queued?: boolean;
        readonly ephemeral: true;
        readonly attachedToActive?: boolean;
      }>("/api/assistant/btw", {
        method: "POST",
        body: {
          text,
          ...(opts?.modelId ? { modelId: opts.modelId } : {}),
          ...(opts?.workspacePath ? { workspacePath: opts.workspacePath } : {}),
        },
        timeoutMs: 60_000,
      }),
    answerQuestion: (
      questionId: string,
      payload: {
        readonly answers?: readonly UserQuestionAnswer[];
        readonly skipped?: boolean;
        readonly modelId?: string;
      },
    ) =>
      apiFetch<{
        readonly ok: boolean;
        readonly chatId: string;
        readonly questionId: string;
        readonly kind: "mid" | "final";
        readonly status: "answered" | "skipped";
        readonly ephemeral: true;
        readonly deliveredToActive: boolean;
        readonly wakeAgent: boolean;
        readonly ephemeralReply?: string | null;
        readonly ephemeralModelId?: string | null;
        readonly followupText?: string;
      }>(`/api/assistant/questions/${encodeURIComponent(questionId)}/answer`, {
        method: "POST",
        body: payload,
        timeoutMs: 45_000,
      }),
    sendMessageStream: async (
      payload: {
        readonly text: string;
        readonly attachments?: readonly string[];
        readonly modelId?: string;
        readonly reasoningEffort?: string;
        readonly permissionLevel?: PermissionLevel;
        readonly mode?: ExecutionMode;
        readonly maxSubAgents?: number;
        readonly compactSizeTokens?: number;
        readonly agentCharacter?: AgentCharacter;
        readonly workspacePath?: string;
        readonly clientRunId?: string;
        readonly voiceCall?: boolean;
        readonly ephemeralInput?: boolean;
        readonly edited?: boolean;
        readonly canvas?: {
          readonly title?: string;
          readonly kind?: string;
          readonly content?: string;
        };
      },
      handlers: {
        readonly onThinking?: (delta: string) => void;
        readonly onToken?: (delta: string) => void;
        readonly onActivity?: (activity: {
          readonly kind?: string;
          readonly label?: string;
          readonly command?: string;
          readonly cwd?: string;
          readonly file?: string;
          readonly clear?: boolean;
          readonly closing?: boolean;
          readonly url?: string;
          readonly newTab?: boolean;
          readonly headless?: boolean;
          readonly openPanel?: boolean;
          readonly cursor?: {
            readonly x?: number | null;
            readonly y?: number | null;
            readonly selector?: string | null;
            readonly text?: string | null;
            readonly label?: string | null;
            readonly clicking?: boolean;
            readonly performClick?: boolean;
          };
        }) => void;
        readonly onStep?: (step: {
          readonly id: string;
          readonly kind: "thought" | "edit" | "command" | "browser" | "tool" | "header";
          readonly inlineNote?: boolean;
          readonly startedAtMs?: number;
          readonly label: string;
          readonly detail?: string;
          readonly duration?: string;
          readonly command?: string;
          readonly file?: string;
          readonly added?: number;
          readonly removed?: number;
          readonly url?: string;
          readonly newTab?: boolean;
          readonly headless?: boolean;
          readonly openPanel?: boolean;
          readonly closeBrowser?: boolean;
          readonly allTabs?: boolean;
          readonly sync?: "goals" | "plans" | "tasks" | "automations" | "memories";
          readonly vaultChanged?: boolean;
          readonly chatMode?: ExecutionMode;
          readonly btwQuestion?: string;
          readonly subAgentId?: string;
          readonly subAgentName?: string;
          readonly subAgentChatId?: string | null;
          readonly cursor?: {
            readonly x?: number | null;
            readonly y?: number | null;
            readonly selector?: string | null;
            readonly text?: string | null;
            readonly label?: string | null;
            readonly clicking?: boolean;
            readonly performClick?: boolean;
          };
        }) => void;
        readonly onQuestion?: (prompt: UserQuestionPrompt) => void;
        readonly onQuestionResolved?: (payload: {
          readonly id: string;
          readonly status: "answered" | "skipped" | "cancelled";
          readonly answers?: readonly UserQuestionAnswer[];
        }) => void;
        readonly onQuestionsDismissed?: (ids: readonly string[]) => void;
        readonly onSubAgent?: (agent: SubAgentRecord) => void;
        readonly onApproval?: (approval: PendingApproval) => void;
        readonly onDone?: (result: {
          readonly assistant: AssistantProfile;
          readonly memories?: readonly MemoryEntry[];
        }) => void;
      },
      signal?: AbortSignal,
    ): Promise<{
      readonly assistant: AssistantProfile;
      readonly memories?: readonly MemoryEntry[];
    } | null> => {
      await ensureApiConnection();
      let res: Response;
      try {
        res = await fetch(resolveApiUrl("/api/assistant/messages/stream"), {
          method: "POST",
          headers: { "content-type": "application/json", ...getApiAuthHeaders() },
          body: JSON.stringify(payload),
          signal,
        });
      } catch (err) {
        if (signal?.aborted || (err instanceof Error && err.name === "AbortError")) {
          throw new ApiError(0, "ABORTED", "Request aborted");
        }
        throw err;
      }
      if (!res.ok || !res.body) {
        throw new ApiError(res.status, "STREAM_ERROR", `Request failed (HTTP ${res.status})`);
      }
      const reader = res.body.getReader();
      const decoder = new TextDecoder();
      let buffer = "";
      let eventName = "message";
      let finalResult: {
        readonly assistant: AssistantProfile;
        readonly memories?: readonly MemoryEntry[];
      } | null = null;

      try {
        while (true) {
          const { value, done } = await reader.read();
          if (done) break;
          buffer += decoder.decode(value, { stream: true });
          let nlIdx: number;
          while ((nlIdx = buffer.indexOf("\n")) !== -1) {
            const rawLine = buffer.slice(0, nlIdx).replace(/\r$/, "");
            buffer = buffer.slice(nlIdx + 1);
            if (rawLine === "") {
              eventName = "message";
              continue;
            }
            if (rawLine.startsWith("event:")) {
              eventName = rawLine.slice(6).trim();
            } else if (rawLine.startsWith("data:")) {
              const rawData = rawLine.slice(5).trim();
              if (!rawData) continue;
              try {
                const parsed = JSON.parse(rawData) as Record<string, unknown>;
                if (eventName === "thinking" && typeof parsed.delta === "string") {
                  handlers.onThinking?.(parsed.delta);
                } else if (eventName === "token" && typeof parsed.delta === "string") {
                  handlers.onToken?.(parsed.delta);
                } else if (eventName === "activity") {
                  handlers.onActivity?.(parsed as never);
                } else if (eventName === "step" && typeof parsed.label === "string") {
                  handlers.onStep?.(parsed as never);
                } else if (eventName === "question" && typeof parsed.id === "string") {
                  handlers.onQuestion?.(parsed as unknown as UserQuestionPrompt);
                } else if (eventName === "question_resolved" && typeof parsed.id === "string") {
                  handlers.onQuestionResolved?.(
                    parsed as unknown as {
                      readonly id: string;
                      readonly status: "answered" | "skipped" | "cancelled";
                      readonly answers?: readonly UserQuestionAnswer[];
                    },
                  );
                } else if (eventName === "questions_dismissed" && Array.isArray(parsed.ids)) {
                  handlers.onQuestionsDismissed?.(
                    parsed.ids.filter((x): x is string => typeof x === "string"),
                  );
                } else if (eventName === "sub_agent" && typeof parsed.id === "string") {
                  handlers.onSubAgent?.(parsed as unknown as SubAgentRecord);
                } else if (eventName === "approval" && typeof parsed.id === "string") {
                  handlers.onApproval?.(parsed as unknown as PendingApproval);
                } else if (eventName === "done" && parsed.assistant) {
                  finalResult = {
                    assistant: parsed.assistant as AssistantProfile,
                    ...(Array.isArray(parsed.memories)
                      ? { memories: parsed.memories as readonly MemoryEntry[] }
                      : {}),
                  };
                  handlers.onDone?.(finalResult);
                } else if (eventName === "error") {
                  throw new ApiError(
                    500,
                    "STREAM_MODEL_ERROR",
                    typeof parsed.error === "string" ? parsed.error : "Model streaming failed.",
                  );
                }
              } catch (err) {
                if (err instanceof ApiError) throw err;
              }
            }
          }
        }
      } catch (err) {
        if (signal?.aborted || (err instanceof Error && err.name === "AbortError")) {
          throw new ApiError(0, "ABORTED", "Request aborted");
        }
        throw err;
      }
      return finalResult;
    },
    startCall: () =>
      apiFetch<{
        readonly ok: boolean;
        readonly callId: string;
        readonly startedAt: string;
        readonly modelId?: string;
      }>("/api/assistant/call/start", { method: "POST", body: {} }),
    endCall: (callId?: string | null) =>
      apiFetch<{
        readonly ok: boolean;
        readonly assistant?: AssistantProfile;
        readonly summaryMessageId?: string | null;
      }>("/api/assistant/call/end", {
        method: "POST",
        body: callId ? { callId } : {},
      }),
    streamCallTurn: async (
      payload: {
        readonly callId?: string | null;
        readonly text: string;
        readonly modelId?: string;
        readonly reasoningEffort?: string;
      },
      handlers: {
        readonly onToken?: (delta: string) => void;
        readonly onActivity?: (activity: {
          readonly kind?: string;
          readonly label?: string;
          readonly clear?: boolean;
        }) => void;
        readonly onDone?: (result: {
          readonly callId: string;
          readonly reply: string;
          readonly callMessages: readonly {
            readonly id: string;
            readonly role: "user" | "head-agent" | string;
            readonly author?: string;
            readonly text: string;
            readonly timestamp?: string;
          }[];
        }) => void;
      },
      signal?: AbortSignal,
    ): Promise<void> => {
      await ensureApiConnection();
      const res = await fetch(resolveApiUrl("/api/assistant/call/stream"), {
        method: "POST",
        headers: { "content-type": "application/json", ...getApiAuthHeaders() },
        body: JSON.stringify(payload),
        signal,
      });
      if (!res.ok || !res.body) {
        throw new ApiError(res.status, "STREAM_ERROR", `Call stream failed (HTTP ${res.status})`);
      }
      const reader = res.body.getReader();
      const decoder = new TextDecoder();
      let buffer = "";
      let eventName = "message";
      try {
        while (true) {
          const { value, done } = await reader.read();
          if (done) break;
          buffer += decoder.decode(value, { stream: true });
          let nlIdx: number;
          while ((nlIdx = buffer.indexOf("\n")) !== -1) {
            const rawLine = buffer.slice(0, nlIdx).replace(/\r$/, "");
            buffer = buffer.slice(nlIdx + 1);
            if (rawLine === "") {
              eventName = "message";
              continue;
            }
            if (rawLine.startsWith("event:")) {
              eventName = rawLine.slice(6).trim();
            } else if (rawLine.startsWith("data:")) {
              const rawData = rawLine.slice(5).trim();
              if (!rawData) continue;
              try {
                const parsed = JSON.parse(rawData) as Record<string, unknown>;
                if (eventName === "token" && typeof parsed.delta === "string") {
                  handlers.onToken?.(parsed.delta);
                } else if (eventName === "activity") {
                  handlers.onActivity?.(parsed as never);
                } else if (eventName === "done") {
                  handlers.onDone?.(parsed as never);
                } else if (eventName === "error") {
                  throw new ApiError(
                    500,
                    "STREAM_MODEL_ERROR",
                    typeof parsed.error === "string" ? parsed.error : "Call streaming failed.",
                  );
                }
              } catch (err) {
                if (err instanceof ApiError) throw err;
              }
            }
          }
        }
      } finally {
        reader.releaseLock();
      }
    },
    decideApproval: (
      messageId: string,
      payload: {
        readonly decision: "approved" | "denied";
        readonly approvalId?: string;
        readonly tabId?: string;
      },
    ) =>
      apiFetch<{
        readonly ok: boolean;
        readonly assistant: AssistantProfile;
        readonly subAgent?: SubAgentRecord | null;
        readonly psResult?: PowerShellRunResponse | null;
      }>(`/api/assistant/approvals/${encodeURIComponent(messageId)}`, {
        method: "POST",
        body: payload,
        timeoutMs: 60_000,
      }),
    addMemory: (payload: {
      readonly tier: "user_profile" | "preference" | "episodic";
      readonly title: string;
      readonly content: string;
    }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly memory: MemoryEntry;
        readonly memories: readonly MemoryEntry[];
      }>("/api/assistant/memories", { method: "POST", body: payload }),
    deleteMemory: (memId: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly deleted: boolean;
        readonly memories: readonly MemoryEntry[];
      }>(`/api/assistant/memories/${encodeURIComponent(memId)}`, { method: "DELETE" }),
    editMemory: (payload: {
      readonly tier: "user_profile" | "preference" | "episodic";
      readonly instruction: string;
    }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly tier: "user_profile" | "preference" | "episodic";
        readonly summary: string;
        readonly memories: readonly MemoryEntry[];
      }>("/api/assistant/memories/edit", {
        method: "POST",
        body: payload,
      }),
  },
};
