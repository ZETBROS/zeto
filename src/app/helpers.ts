import { ApiError } from "../lib/api";
import type { MaActivityPhase } from "../lib/maOrb";
import type {
  BtwEntry,
  ChatItem,
  ChatMessage,
  ExecutionMode,
  GroupieProject,
  PendingApproval,
  SubAgentRecord,
  UserQuestionAnswer,
  UserQuestionPrompt,
} from "../types";

// ── Constants ────────────────────────────────────────────────────────────────

export const ASSISTANT_QUEUE_KEY = "__assistant__";

export const DEFAULT_CAPABILITIES_CATALOG: readonly string[] = [
  "fs:read",
  "fs:write",
  "network:https",
  "process:exec",
  "browser",
  "desktop",
];

export const TAKEN_LOCAL_NICKNAMES: readonly string[] = [
  "admin",
  "root",
  "zetbros",
  "operator",
  "system",
  "support",
  "alex",
  "maya",
  "sam",
  "guest",
];

// ── Shared App Types ─────────────────────────────────────────────────────────

export interface MaActivityStatus {
  readonly phase: MaActivityPhase;
  readonly label: string;
}

export interface OpenSubAgentRequest {
  readonly subAgentId: string;
  readonly name: string;
  readonly seq: number;
}

export interface OpenFileRequest {
  readonly path: string;
  readonly mode?: "file" | "diff";
  readonly seq: number;
}

export interface OpenCommandRequest {
  readonly command?: string;
  readonly cwd?: string;
  readonly running?: boolean;
  readonly output?: string;
  readonly seq: number;
}

export interface BrowserRefreshRequest {
  readonly seq: number;
  readonly newTab?: boolean;
  readonly url?: string;
  readonly closeBrowser?: boolean;
  readonly allTabs?: boolean;
}

export interface BrowserCursorRequest {
  readonly seq: number;
  readonly x?: number | null;
  readonly y?: number | null;
  readonly selector?: string | null;
  readonly text?: string | null;
  readonly label?: string | null;
  readonly clicking?: boolean;
  readonly performClick?: boolean;
}

export interface SendMessageOptions {
  readonly forceImmediate?: boolean;
  readonly ephemeralInput?: boolean;
  readonly edited?: boolean;
  readonly modeOverride?: ExecutionMode;
  readonly messagesOverride?: readonly ChatMessage[];
  readonly voiceCall?: boolean;
  readonly onCallToken?: (delta: string) => void;
  readonly onCallFinish?: () => void;
}

export interface BtwMessageOp {
  readonly addPending?: string;
  readonly removePending?: string;
  readonly addEntry?: BtwEntry;
}

export interface StreamingBtwBucket {
  entries: BtwEntry[];
  pending: string[];
}

export type WorkItemKind = "goals" | "plans" | "tasks" | "automations" | "memories";

export type GroupiePatch = Partial<
  Pick<
    GroupieProject,
    "name" | "description" | "workspacePath" | "memoryType" | "agentInstructions" | "archived"
  >
>;

export type ChatPatch = Partial<
  Pick<
    ChatItem,
    | "mode"
    | "maxSubAgents"
    | "compactSizeTokens"
    | "agentCharacter"
    | "systemPrompt"
    | "memorySharing"
    | "modelId"
    | "reasoningEffort"
    | "permissionLevel"
    | "executionEnv"
    | "gitBranch"
    | "workspacePath"
    | "workspaceName"
  >
>;

export type UserQuestionExtra = Partial<
  Pick<
    UserQuestionPrompt,
    | "ephemeralReply"
    | "ephemeralModelId"
    | "ephemeralPending"
    | "deliveredToActive"
    | "followupText"
  >
>;

// ── Time, Token & Window Helpers ─────────────────────────────────────────────

export function nowLabel(): string {
  return new Date().toLocaleTimeString("en-US", {
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function nowDateLabel(): string {
  return new Date().toLocaleDateString("en-US", {
    month: "short",
    day: "numeric",
    year: "numeric",
  });
}

export function approxTokens(s: string): number {
  const len = s.trim().length;
  return len === 0 ? 0 : Math.max(1, Math.ceil(len / 4));
}

export function getMaxRightWidth(): number {
  const vw = typeof window !== "undefined" ? window.innerWidth : 1280;
  return Math.max(320, Math.floor(vw * 0.5));
}

export function readPopupChatId(): string | null {
  if (typeof window === "undefined") return null;
  const v = new URLSearchParams(window.location.search).get("popupChat");
  return v && v.trim() ? v.trim() : null;
}

export function isAbortError(signal: AbortSignal, err: unknown): boolean {
  return (
    signal.aborted ||
    (err instanceof ApiError && err.code === "ABORTED") ||
    (err instanceof Error && err.name === "AbortError")
  );
}

// ── Pure Message State Updaters ──────────────────────────────────────────────

export function applyBtwToMessages(
  msgs: readonly ChatMessage[],
  op: BtwMessageOp,
): readonly ChatMessage[] {
  let next = msgs.map((m) => {
    if (!op.removePending || !m.pendingBtw || m.pendingBtw.length === 0) return m;
    const idx = m.pendingBtw.indexOf(op.removePending);
    if (idx === -1) return m;
    const updated = [...m.pendingBtw.slice(0, idx), ...m.pendingBtw.slice(idx + 1)];
    return { ...m, pendingBtw: updated };
  });

  if (op.addPending || op.addEntry) {
    let targetIdx = next.findIndex((m) => m.id.startsWith("streaming-"));
    if (targetIdx === -1) {
      for (let i = next.length - 1; i >= 0; i -= 1) {
        if (next[i].role !== "user") {
          targetIdx = i;
          break;
        }
      }
    }
    if (targetIdx >= 0) {
      const cur = next[targetIdx];
      const nextPending = op.addPending
        ? [...(cur.pendingBtw ?? []), op.addPending]
        : cur.pendingBtw;
      let nextEntries = cur.btwEntries ?? [];
      if (op.addEntry && !nextEntries.some((e) => e.id === op.addEntry!.id)) {
        nextEntries = [...nextEntries, op.addEntry];
      }
      next = next.map((m, i) =>
        i === targetIdx
          ? {
              ...m,
              ...(nextPending !== undefined ? { pendingBtw: nextPending } : {}),
              ...(op.addEntry ? { btwEntries: nextEntries } : {}),
            }
          : m,
      );
    } else {
      next = [
        ...next,
        {
          id: `a-btw-${Date.now()}-${Math.random().toString(16).slice(2, 6)}`,
          role: "head-agent",
          author: "Zeto",
          timestamp: nowLabel(),
          text: "",
          ephemeral: true,
          ...(op.addPending ? { pendingBtw: [op.addPending] } : {}),
          ...(op.addEntry ? { btwEntries: [op.addEntry] } : {}),
        },
      ];
    }
  }

  if (op.removePending && !op.addEntry) {
    next = next.filter(
      (m) =>
        !(
          m.ephemeral &&
          !m.text.trim() &&
          (!m.btwEntries || m.btwEntries.length === 0) &&
          (!m.pendingBtw || m.pendingBtw.length === 0)
        ),
    );
  }
  return next;
}

export function upsertUserQuestionInMessages(
  msgs: readonly ChatMessage[],
  streamMsgId: string,
  prompt: UserQuestionPrompt,
): readonly ChatMessage[] {
  return msgs.map((m) => {
    if (m.id !== streamMsgId) return m;
    const existing = m.userQuestions ?? [];
    if (existing.some((q) => q.id === prompt.id)) return m;
    return { ...m, userQuestions: [...existing, prompt] };
  });
}

export function upsertSubAgentInMessages(
  msgs: readonly ChatMessage[],
  streamMsgId: string,
  agent: SubAgentRecord,
): readonly ChatMessage[] {
  return msgs.map((m) => {
    if (m.id !== streamMsgId && !m.subAgents?.some((s) => s.id === agent.id)) return m;
    const existing = m.subAgents ?? [];
    const idx = existing.findIndex((s) => s.id === agent.id);
    if (idx >= 0) {
      const copy = [...existing];
      copy[idx] = agent;
      return { ...m, subAgents: copy };
    }
    if (m.id !== streamMsgId) return m;
    return { ...m, subAgents: [...existing, agent] };
  });
}

export function patchSubAgentInMessages(
  msgs: readonly ChatMessage[],
  sa: SubAgentRecord,
): readonly ChatMessage[] {
  return msgs.map((m) => {
    if (!m.subAgents?.some((s) => s.id === sa.id)) return m;
    return {
      ...m,
      subAgents: m.subAgents.map((s) => (s.id === sa.id ? sa : s)),
    };
  });
}

export function removeUserQuestionsInMessages(
  msgs: readonly ChatMessage[],
  ids: readonly string[],
): readonly ChatMessage[] {
  const idSet = new Set(ids);
  return msgs.map((m) => {
    if (!m.userQuestions || !m.userQuestions.some((q) => idSet.has(q.id))) return m;
    return {
      ...m,
      userQuestions: m.userQuestions.filter((q) => !idSet.has(q.id)),
    };
  });
}

export function resolveUserQuestionInMessages(
  msgs: readonly ChatMessage[],
  questionId: string,
  status: UserQuestionPrompt["status"],
  answers?: readonly UserQuestionAnswer[],
  extra?: UserQuestionExtra,
): readonly ChatMessage[] {
  return msgs.map((m) => {
    if (!m.userQuestions || !m.userQuestions.some((q) => q.id === questionId)) return m;
    return {
      ...m,
      userQuestions: m.userQuestions.map((q) =>
        q.id === questionId
          ? {
              ...q,
              ephemeral: true,
              status,
              ...(answers !== undefined ? { answers } : {}),
              ...(extra ?? {}),
            }
          : q,
      ),
    };
  });
}

export function upsertApprovalInMessages(
  msgs: readonly ChatMessage[],
  streamMsgId: string,
  approval: PendingApproval,
): readonly ChatMessage[] {
  return msgs.map((m) => {
    if (m.id !== streamMsgId) return m;
    const existing = m.approvals ?? (m.approval ? [m.approval] : []);
    if (approval.status !== "pending") {
      const remaining = existing.filter((a) => a.id !== approval.id);
      return { ...m, approvals: remaining.length > 0 ? remaining : undefined };
    }
    if (existing.some((a) => a.id === approval.id)) {
      return {
        ...m,
        approvals: existing.map((a) => (a.id === approval.id ? approval : a)),
      };
    }
    return { ...m, approvals: [...existing, approval] };
  });
}

export function finalizeStoppedMessages(msgs: readonly ChatMessage[]): readonly ChatMessage[] {
  return msgs
    .map((m) =>
      m.id.startsWith("streaming-") &&
      !m.text.trim() &&
      !(m.steps && m.steps.length > 0) &&
      !m.thoughtSummary?.trim()
        ? null
        : m.id.startsWith("streaming-")
          ? { ...m, id: `a-stopped-${Date.now()}` }
          : m,
    )
    .filter((m): m is NonNullable<typeof m> => m !== null);
}
