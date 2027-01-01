/**
 * "New chat" creates the chat straight away under a client-generated id, so
 * nothing has to move to another id once the backend answers. This registry
 * covers the gap: requests for a chat still being created wait for it, and
 * list refreshes keep it.
 *
 * Only type imports are allowed here so tests can run this file with Node.
 */
import type { ChatItem, ChatMessage } from "../types";

export const UNTITLED_CHAT_TITLE = "Untitled chat";

const DEFAULT_CHAT_TITLES = new Set(["", "new chat", "new thread", "untitled chat"]);

/** Mirrors `is_default_chat_title` in the backend. */
export function isDefaultChatTitle(title: string | null | undefined): boolean {
  return DEFAULT_CHAT_TITLES.has((title ?? "").trim().toLowerCase());
}

export function newChatId(): string {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(16));
  return `chat-${Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("")}`;
}

export function chatCreatePayload(chat: ChatItem, messages: readonly ChatMessage[] = []) {
  return {
    id: chat.id,
    groupieId: chat.groupieId,
    title: chat.title,
    workspacePath: chat.workspacePath,
    workspaceName: chat.workspaceName,
    executionEnv: chat.executionEnv,
    permissionLevel: chat.permissionLevel,
    modelId: chat.modelId,
    reasoningEffort: chat.reasoningEffort ?? "medium",
    mode: chat.mode,
    maxSubAgents: chat.maxSubAgents ?? 0,
    compactSizeTokens: chat.compactSizeTokens ?? 450_000,
    agentCharacter: chat.agentCharacter ?? "balanced",
    ...(messages.length > 0 ? { messages } : {}),
    ...(chat.systemPrompt !== undefined ? { systemPrompt: chat.systemPrompt } : {}),
    ...(chat.memorySharing ? { memorySharing: chat.memorySharing } : {}),
  };
}

/**
 * Takes the server's values (memories, sanitized sharing, default prompt) for
 * everything the user did not change while the create call was running.
 */
export function mergeCreatedChat(local: ChatItem, sent: ChatItem, server: ChatItem): ChatItem {
  const next: Record<string, unknown> = { ...local };
  const before = sent as unknown as Record<string, unknown>;
  for (const [key, value] of Object.entries(server)) {
    if (key === "id" || key === "messages" || key === "messagesLoaded" || key === "status") continue;
    if (next[key] === before[key]) next[key] = value;
  }
  return next as unknown as ChatItem;
}

export function createChatRegistry(now: () => number = Date.now, listingGraceMs = 30_000) {
  /** Create calls in flight; resolves to whether the chat now exists. */
  const creating = new Map<string, Promise<boolean>>();
  /** Chats whose create call failed or was never made (offline). */
  const localOnly = new Set<string>();
  /** Created chats no list refresh has included yet, with when to stop waiting. */
  const unlisted = new Map<string, number>();
  const deleted = new Set<string>();
  /** Per chat, the request later requests must wait for. */
  const tails = new Map<string, Promise<void>>();

  const noop = () => undefined;

  function hold(id: string, request: Promise<unknown>): void {
    const settled: Promise<void> = request.then(noop, noop).then(() => {
      if (tails.get(id) === settled) tails.delete(id);
    });
    tails.set(id, settled);
  }

  /** True while a chat must survive a list refresh that does not mention it. */
  function isKept(id: string): boolean {
    return creating.has(id) || localOnly.has(id) || (unlisted.get(id) ?? 0) > now();
  }

  return {
    isKept,

    create<T>(id: string, run: () => Promise<T>): Promise<T> {
      localOnly.delete(id);
      const request = run();
      const outcome = request.then(
        () => {
          creating.delete(id);
          if (!deleted.has(id)) unlisted.set(id, now() + listingGraceMs);
          return true;
        },
        () => {
          creating.delete(id);
          if (!deleted.has(id)) localOnly.add(id);
          return false;
        },
      );
      creating.set(id, outcome);
      hold(id, outcome);
      return request;
    },

    markLocalOnly(id: string): void {
      localOnly.add(id);
    },

    /** Resolves to false when the chat still has to be created. */
    whenCreated(id: string): Promise<boolean> {
      return creating.get(id) ?? Promise.resolve(!localOnly.has(id));
    },

    /**
     * Runs a request for a chat once that chat exists. Writes also hold back the
     * requests after them, so a setting or rename lands before the message.
     */
    gate<T>(id: string, isWrite: boolean, run: () => Promise<T>): Promise<T> {
      const tail = tails.get(id);
      if (!tail) return run();
      const request = tail.then(run);
      if (isWrite) hold(id, request);
      return request;
    },

    remove(id: string): void {
      deleted.add(id);
      localOnly.delete(id);
      unlisted.delete(id);
    },

    /** Applies a list from the server without losing chats it cannot know about yet. */
    mergeChats(prev: readonly ChatItem[], incoming: readonly ChatItem[]): readonly ChatItem[] {
      const local = new Map(prev.map((c) => [c.id, c]));
      const listed = new Set<string>();
      const merged: ChatItem[] = [];
      for (const chat of incoming) {
        if (deleted.has(chat.id)) continue;
        listed.add(chat.id);
        if (creating.has(chat.id)) {
          merged.push(local.get(chat.id) ?? chat);
          continue;
        }
        unlisted.delete(chat.id);
        localOnly.delete(chat.id);
        merged.push(chat);
      }
      const missing = prev.filter((c) => !listed.has(c.id) && isKept(c.id));
      return missing.length > 0 ? [...missing, ...merged] : merged;
    },
  };
}

export const chatRegistry = createChatRegistry();
