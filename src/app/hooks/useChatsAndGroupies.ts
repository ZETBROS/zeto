import { useCallback, useEffect, useRef } from "react";
import type { Dispatch, MutableRefObject, SetStateAction } from "react";
import type { PendingPermanentDelete } from "../../components/ConfirmDeleteModal";
import { api } from "../../lib/api";
import {
  UNTITLED_CHAT_TITLE,
  chatCreatePayload,
  chatRegistry,
  mergeCreatedChat,
  newChatId,
} from "../../lib/chatCreation";
import type {
  AssistantProfile,
  ChatItem,
  GroupieProject,
  MemoryMode,
  ModelRoutingConfig,
  PrimarySection,
} from "../../types";
import {
  nowDateLabel,
  nowLabel,
  type ChatPatch,
  type GroupiePatch,
} from "../helpers";

export interface UseChatsAndGroupiesParams {
  readonly backendOnline: boolean;
  readonly section: PrimarySection;
  readonly setSection: Dispatch<SetStateAction<PrimarySection>>;
  readonly groupies: readonly GroupieProject[];
  readonly setGroupies: Dispatch<SetStateAction<readonly GroupieProject[]>>;
  readonly chats: readonly ChatItem[];
  readonly chatsRef: MutableRefObject<readonly ChatItem[]>;
  readonly setChats: Dispatch<SetStateAction<readonly ChatItem[]>>;
  readonly assistant: AssistantProfile;
  readonly routing: ModelRoutingConfig;
  readonly defaultChatFolder: string;
  readonly defaultChatSystemPrompt: string;
  readonly defaultWorkspacePath: string;
  readonly activeWorkspacePath: string;
  readonly editingGroupieId: string | null;
  readonly setEditingGroupieId: Dispatch<SetStateAction<string | null>>;
  readonly setPendingDelete: Dispatch<SetStateAction<PendingPermanentDelete | null>>;
  readonly showToast: (msg: string) => void;
}

export function useChatsAndGroupies({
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
  showToast,
}: UseChatsAndGroupiesParams) {
  const groupieTimersRef = useRef<Record<string, number>>({});
  const groupiePendingPatchRef = useRef<Record<string, GroupiePatch>>({});
  const loadingChatsRef = useRef<Set<string>>(new Set());
  const chatPromptTimersRef = useRef<Record<string, number>>({});
  const chatPendingPatchRef = useRef<Record<string, ChatPatch>>({});

  // ── Groupies (Projects) persisted handlers ────────────────────────────────
  async function handleCreateGroupie(name: string, workspacePath: string, memoryType: MemoryMode) {
    const tempId = `grp-${Date.now()}`;
    const optimisticGroupie: GroupieProject = {
      id: tempId,
      name,
      description: `Groupie project workspace at ${workspacePath}.`,
      workspaceName: name,
      workspacePath,
      memoryType,
      agentInstructions: `Follow the conventions and attached source files in ${workspacePath}. Confirm destructive shell commands before running.`,
      createdAt: `${nowDateLabel()} · ${nowLabel()}`,
      sharedMemories: [
        {
          id: `mem-${Date.now()}`,
          tier: "project_shared",
          title: "Workspace Root",
          content: `All chats inside ${name} target ${workspacePath} using ${
            memoryType === "default" ? "shared project memory" : "isolated project memory"
          }.`,
          pinned: true,
          updatedAt: nowDateLabel(),
        },
      ],
      sourceFiles: [],
    };
    setGroupies((prev) => [optimisticGroupie, ...prev]);
    setSection({ kind: "groupie", groupieId: tempId });

    if (backendOnline) {
      try {
        const res = await api.groupies.create({ name, workspacePath, memoryType });
        setGroupies((prev) => prev.map((g) => (g.id === tempId ? res.groupie : g)));
        setSection((prev) =>
          prev.kind === "groupie" && prev.groupieId === tempId
            ? { kind: "groupie", groupieId: res.groupie.id }
            : prev,
        );
        showToast(`Created Groupie "${res.groupie.name}"`);
      } catch (err) {
        showToast(err instanceof Error ? err.message : "Saved locally (backend sync failed)");
      }
    }
  }

  function handleUpdateGroupie(groupieId: string, patch: GroupiePatch) {
    setGroupies((prev) =>
      prev.map((g) =>
        g.id === groupieId
          ? {
              ...g,
              ...patch,
              ...(patch.name !== undefined ? { workspaceName: patch.name } : {}),
            }
          : g,
      ),
    );
    if (patch.name !== undefined || patch.workspacePath !== undefined) {
      setChats((prev) =>
        prev.map((c) =>
          c.groupieId === groupieId
            ? {
                ...c,
                ...(patch.name !== undefined ? { workspaceName: patch.name } : {}),
                ...(patch.workspacePath !== undefined
                  ? { workspacePath: patch.workspacePath }
                  : {}),
              }
            : c,
        ),
      );
    }

    if (!backendOnline) return;

    const isInstant =
      (patch.memoryType !== undefined || patch.archived !== undefined) &&
      Object.keys(patch).length === 1;
    if (isInstant) {
      const merged = { ...(groupiePendingPatchRef.current[groupieId] ?? {}), ...patch };
      delete groupiePendingPatchRef.current[groupieId];
      const existingTimer = groupieTimersRef.current[groupieId];
      if (existingTimer !== undefined) {
        window.clearTimeout(existingTimer);
        delete groupieTimersRef.current[groupieId];
      }
      void api.groupies.update(groupieId, merged).catch(() => undefined);
      return;
    }

    groupiePendingPatchRef.current[groupieId] = {
      ...(groupiePendingPatchRef.current[groupieId] ?? {}),
      ...patch,
    };
    const existingTimer = groupieTimersRef.current[groupieId];
    if (existingTimer !== undefined) window.clearTimeout(existingTimer);
    groupieTimersRef.current[groupieId] = window.setTimeout(() => {
      delete groupieTimersRef.current[groupieId];
      const merged = groupiePendingPatchRef.current[groupieId];
      delete groupiePendingPatchRef.current[groupieId];
      if (merged) {
        void api.groupies.update(groupieId, merged).catch(() => undefined);
      }
    }, 320);
  }

  async function handleAddGroupieMemory(
    groupieId: string,
    title: string,
    content: string,
    tier: "user_profile" | "preference" | "episodic" = "preference",
  ) {
    if (backendOnline) {
      try {
        const res = await api.groupies.addMemory(groupieId, { title, content, tier, pinned: true });
        setGroupies((prev) => prev.map((g) => (g.id === groupieId ? res.groupie : g)));
        return;
      } catch {
        // fallback below
      }
    }
    setGroupies((prev) =>
      prev.map((g) =>
        g.id === groupieId
          ? {
              ...g,
              sharedMemories: [
                {
                  id: `gm-${Date.now()}`,
                  tier,
                  title,
                  content,
                  pinned: true,
                  updatedAt: nowDateLabel(),
                },
                ...g.sharedMemories,
              ],
            }
          : g,
      ),
    );
  }

  async function handleToggleGroupieMemoryPin(groupieId: string, memoryId: string) {
    const target = groupies
      .find((g) => g.id === groupieId)
      ?.sharedMemories.find((m) => m.id === memoryId);
    const nextPinned = target ? !target.pinned : true;
    setGroupies((prev) =>
      prev.map((g) =>
        g.id === groupieId
          ? {
              ...g,
              sharedMemories: g.sharedMemories.map((m) =>
                m.id === memoryId ? { ...m, pinned: nextPinned } : m,
              ),
            }
          : g,
      ),
    );
    if (backendOnline) {
      try {
        const res = await api.groupies.updateMemory(groupieId, memoryId, { pinned: nextPinned });
        setGroupies((prev) => prev.map((g) => (g.id === groupieId ? res.groupie : g)));
      } catch {
        // ignore
      }
    }
  }

  async function handleDeleteGroupieMemory(groupieId: string, memoryId: string) {
    setGroupies((prev) =>
      prev.map((g) =>
        g.id === groupieId
          ? { ...g, sharedMemories: g.sharedMemories.filter((m) => m.id !== memoryId) }
          : g,
      ),
    );
    if (backendOnline) {
      try {
        const res = await api.groupies.deleteMemory(groupieId, memoryId);
        setGroupies((prev) => prev.map((g) => (g.id === groupieId ? res.groupie : g)));
      } catch {
        // ignore
      }
    }
  }

  async function handleAddGroupieSourceFile(
    groupieId: string,
    name: string,
    path: string,
    snippet: string,
    contentBase64?: string,
    sizeBytes?: number,
  ) {
    if (backendOnline) {
      const res = await api.groupies.addFile(groupieId, {
        name,
        path,
        snippet,
        ...(contentBase64 ? { contentBase64 } : {}),
        ...(typeof sizeBytes === "number" ? { sizeBytes } : {}),
      });
      setGroupies((prev) => prev.map((g) => (g.id === groupieId ? res.groupie : g)));
      return;
    }
    setGroupies((prev) =>
      prev.map((g) =>
        g.id === groupieId
          ? {
              ...g,
              sourceFiles: [
                {
                  id: `sf-${Date.now()}`,
                  name,
                  path,
                  kind: name.endsWith(".md") ? "doc" : "code",
                  sizeLabel: `${Math.max(1, Math.round(snippet.length / 100) / 10)} KB`,
                  addedAt: nowDateLabel(),
                  snippet,
                },
                ...g.sourceFiles,
              ],
            }
          : g,
      ),
    );
  }

  async function handleDeleteGroupieSourceFile(groupieId: string, fileId: string) {
    setGroupies((prev) =>
      prev.map((g) =>
        g.id === groupieId
          ? { ...g, sourceFiles: g.sourceFiles.filter((f) => f.id !== fileId) }
          : g,
      ),
    );
    if (backendOnline) {
      try {
        const res = await api.groupies.deleteFile(groupieId, fileId);
        setGroupies((prev) => prev.map((g) => (g.id === groupieId ? res.groupie : g)));
      } catch {
        // ignore
      }
    }
  }

  function executeDeleteGroupie(groupieId: string) {
    setGroupies((prev) => prev.filter((g) => g.id !== groupieId));
    setChats((prev) =>
      prev.map((c) => (c.groupieId === groupieId ? { ...c, groupieId: null } : c)),
    );
    setSection((prev) =>
      prev.kind === "groupie" && prev.groupieId === groupieId
        ? chats.length > 0
          ? { kind: "chat", chatId: chats[0].id }
          : { kind: "assistant" }
        : prev,
    );
    if (editingGroupieId === groupieId) {
      setEditingGroupieId(null);
    }
    if (backendOnline) {
      void api.groupies.remove(groupieId).catch(() => undefined);
    }
  }

  function handleArchiveGroupie(groupieId: string) {
    const target = groupies.find((g) => g.id === groupieId);
    if (!target) return;
    handleUpdateGroupie(groupieId, { archived: true });
    setSection((prev) =>
      prev.kind === "groupie" && prev.groupieId === groupieId
        ? { kind: "assistant" }
        : prev,
    );
    showToast(`Archived Groupie "${target.name}"`);
  }

  function handleRestoreArchivedGroupie(groupieId: string) {
    const target = groupies.find((g) => g.id === groupieId);
    handleUpdateGroupie(groupieId, { archived: false });
    showToast(target ? `Restored Groupie "${target.name}"` : "Groupie restored");
  }

  function handleDeleteGroupie(groupieId: string) {
    const target = groupies.find((g) => g.id === groupieId);
    if (!target) return;
    setPendingDelete({
      title: "Permanently delete Groupie?",
      targetName: target.name,
      warning:
        "This action cannot be undone. The Groupie, its instructions, memories, and source file references will be permanently deleted (existing chats will move to Standalone chats).",
      confirmLabel: "Permanently delete",
      onConfirm: () => executeDeleteGroupie(groupieId),
    });
  }

  // ── Chats lazy-loading & CRUD handlers ────────────────────────────────────
  const ensureChatLoaded = useCallback(
    async (chatId: string) => {
      if (!chatId) return;
      const current = chatsRef.current.find((c) => c.id === chatId);
      if (current && current.messagesLoaded !== false) return;
      if (loadingChatsRef.current.has(chatId)) return;
      loadingChatsRef.current.add(chatId);
      try {
        const res = await api.chats.get(chatId);
        if (res.ok && res.chat) {
          const loadedChat: ChatItem = { ...res.chat, messagesLoaded: true };
          setChats((prev) => {
            const exists = prev.some((c) => c.id === loadedChat.id);
            return exists
              ? prev.map((c) => (c.id === loadedChat.id ? loadedChat : c))
              : [loadedChat, ...prev];
          });
        }
      } catch {
        // Mark loaded on error so UI doesn't spin indefinitely
        setChats((prev) =>
          prev.map((c) => (c.id === chatId ? { ...c, messagesLoaded: true } : c)),
        );
      } finally {
        loadingChatsRef.current.delete(chatId);
      }
    },
    [chatsRef, setChats],
  );

  useEffect(() => {
    if (!backendOnline) return;
    if (section.kind === "chat") {
      void ensureChatLoaded(section.chatId);
    }
  }, [backendOnline, section, ensureChatLoaded]);

  function handleSelectSection(next: PrimarySection) {
    setSection(next);
    if (next.kind === "chat") {
      void ensureChatLoaded(next.chatId);
    }
  }

  function handleCreateChat(groupieId: string | null) {
    const parent = groupieId ? groupies.find((g) => g.id === groupieId) : undefined;
    const inGroupie = Boolean(parent);
    const chat: ChatItem = {
      id: newChatId(),
      title: UNTITLED_CHAT_TITLE,
      groupieId,
      workspaceName:
        parent?.workspaceName ??
        (defaultChatFolder.trim()
          ? defaultChatFolder.trim().split(/[\\/]/).filter(Boolean).pop() || "Default Folder"
          : "My Workspace"),
      workspacePath: parent?.workspacePath ?? defaultWorkspacePath,
      createdAt: `${nowDateLabel()} · ${nowLabel()}`,
      updatedAgo: "now",
      executionEnv: "local",
      gitBranch: "main",
      permissionLevel: "standard",
      modelId:
        routing.headAgent ||
        (routing as { readonly headAgentModelId?: string }).headAgentModelId ||
        "",
      reasoningEffort: "medium",
      mode: "task",
      maxSubAgents: 0,
      compactSizeTokens: 450_000,
      agentCharacter: "balanced",
      memorySharing: { profile: true, preference: true, episodic: inGroupie },
      ...(defaultChatSystemPrompt.trim() ? { systemPrompt: defaultChatSystemPrompt } : {}),
      status: "idle",
      messages: [],
      messagesLoaded: true,
    };
    setChats((prev) => [chat, ...prev]);
    setSection({ kind: "chat", chatId: chat.id });
    if (!backendOnline) {
      chatRegistry.markLocalOnly(chat.id);
      showToast("Backend offline — this new chat is not saved yet.");
      return;
    }
    void chatRegistry
      .create(chat.id, () => api.chats.create(chatCreatePayload(chat)))
      .then((res) => {
        setChats((prev) =>
          prev.map((c) => (c.id === chat.id ? mergeCreatedChat(c, chat, res.chat) : c)),
        );
      })
      .catch((err: unknown) => {
        const reason = err instanceof Error ? err.message : "Backend request failed";
        showToast(`Could not create the chat: ${reason}. It will be retried when you send a message.`);
      });
  }

  function handleUpdateChatPatch(chatId: string, patch: ChatPatch) {
    setChats((prev) => prev.map((c) => (c.id === chatId ? { ...c, ...patch } : c)));
    if (backendOnline) {
      const keys = Object.keys(patch);
      if (keys.length === 1 && keys[0] === "systemPrompt") {
        chatPendingPatchRef.current[chatId] = {
          ...(chatPendingPatchRef.current[chatId] ?? {}),
          ...patch,
        };
        const existingTimer = chatPromptTimersRef.current[chatId];
        if (existingTimer !== undefined) window.clearTimeout(existingTimer);
        chatPromptTimersRef.current[chatId] = window.setTimeout(() => {
          delete chatPromptTimersRef.current[chatId];
          const merged = chatPendingPatchRef.current[chatId];
          delete chatPendingPatchRef.current[chatId];
          if (merged) {
            void api.chats.update(chatId, merged).catch(() => undefined);
          }
        }, 320);
        return;
      }
      const merged = { ...(chatPendingPatchRef.current[chatId] ?? {}), ...patch };
      delete chatPendingPatchRef.current[chatId];
      const existingTimer = chatPromptTimersRef.current[chatId];
      if (existingTimer !== undefined) {
        window.clearTimeout(existingTimer);
        delete chatPromptTimersRef.current[chatId];
      }
      void api.chats.update(chatId, merged).catch(() => undefined);
    }
  }

  function executeDeleteChat(chatId: string) {
    chatRegistry.remove(chatId);
    setChats((prev) => {
      const remaining = prev.filter((c) => c.id !== chatId);
      setSection((cur) => {
        if (cur.kind === "chat" && cur.chatId === chatId) {
          return remaining.length > 0
            ? { kind: "chat", chatId: remaining[0].id }
            : { kind: "assistant" };
        }
        return cur;
      });
      return remaining;
    });
    if (backendOnline) {
      void api.chats.delete(chatId).catch(() => undefined);
    }
  }

  function handleArchiveChat(chatId: string) {
    setChats((prev) => {
      const next = prev.map((c) => (c.id === chatId ? { ...c, archived: true } : c));
      const remaining = next.filter((c) => !c.archived);
      setSection((cur) => {
        if (cur.kind === "chat" && cur.chatId === chatId) {
          return remaining.length > 0
            ? { kind: "chat", chatId: remaining[0].id }
            : { kind: "assistant" };
        }
        return cur;
      });
      return next;
    });
    showToast("Chat archived");
    if (backendOnline) {
      void api.chats.update(chatId, { archived: true }).catch(() => undefined);
    }
  }

  function handleRestoreArchivedChat(chatId: string) {
    setChats((prev) => prev.map((c) => (c.id === chatId ? { ...c, archived: false } : c)));
    showToast("Chat restored");
    if (backendOnline) {
      void api.chats.update(chatId, { archived: false }).catch(() => undefined);
    }
  }

  function handleDeleteChat(chatId: string) {
    const target = chats.find((c) => c.id === chatId);
    if (!target) return;
    setPendingDelete({
      title: "Permanently delete chat?",
      targetName: target.title,
      warning:
        "This action cannot be undone. All messages and tool history in this chat will be permanently deleted.",
      confirmLabel: "Permanently delete",
      onConfirm: () => executeDeleteChat(chatId),
    });
  }

  function handleRenameChat(chatId: string, nextTitle: string) {
    const trimmed = nextTitle.trim();
    if (!trimmed) return;
    setChats((prev) => prev.map((c) => (c.id === chatId ? { ...c, title: trimmed } : c)));
    if (backendOnline) {
      void api.chats.update(chatId, { title: trimmed }).catch(() => undefined);
    }
  }

  async function handleBranchChat(chatId: string) {
    if (backendOnline) {
      await ensureChatLoaded(chatId);
    }
    const source = chatsRef.current.find((c) => c.id === chatId);
    if (!source) return;
    const tempId = `chat-branch-${Date.now()}`;
    const baseTitle = source.title.replace(/\s*\(Branch\)$/i, "");
    const branchTitle = `${baseTitle} (Branch)`;
    const clonedMessages = source.messages.map((m, idx) => ({
      ...m,
      id: `bm-${Date.now()}-${idx}`,
    }));
    const optimisticBranch: ChatItem = {
      ...source,
      id: tempId,
      title: branchTitle,
      createdAt: `${nowDateLabel()} · ${nowLabel()}`,
      updatedAgo: "now",
      status: "idle",
      messages: clonedMessages,
    };
    setChats((prev) => [optimisticBranch, ...prev]);
    setSection({ kind: "chat", chatId: tempId });

    if (backendOnline) {
      try {
        const res = await api.chats.create({
          groupieId: source.groupieId,
          title: branchTitle,
          workspacePath: source.workspacePath,
          workspaceName: source.workspaceName,
          executionEnv: source.executionEnv,
          permissionLevel: source.permissionLevel,
          modelId: source.modelId,
          reasoningEffort: source.reasoningEffort ?? "medium",
          mode: source.mode,
          messages: clonedMessages,
        });
        setChats((prev) => prev.map((c) => (c.id === tempId ? res.chat : c)));
        setSection((prev) =>
          prev.kind === "chat" && prev.chatId === tempId
            ? { kind: "chat", chatId: res.chat.id }
            : prev,
        );
      } catch (err) {
        setChats((prev) => prev.filter((c) => c.id !== tempId));
        setSection((prev) =>
          prev.kind === "chat" && prev.chatId === tempId ? { kind: "chat", chatId } : prev,
        );
        showToast(err instanceof Error ? `Branch failed: ${err.message}` : "Could not branch chat");
      }
    }
  }

  function handleMoveChatToProject(chatId: string, targetGroupieId: string | null) {
    const targetProject = targetGroupieId
      ? groupies.find((g) => g.id === targetGroupieId)
      : undefined;
    const patch = {
      groupieId: targetGroupieId,
      ...(targetProject
        ? {
            workspaceName: targetProject.workspaceName,
            workspacePath: targetProject.workspacePath,
          }
        : {}),
    };
    setChats((prev) =>
      prev.map((c) => (c.id === chatId ? { ...c, ...patch, updatedAgo: "now" } : c)),
    );
    if (backendOnline) {
      void api.chats.update(chatId, patch).catch(() => undefined);
    }
  }

  async function handleForkAtMessage(
    source: "chat" | "assistant",
    chatId: string,
    messageId: string,
  ) {
    const isAssistant = source === "assistant";
    const srcChat = isAssistant ? null : chats.find((c) => c.id === chatId) ?? null;
    const srcMessages = isAssistant ? assistant.messages : srcChat?.messages ?? [];
    const idx = srcMessages.findIndex((m) => m.id === messageId);
    if (idx === -1) return;

    const sliced = srcMessages.slice(0, idx + 1).map((m, i) => ({
      ...m,
      id: `fork-${Date.now()}-${i}`,
    }));
    const baseTitle = isAssistant
      ? `${assistant.name || "Assistant"} (Fork)`
      : `${(srcChat?.title || "Chat").replace(/\s*\(Fork\)$/i, "")} (Fork)`;
    const tempId = `chat-fork-${Date.now()}`;
    const workspacePath = srcChat?.workspacePath ?? activeWorkspacePath;
    const workspaceName =
      srcChat?.workspaceName ??
      (workspacePath
        ? (workspacePath.split(/[\\/]/).filter(Boolean).pop() ?? "Workspace")
        : "Workspace");
    const optimisticFork: ChatItem = {
      id: tempId,
      title: baseTitle,
      groupieId: srcChat?.groupieId ?? null,
      workspaceName,
      workspacePath,
      createdAt: `${nowDateLabel()} · ${nowLabel()}`,
      updatedAgo: "now",
      executionEnv: srcChat?.executionEnv ?? "local",
      gitBranch: srcChat?.gitBranch ?? "main",
      permissionLevel: srcChat?.permissionLevel ?? "standard",
      modelId:
        srcChat?.modelId ||
        assistant.modelId ||
        routing.headAgent ||
        (routing as { readonly headAgentModelId?: string }).headAgentModelId ||
        "",
      reasoningEffort: srcChat?.reasoningEffort ?? "medium",
      mode: srcChat?.mode ?? "task",
      status: "idle",
      messages: sliced,
    };
    setChats((prev) => [optimisticFork, ...prev]);
    setSection({ kind: "chat", chatId: tempId });
    showToast("Forked chat from AI answer");

    if (backendOnline) {
      try {
        const res = await api.chats.create({
          groupieId: optimisticFork.groupieId,
          title: baseTitle,
          workspacePath: optimisticFork.workspacePath,
          workspaceName: optimisticFork.workspaceName,
          executionEnv: optimisticFork.executionEnv,
          permissionLevel: optimisticFork.permissionLevel,
          modelId: optimisticFork.modelId,
          reasoningEffort: optimisticFork.reasoningEffort ?? "medium",
          mode: optimisticFork.mode,
          messages: sliced,
        });
        setChats((prev) => prev.map((c) => (c.id === tempId ? res.chat : c)));
        setSection((prev) =>
          prev.kind === "chat" && prev.chatId === tempId
            ? { kind: "chat", chatId: res.chat.id }
            : prev,
        );
      } catch (err) {
        setChats((prev) => prev.filter((c) => c.id !== tempId));
        setSection((prev) =>
          prev.kind === "chat" && prev.chatId === tempId
            ? isAssistant
              ? { kind: "assistant" }
              : { kind: "chat", chatId }
            : prev,
        );
        showToast(err instanceof Error ? `Fork failed: ${err.message}` : "Could not fork chat");
      }
    }
  }

  return {
    handleCreateGroupie,
    handleUpdateGroupie,
    handleAddGroupieMemory,
    handleToggleGroupieMemoryPin,
    handleDeleteGroupieMemory,
    handleAddGroupieSourceFile,
    handleDeleteGroupieSourceFile,
    handleArchiveGroupie,
    handleRestoreArchivedGroupie,
    handleDeleteGroupie,
    handleSelectSection,
    handleCreateChat,
    handleUpdateChatPatch,
    handleArchiveChat,
    handleRestoreArchivedChat,
    handleDeleteChat,
    handleRenameChat,
    handleBranchChat,
    handleMoveChatToProject,
    handleForkAtMessage,
  };
}
