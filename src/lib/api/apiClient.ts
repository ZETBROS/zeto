import { invoke } from "@tauri-apps/api/core";
import { formatUserError } from "../formatError";
import { chatRegistry } from "../chatCreation";
import type {
  ApiProviderItem,
  AssistantProfile,
  AutomationItem,
  BackgroundRunItem,
  ChatItem,
  GoalItem,
  GroupieProject,
  McpServerItem,
  MemoryEntry,
  ModelCapabilityItem,
  ModelRoutingConfig,
  OAuthConnectionItem,
  PlanItem,
  PluginItem,
  PowerShellLine,
  PowerShellTab,
  ScheduleAlertItem,
  TaskItem,
  UiSettings,
} from "../../types";

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly details?: unknown;

  constructor(status: number, code: string, message: string, details?: unknown) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
    this.details = details;
  }
}

interface ApiConnectionInfo {
  readonly port: number;
  readonly token: string;
  readonly baseUrl: string;
}

let cachedApiBaseUrl = "";
let cachedApiToken = "";
let connectionInitPromise: Promise<void> | null = null;

export async function ensureApiConnection(): Promise<{
  readonly baseUrl: string;
  readonly token: string;
}> {
  if (cachedApiBaseUrl && cachedApiToken) {
    return { baseUrl: cachedApiBaseUrl, token: cachedApiToken };
  }
  const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
  if (!isTauri) {
    return { baseUrl: cachedApiBaseUrl, token: cachedApiToken };
  }
  if (!connectionInitPromise) {
    connectionInitPromise = invoke<ApiConnectionInfo>("get_api_connection_info")
      .then((info) => {
        if (info?.baseUrl) {
          cachedApiBaseUrl = info.baseUrl.replace(/\/+$/, "");
        } else if (typeof info?.port === "number" && info.port > 0) {
          cachedApiBaseUrl = `http://127.0.0.1:${info.port}`;
        }
        if (typeof info?.token === "string") {
          cachedApiToken = info.token;
        }
      })
      .catch(() => {
        // Allow retry on next call if IPC is not yet ready
        connectionInitPromise = null;
      });
  }
  await connectionInitPromise;
  return { baseUrl: cachedApiBaseUrl, token: cachedApiToken };
}

export function getApiAuthHeaders(): Record<string, string> {
  return cachedApiToken ? { Authorization: `Bearer ${cachedApiToken}` } : {};
}

export function resolveApiUrl(path: string): string {
  if (/^https?:\/\//i.test(path)) return path;
  if (cachedApiBaseUrl) {
    return `${cachedApiBaseUrl}${path.startsWith("/") ? path : `/${path}`}`;
  }
  return path;
}

export function resolveAuthenticatedUrl(path: string): string {
  const url = resolveApiUrl(path);
  if (!cachedApiToken) return url;
  if (/[?&]token=/.test(url)) return url;
  const sep = url.includes("?") ? "&" : "?";
  return `${url}${sep}token=${encodeURIComponent(cachedApiToken)}`;
}

export async function apiFetch<T>(
  path: string,
  options?: Parameters<typeof sendApiRequest>[1],
): Promise<T> {
  const chatId = /^\/api\/chats\/([^/?]+)/.exec(path)?.[1];
  if (!chatId) return sendApiRequest<T>(path, options);
  const isWrite = options?.method === "PATCH" || options?.method === "DELETE";
  return chatRegistry.gate(decodeURIComponent(chatId), isWrite, () => sendApiRequest<T>(path, options));
}

async function sendApiRequest<T>(
  path: string,
  options?: {
    readonly method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
    readonly body?: unknown;
    readonly timeoutMs?: number;
    readonly signal?: AbortSignal;
  },
): Promise<T> {
  await ensureApiConnection();
  const controller = new AbortController();
  const timeoutMs = options?.timeoutMs ?? 60_000;
  let timedOut = false;
  const timer = window.setTimeout(() => {
    timedOut = true;
    controller.abort();
  }, timeoutMs);

  const onExternalAbort = () => controller.abort();
  if (options?.signal) {
    if (options.signal.aborted) {
      controller.abort();
    } else {
      options.signal.addEventListener("abort", onExternalAbort, { once: true });
    }
  }

  try {
    const headers: Record<string, string> = {
      ...getApiAuthHeaders(),
      ...(options?.body !== undefined ? { "content-type": "application/json" } : {}),
    };
    const res = await fetch(resolveApiUrl(path), {
      method: options?.method ?? "GET",
      headers: Object.keys(headers).length > 0 ? headers : undefined,
      body: options?.body !== undefined ? JSON.stringify(options.body) : undefined,
      signal: controller.signal,
    });

    const text = await res.text();
    let parsed: Record<string, unknown> = {};
    if (text) {
      try {
        parsed = JSON.parse(text) as Record<string, unknown>;
      } catch {
        parsed = { message: text };
      }
    }

    if (!res.ok) {
      const errObj =
        parsed.error && typeof parsed.error === "object"
          ? (parsed.error as Record<string, unknown>)
          : undefined;
      const code = String(errObj?.code ?? parsed.code ?? `HTTP_${res.status}`);
      const rawMessage = String(
        errObj?.message ??
          parsed.message ??
          (typeof parsed.error === "string" ? parsed.error : `Request failed (HTTP ${res.status})`),
      );
      throw new ApiError(
        res.status,
        code,
        formatUserError(rawMessage, `Request failed (HTTP ${res.status})`),
        errObj?.details ?? parsed.details,
      );
    }

    return parsed as T;
  } catch (err) {
    if (err instanceof ApiError) throw err;
    if ((err as { name?: string })?.name === "AbortError") {
      if (!timedOut && options?.signal?.aborted) {
        throw new ApiError(499, "ABORTED", "Request interrupted by operator steer.");
      }
      throw new ApiError(408, "TIMEOUT", `Request timed out after ${Math.round(timeoutMs / 1000)}s.`);
    }
    throw new ApiError(
      0,
      "NETWORK_ERROR",
      err instanceof Error ? formatUserError(err.message, "Backend server unreachable.") : "Backend server unreachable.",
    );
  } finally {
    window.clearTimeout(timer);
    if (options?.signal) {
      options.signal.removeEventListener("abort", onExternalAbort);
    }
  }
}

export interface BootstrapResponse {
  readonly ok: boolean;
  readonly groupies: readonly GroupieProject[];
  readonly chats: readonly ChatItem[];
  readonly assistant: AssistantProfile;
  readonly headAgentMemories: readonly MemoryEntry[];
  readonly headState?: import("../../types").HeadStateCard;
  readonly automations: readonly AutomationItem[];
  readonly backgroundRuns?: readonly BackgroundRunItem[];
  readonly pendingWakes?: readonly ScheduleAlertItem[];
  readonly goals?: readonly GoalItem[];
  readonly plans?: readonly PlanItem[];
  readonly tasks?: readonly TaskItem[];
  readonly plugins: readonly PluginItem[];
  readonly mcpServers: readonly McpServerItem[];
  readonly apiProviders: readonly ApiProviderItem[];
  readonly oauthConnections: readonly OAuthConnectionItem[];
  readonly routing: ModelRoutingConfig;
  readonly psTabs: readonly PowerShellTab[];
  readonly settings: UiSettings;
  readonly account?: {
    readonly email?: string;
    readonly nickname?: string;
    readonly signedIn?: boolean;
  };
  readonly homeDir?: string;
  readonly modelCapabilities?: readonly ModelCapabilityItem[];
}

export interface PowerShellRunResponse {
  readonly ok: boolean;
  readonly blocked: boolean;
  readonly reason?: string;
  readonly exitCode: number;
  readonly cwd?: string;
  readonly durationMs: number;
  readonly stdout?: string;
  readonly stderr?: string;
  readonly lines: readonly PowerShellLine[];
  readonly tab?: PowerShellTab;
}

export type MessagingConnectorKind =
  | "telegram"
  | "discord"
  | "slack"
  | "line"
  | "matrix"
  | "zulip"
  | "mattermost"
  | "signal"
  | "mobile_companion";

export interface MessagingConnectorLogEntry {
  readonly time: string;
  readonly direction: string;
  readonly sender: string;
  readonly preview: string;
  readonly ok: boolean;
}

export interface MessagingConnectorRecord {
  readonly id: string;
  readonly kind: MessagingConnectorKind;
  readonly name: string;
  readonly enabled: boolean;
  readonly targetChatId: string;
  readonly allowedUsers: readonly string[];
  readonly config: Readonly<Record<string, unknown>>;
  readonly secrets: Readonly<
    Record<string, { readonly configured: boolean; readonly masked: string }>
  >;
  readonly running: boolean;
  readonly lastError?: string | null;
  readonly lastMessageAt?: string | null;
  readonly messagesIn: number;
  readonly messagesOut: number;
  readonly recentLog: readonly MessagingConnectorLogEntry[];
}

export interface MessagingConnectorUpsertPayload {
  readonly kind: MessagingConnectorKind;
  readonly name: string;
  readonly enabled: boolean;
  readonly targetChatId?: string;
  readonly allowedUsers?: readonly string[];
  readonly rotateToken?: boolean;
  readonly config: Readonly<Record<string, unknown>>;
}

export type CredentialKind =
  | "bearer_token"
  | "api_key_header"
  | "basic_auth"
  | "custom_headers"
  | "secret_text";

export interface CredentialPublicRecord {
  readonly id: string;
  readonly name: string;
  readonly kind: CredentialKind;
  readonly maskedHint: string;
  readonly headerName?: string | null;
  readonly createdAt?: string | null;
  readonly updatedAt?: string | null;
  readonly encrypted: boolean;
}

export interface CredentialUpsertPayload {
  readonly name: string;
  readonly kind: CredentialKind;
  readonly data: Readonly<Record<string, unknown>>;
}

export interface WorkflowNode {
  readonly id: string;
  readonly type:
    | "trigger_manual"
    | "trigger_schedule"
    | "trigger_webhook"
    | "trigger_app_event"
    | "http_request"
    | "ai_agent"
    | "run_agent"
    | "browser_action"
    | "mcp_tool"
    | "powershell"
    | "if_condition"
    | "switch"
    | "for_each"
    | "merge"
    | "code"
    | "set_transform"
    | "create_task"
    | "notify"
    | "delay"
    | "file_read"
    | "file_write";
  readonly label: string;
  readonly x: number;
  readonly y: number;
  readonly config: Readonly<Record<string, unknown>>;
}

export interface WorkflowEdge {
  readonly id: string;
  readonly source: string;
  readonly sourcePort: "out" | "true" | "false" | "error" | "case1" | "case2" | "case3" | "default";
  readonly target: string;
}

export interface WorkflowRecord {
  readonly id: string;
  readonly name: string;
  readonly description: string;
  readonly active: boolean;
  readonly nodes: readonly WorkflowNode[];
  readonly edges: readonly WorkflowEdge[];
  readonly updatedAt?: string;
  readonly lastRunAt?: string;
  readonly lastStatus?: "success" | "error" | "cancelled";
}

export interface WorkflowNodeRun {
  readonly nodeId: string;
  readonly nodeType: string;
  readonly label: string;
  readonly status: "success" | "error" | "skipped" | "cancelled";
  readonly branch?: "out" | "true" | "false" | "error" | "case1" | "case2" | "case3" | "default";
  readonly attempts?: number;
  readonly durationMs: number;
  readonly input: unknown;
  readonly output: unknown;
  readonly error?: string;
}

export interface WorkflowExecutionRecord {
  readonly id: string;
  readonly workflowId: string;
  readonly workflowName: string;
  readonly trigger: string;
  readonly status: "success" | "error" | "cancelled";
  readonly startedAt: string;
  readonly finishedAt: string;
  readonly durationMs: number;
  readonly nodeRuns: readonly WorkflowNodeRun[];
}

export type WorkflowLiveEvent =
  | {
      readonly kind: "node";
      readonly seq: number;
      readonly workflowId: string;
      readonly executionId: string;
      readonly nodeId: string;
      readonly status: "running" | "success" | "error" | "cancelled";
      readonly durationMs?: number;
      readonly error?: string;
    }
  | {
      readonly kind: "run";
      readonly seq: number;
      readonly workflowId: string;
      readonly executionId: string;
      readonly running: boolean;
    };
