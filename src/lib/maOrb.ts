import type { AssistantProfile, ChatItem } from "../types";

export type MaActivityPhase =
  | "idle"
  | "thinking"
  | "typing"
  | "agent"
  | "browser"
  | "schedule"
  | "memory"
  | "question"
  | "tool";

export type MaOrbState =
  | "idle"
  | "working"
  | "answering"
  | "speaking"
  | "agent"
  | "schedule"
  | "question"
  | "listening"
  | "offline";

export interface MaOrbStatus {
  readonly state: MaOrbState;
  readonly label: string;
  readonly panelStatusLabel: string;
}

export function computeMaOrbStatus({
  assistant,
  chats,
  backendOnline,
  assistantSending,
  voiceListening = false,
  speaking = false,
}: {
  readonly assistant: AssistantProfile;
  readonly chats: readonly ChatItem[];
  readonly backendOnline: boolean;
  readonly assistantSending: boolean;
  readonly voiceListening?: boolean;
  readonly speaking?: boolean;
}): MaOrbStatus {
  const streamingMsg = [...assistant.messages]
    .reverse()
    .find((m) => m.id.startsWith("streaming-"));
  const actKind = streamingMsg?.activeActivity?.kind ?? "";
  const actLabel = streamingMsg?.activeActivity?.label?.trim() ?? "";

  const liveAgentChats = chats.filter(
    (c) => (c.isAgentChat || c.id.startsWith("agent-")) && !c.archived,
  );
  const liveAgentChatIds = new Set(liveAgentChats.map((c) => c.id));
  const runningSubIds = new Set<string>();
  for (const c of liveAgentChats) {
    if (c.status === "running") {
      runningSubIds.add((c.agentId || c.id).toLowerCase());
    }
  }
  for (const m of assistant.messages) {
    for (const sa of m.subAgents ?? []) {
      if (sa.status === "running" && sa.chatId && liveAgentChatIds.has(sa.chatId)) {
        runningSubIds.add(sa.id.toLowerCase());
      }
    }
  }
  const runningAgents = runningSubIds.size;

  const hasOpenQuestion = assistant.messages.some((m) =>
    (m.userQuestions ?? []).some(
      (q) => q.status === "pending" && (m.id.startsWith("streaming-") || q.kind === "final"),
    ),
  );
  const hasPendingApproval = assistant.messages.some((m) =>
    (m.approvals ?? (m.approval ? [m.approval] : [])).some((a) => a.status === "pending"),
  );

  let state: MaOrbState = "idle";
  let label = assistant.name || "Zeto";
  if (!backendOnline) {
    state = "offline";
    label = "Offline";
  } else if (speaking) {
    state = "speaking";
    label = "Speaking…";
  } else if (voiceListening) {
    state = "listening";
    label = "Listening…";
  } else if (assistantSending || Boolean(streamingMsg)) {
    if (actKind === "subagent" || actKind === "agent") {
      state = "agent";
      label = actLabel || "Working with agent…";
    } else if (actKind === "browser") {
      state = "agent";
      label = actLabel || "Surfing the web…";
    } else if (actKind === "schedule" || actKind === "timer") {
      state = "schedule";
      label = actLabel || "Updating schedule…";
    } else if (actKind === "question") {
      state = "question";
      label = actLabel || "Waiting for your reply…";
    } else if (actKind === "typing" || (streamingMsg && Boolean(streamingMsg.text.trim()))) {
      state = "answering";
      label = actKind === "typing" ? "Typing…" : "Answering…";
    } else if (actKind === "memory") {
      state = "working";
      label = actLabel || "Updating memory…";
    } else {
      state = "working";
      label = actLabel || "Working…";
    }
  } else if (runningAgents > 0) {
    state = "agent";
    label = runningAgents === 1 ? "1 agent working" : `${runningAgents} agents working`;
  } else if (hasPendingApproval) {
    state = "question";
    label = "Waiting for approval";
  } else if (hasOpenQuestion) {
    state = "question";
    label = "Waiting for your reply";
  }

  const shortLabel = label.length > 28 ? `${label.slice(0, 27).trimEnd()}…` : label;

  return {
    state,
    label: shortLabel,
    panelStatusLabel: state === "idle" ? "Ready" : shortLabel,
  };
}
