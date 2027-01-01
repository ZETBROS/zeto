import { useEffect, useRef, useState, type MouseEvent } from "react";
import {
  Activity,
  Bot,
  ChevronDown,
  ChevronRight,
  Columns3,
  Folder,
  FolderOpen,
  MessagesSquare,
  Network,
  Pin,
  Plug,
  Plus,
  SquarePen,
  Workflow,
} from "lucide-react";
import type { ChatItem, GroupieProject, PrimarySection, ThemeMode } from "../types";
import { ZetoWordmark } from "./ZetoWordmark";
import {
  LeftSidebarFooter,
  LeftSidebarOverlays,
  SidebarChatRow,
  isAgentChatItem,
  type ActiveGroupiePopover,
  type ChatContextMenuState,
  type HoveredChatInfo,
} from "./sidebar/LeftSidebarOverlays";

function readStoredIds(key: string): string[] {
  try {
    const raw = window.localStorage.getItem(key);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

export function LeftSidebar({
  width,
  theme,
  signedIn = false,
  nickname,
  email,
  assistantName,
  section,
  groupies,
  chats,
  sendingChatId,
  onToggleLeftCollapse,
  onSelectSection,
  onOpenNewGroupie,
  onEditGroupie,
  onArchiveGroupie,
  onDeleteGroupie,
  onCreateChat,
  onRenameChat,
  onBranchChat,
  onMoveChatToProject,
  onPopoutChat,
  onArchiveChat,
  onDeleteChat,
  onOpenSettings,
  onToggleTheme,
  onLogout,
}: {
  readonly width: number;
  readonly theme: ThemeMode;
  readonly signedIn?: boolean;
  readonly nickname: string;
  readonly email: string;
  readonly assistantName: string;
  readonly section: PrimarySection;
  readonly groupies: readonly GroupieProject[];
  readonly chats: readonly ChatItem[];
  readonly sendingChatId: string | null;
  readonly onToggleLeftCollapse: () => void;
  readonly onSelectSection: (next: PrimarySection) => void;
  readonly onOpenNewGroupie: () => void;
  readonly onEditGroupie: (groupieId: string) => void;
  readonly onArchiveGroupie?: (groupieId: string) => void;
  readonly onDeleteGroupie?: (groupieId: string) => void;
  readonly onCreateChat: (groupieId: string | null) => void;
  readonly onRenameChat: (chatId: string, nextTitle: string) => void;
  readonly onBranchChat: (chatId: string) => void;
  readonly onMoveChatToProject: (chatId: string, targetGroupieId: string | null) => void;
  readonly onPopoutChat: (chatId: string, title: string, emoji?: string) => void;
  readonly onArchiveChat: (chatId: string) => void;
  readonly onDeleteChat: (chatId: string) => void;
  readonly onOpenSettings: () => void;
  readonly onToggleTheme: () => void;
  readonly onLogout: () => void;
}) {
  const [expandedGroupies, setExpandedGroupies] = useState<Readonly<Record<string, boolean>>>(() =>
    Object.fromEntries(groupies.map((g) => [g.id, true])),
  );
  const [agentsSectionOpen, setAgentsSectionOpen] = useState(true);
  const [groupiesSectionOpen, setGroupiesSectionOpen] = useState(true);
  const [chatsSectionOpen, setChatsSectionOpen] = useState(true);
  const [pinnedSectionOpen, setPinnedSectionOpen] = useState(true);
  const [pinnedChatIds, setPinnedChatIds] = useState<readonly string[]>(() =>
    readStoredIds("zetbros:pinned-chats"),
  );
  const [pinnedGroupieIds, setPinnedGroupieIds] = useState<readonly string[]>(() =>
    readStoredIds("zetbros:pinned-groupies"),
  );
  const [hoveredChat, setHoveredChat] = useState<HoveredChatInfo | null>(null);
  const [groupiePopover, setGroupiePopover] = useState<ActiveGroupiePopover | null>(null);
  const [contextMenu, setContextMenu] = useState<ChatContextMenuState | null>(null);
  const [groupieContextMenu, setGroupieContextMenu] = useState<{
    readonly groupieId: string;
    readonly top: number;
    readonly left: number;
  } | null>(null);
  const [moveSubmenuOpen, setMoveSubmenuOpen] = useState(false);
  const [renamingChatId, setRenamingChatId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [profileMenuOpen, setProfileMenuOpen] = useState(false);

  const popoverRef = useRef<HTMLDivElement | null>(null);
  const contextMenuRef = useRef<HTMLDivElement | null>(null);
  const groupieContextMenuRef = useRef<HTMLDivElement | null>(null);
  const profileMenuRef = useRef<HTMLDivElement | null>(null);
  const profileBtnRef = useRef<HTMLButtonElement | null>(null);
  const renameInputRef = useRef<HTMLInputElement | null>(null);
  const closeTimerRef = useRef<number | null>(null);
  const chatHoverTimerRef = useRef<number | null>(null);
  const groupieHoverTimerRef = useRef<number | null>(null);

  useEffect(() => {
    try {
      window.localStorage.setItem("zetbros:pinned-chats", JSON.stringify(pinnedChatIds));
    } catch {
      // ignore storage errors
    }
  }, [pinnedChatIds]);

  useEffect(() => {
    try {
      window.localStorage.setItem("zetbros:pinned-groupies", JSON.stringify(pinnedGroupieIds));
    } catch {
      // ignore storage errors
    }
  }, [pinnedGroupieIds]);

  useEffect(() => {
    if (!groupiePopover?.locked) return;
    function handleOutside(e: globalThis.MouseEvent) {
      const target = e.target as Node | null;
      if (popoverRef.current && target && !popoverRef.current.contains(target)) {
        setGroupiePopover(null);
      }
    }
    function handleKey(e: KeyboardEvent) {
      if (e.key === "Escape") setGroupiePopover(null);
    }
    window.addEventListener("mousedown", handleOutside);
    window.addEventListener("keydown", handleKey);
    return () => {
      window.removeEventListener("mousedown", handleOutside);
      window.removeEventListener("keydown", handleKey);
    };
  }, [groupiePopover?.locked]);

  useEffect(() => {
    if (!profileMenuOpen) return;
    function handleOutside(e: globalThis.MouseEvent) {
      const target = e.target as Node | null;
      if (
        target &&
        !profileMenuRef.current?.contains(target) &&
        !profileBtnRef.current?.contains(target)
      ) {
        setProfileMenuOpen(false);
      }
    }
    function handleKey(e: KeyboardEvent) {
      if (e.key === "Escape") setProfileMenuOpen(false);
    }
    window.addEventListener("mousedown", handleOutside);
    window.addEventListener("keydown", handleKey);
    return () => {
      window.removeEventListener("mousedown", handleOutside);
      window.removeEventListener("keydown", handleKey);
    };
  }, [profileMenuOpen]);

  useEffect(() => {
    if (!contextMenu) return;
    function handleOutside(e: globalThis.MouseEvent) {
      const target = e.target as Node | null;
      if (contextMenuRef.current && target && !contextMenuRef.current.contains(target)) {
        setContextMenu(null);
        setMoveSubmenuOpen(false);
      }
    }
    function handleKey(e: KeyboardEvent) {
      if (e.key === "Escape") {
        setContextMenu(null);
        setMoveSubmenuOpen(false);
      }
    }
    window.addEventListener("mousedown", handleOutside);
    window.addEventListener("keydown", handleKey);
    return () => {
      window.removeEventListener("mousedown", handleOutside);
      window.removeEventListener("keydown", handleKey);
    };
  }, [contextMenu]);

  useEffect(() => {
    if (!groupieContextMenu) return;
    function handleOutside(e: globalThis.MouseEvent) {
      const target = e.target as Node | null;
      if (groupieContextMenuRef.current && target && !groupieContextMenuRef.current.contains(target)) {
        setGroupieContextMenu(null);
      }
    }
    function handleKey(e: KeyboardEvent) {
      if (e.key === "Escape") setGroupieContextMenu(null);
    }
    window.addEventListener("mousedown", handleOutside);
    window.addEventListener("keydown", handleKey);
    return () => {
      window.removeEventListener("mousedown", handleOutside);
      window.removeEventListener("keydown", handleKey);
    };
  }, [groupieContextMenu]);

  useEffect(() => {
    if (renamingChatId && renameInputRef.current) {
      renameInputRef.current.focus();
      renameInputRef.current.select();
    }
  }, [renamingChatId]);

  useEffect(() => {
    return () => {
      if (closeTimerRef.current !== null) window.clearTimeout(closeTimerRef.current);
    };
  }, []);

  const isOrgThread = (c: ChatItem) => c.isOrgChat === true;
  const agentChats = chats.filter((c) => isAgentChatItem(c) && !isOrgThread(c));
  const standaloneChats = chats.filter(
    (c) => c.groupieId === null && !isAgentChatItem(c) && !isOrgThread(c),
  );
  const pinnedChats = chats.filter((c) => pinnedChatIds.includes(c.id) && !isOrgThread(c));
  const pinnedGroupies = groupies.filter((g) => pinnedGroupieIds.includes(g.id));
  const hasPinned = pinnedChats.length > 0 || pinnedGroupies.length > 0;

  const activePopoverGroupie = groupiePopover
    ? groupies.find((g) => g.id === groupiePopover.groupieId) ?? null
    : null;

  const contextMenuChat = contextMenu
    ? chats.find((c) => c.id === contextMenu.chatId) ?? null
    : null;
  const contextMenuGroupie = groupieContextMenu
    ? groupies.find((g) => g.id === groupieContextMenu.groupieId) ?? null
    : null;

  function cancelPopoverClose() {
    if (closeTimerRef.current !== null) {
      window.clearTimeout(closeTimerRef.current);
      closeTimerRef.current = null;
    }
  }

  function schedulePopoverClose() {
    cancelPopoverClose();
    closeTimerRef.current = window.setTimeout(() => {
      setGroupiePopover((prev) => (prev && !prev.locked ? null : prev));
    }, 170);
  }

  function toggleGroupie(id: string) {
    setExpandedGroupies((prev) => ({ ...prev, [id]: !(prev[id] ?? true) }));
  }

  function togglePinChat(chatId: string) {
    setPinnedChatIds((prev) =>
      prev.includes(chatId) ? prev.filter((id) => id !== chatId) : [chatId, ...prev],
    );
  }

  function togglePinGroupie(groupieId: string) {
    setPinnedGroupieIds((prev) =>
      prev.includes(groupieId) ? prev.filter((id) => id !== groupieId) : [groupieId, ...prev],
    );
  }

  function startRename(chat: ChatItem) {
    setContextMenu(null);
    setMoveSubmenuOpen(false);
    setHoveredChat(null);
    setRenamingChatId(chat.id);
    setRenameDraft(chat.title);
  }

  function commitRename(chatId: string) {
    const trimmed = renameDraft.trim();
    if (trimmed) {
      onRenameChat(chatId, trimmed);
    }
    setRenamingChatId(null);
  }

  function cancelChatHoverTimer() {
    if (chatHoverTimerRef.current !== null) {
      window.clearTimeout(chatHoverTimerRef.current);
      chatHoverTimerRef.current = null;
    }
  }

  function cancelGroupieHoverTimer() {
    if (groupieHoverTimerRef.current !== null) {
      window.clearTimeout(groupieHoverTimerRef.current);
      groupieHoverTimerRef.current = null;
    }
  }

  function handleChatEnter(event: MouseEvent<HTMLDivElement>, chat: ChatItem) {
    if (contextMenu || renamingChatId === chat.id) return;
    cancelChatHoverTimer();
    if (!groupiePopover?.locked) {
      setGroupiePopover(null);
    }
    const rect = event.currentTarget.getBoundingClientRect();
    const clampedTop = Math.min(Math.max(12, rect.top - 8), window.innerHeight - 140);
    setHoveredChat({
      chat,
      top: clampedTop,
      left: Math.min(rect.right + 10, window.innerWidth - 284),
    });
  }

  function handleChatLeave() {
    cancelChatHoverTimer();
    setHoveredChat((prev) => (prev ? null : prev));
  }

  function handleChatContextMenu(event: MouseEvent<HTMLDivElement>, chat: ChatItem) {
    event.preventDefault();
    event.stopPropagation();
    cancelChatHoverTimer();
    cancelGroupieHoverTimer();
    setHoveredChat(null);
    setGroupiePopover(null);
    setGroupieContextMenu(null);
    setMoveSubmenuOpen(false);
    const menuW = 216;
    const menuH = 228;
    const left = Math.min(event.clientX + 2, window.innerWidth - menuW - 12);
    const top = Math.min(event.clientY + 2, window.innerHeight - menuH - 12);
    setContextMenu({ chatId: chat.id, top: Math.max(10, top), left: Math.max(10, left) });
  }

  function handleGroupieContextMenu(event: MouseEvent<HTMLDivElement>, groupie: GroupieProject) {
    event.preventDefault();
    event.stopPropagation();
    cancelChatHoverTimer();
    cancelGroupieHoverTimer();
    setHoveredChat(null);
    setGroupiePopover(null);
    setContextMenu(null);
    setMoveSubmenuOpen(false);
    const menuW = 196;
    const menuH = 140;
    const left = Math.min(event.clientX + 2, window.innerWidth - menuW - 12);
    const top = Math.min(event.clientY + 2, window.innerHeight - menuH - 12);
    setGroupieContextMenu({ groupieId: groupie.id, top: Math.max(10, top), left: Math.max(10, left) });
  }

  function openGroupiePopover(rect: DOMRect, groupieId: string, locked: boolean) {
    cancelPopoverClose();
    cancelChatHoverTimer();
    setHoveredChat(null);
    const clampedTop = Math.min(Math.max(12, rect.top - 10), window.innerHeight - 190);
    const left = Math.min(rect.right + 10, window.innerWidth - 280);
    setGroupiePopover({ groupieId, top: clampedTop, left, locked });
  }

  function handleGroupieEnter(event: MouseEvent<HTMLDivElement>, groupie: GroupieProject) {
    if (contextMenu) return;
    if (groupiePopover?.locked && groupiePopover.groupieId !== groupie.id) return;
    cancelPopoverClose();
    cancelGroupieHoverTimer();
    const rect = event.currentTarget.getBoundingClientRect();
    openGroupiePopover(
      rect,
      groupie.id,
      Boolean(groupiePopover?.locked && groupiePopover.groupieId === groupie.id),
    );
  }

  function handleGroupieLeave() {
    cancelGroupieHoverTimer();
    if (groupiePopover?.locked) return;
    schedulePopoverClose();
  }

  function renderChatRow(chat: ChatItem, variant: "groupie" | "standalone" | "pinned" | "agent") {
    const active = section.kind === "chat" && section.chatId === chat.id;
    const isPinned = pinnedChatIds.includes(chat.id);
    const isRunning = chat.status === "running" || sendingChatId === chat.id;
    const isRenaming = renamingChatId === chat.id;
    const isContextOpen = contextMenu?.chatId === chat.id;

    return (
      <SidebarChatRow
        key={`${variant}-${chat.id}`}
        chat={chat}
        variant={variant}
        active={active}
        isPinned={isPinned}
        isRunning={isRunning}
        isRenaming={isRenaming}
        isContextOpen={isContextOpen}
        renameDraft={renameDraft}
        renameInputRef={renameInputRef}
        onSetRenameDraft={setRenameDraft}
        onCommitRename={() => commitRename(chat.id)}
        onCancelRename={() => setRenamingChatId(null)}
        onMouseEnter={(e) => handleChatEnter(e, chat)}
        onMouseLeave={handleChatLeave}
        onContextMenu={(e) => handleChatContextMenu(e, chat)}
        onSelect={() => onSelectSection({ kind: "chat", chatId: chat.id })}
        onPopout={() => {
          setHoveredChat(null);
          onPopoutChat(chat.id, chat.title, chat.agentEmoji ?? undefined);
        }}
        onTogglePin={() => togglePinChat(chat.id)}
        onArchive={() => {
          setHoveredChat(null);
          onArchiveChat(chat.id);
        }}
      />
    );
  }

  return (
    <aside className="zbLeftPane" style={{ width }} aria-label="Workspace navigation">
      {/* Top Brand Bar: Zeto Wordmark (ZetBros O) + Spinning O Collapse Toggle */}
      <header className="zbLeftHeader">
        <div className="zbBrandWrap">
          <ZetoWordmark size="md" showByline />
        </div>
        <button
          type="button"
          className="zbSpinOButton"
          title="Collapse left sidebar"
          aria-label="Collapse left sidebar"
          onClick={onToggleLeftCollapse}
        >
          <img src="/brand/zetbros-o.png" alt="" className="zbSpinOImg" />
        </button>
      </header>

      <div className="zbLeftScroll">
        {/* Primary Icons: All in one horizontal line (extra icons wrap cleanly to the next line) */}
        <nav className="zbIconDock" aria-label="Primary sections">
          <button
            type="button"
            className={`zbIconDockBtn${section.kind === "assistant" ? " zbIconDockBtn--active" : ""}`}
            title={assistantName}
            onClick={() => onSelectSection({ kind: "assistant" })}
          >
            <Bot size={17} />
            <span className="zbIconDockLabel">{assistantName}</span>
          </button>

          <button
            type="button"
            className={`zbIconDockBtn${section.kind === "automations" ? " zbIconDockBtn--active" : ""}`}
            title="Automations — Visual Workflow Builder"
            onClick={() => onSelectSection({ kind: "automations" })}
          >
            <Workflow size={17} />
            <span className="zbIconDockLabel">Automations</span>
          </button>

          <button
            type="button"
            className={`zbIconDockBtn${section.kind === "hub" ? " zbIconDockBtn--active" : ""}`}
            title="MCP / Plugins"
            onClick={() => onSelectSection({ kind: "hub" })}
          >
            <Plug size={17} />
            <span className="zbIconDockLabel">MCP / Plugins</span>
          </button>

          <button
            type="button"
            className={`zbIconDockBtn${section.kind === "messenger" ? " zbIconDockBtn--active" : ""}`}
            title="Messenger"
            onClick={() => onSelectSection({ kind: "messenger" })}
          >
            <MessagesSquare size={17} />
            <span className="zbIconDockLabel">Messenger</span>
          </button>
        </nav>

        {/* My Org group: matches the box above with a slight gap and distinct shade */}
        <nav className="zbIconDock zbIconDock--org" aria-label="My Org navigation">
          <button
            type="button"
            className={`zbIconDockBtn${section.kind === "org" ? " zbIconDockBtn--active" : ""}`}
            title="My Org"
            aria-label="My Org"
            onClick={() => onSelectSection({ kind: "org" })}
          >
            <Network size={17} />
            <span className="zbIconDockLabel">My Org</span>
          </button>

          <button
            type="button"
            className={`zbIconDockBtn${section.kind === "wgo" ? " zbIconDockBtn--active" : ""}`}
            title="WGO — What's Going On"
            aria-label="WGO — What's Going On"
            onClick={() => onSelectSection({ kind: "wgo" })}
          >
            <Activity size={17} />
            <span className="zbIconDockLabel">WGO</span>
          </button>

          <button
            type="button"
            className={`zbIconDockBtn${section.kind === "kanban" ? " zbIconDockBtn--active" : ""}`}
            title="Org Workboard"
            aria-label="Org Workboard"
            onClick={() => onSelectSection({ kind: "kanban" })}
          >
            <Columns3 size={17} />
            <span className="zbIconDockLabel">Workboard</span>
          </button>
        </nav>

        {/* Pinned Section (appears whenever user pins a chat or Groupie) */}
        {hasPinned ? (
          <section className="zbNavGroup" aria-label="Pinned items">
            <div className="zbSectionHead">
              <button
                type="button"
                className="zbSectionToggleBtn"
                aria-expanded={pinnedSectionOpen}
                onClick={() => setPinnedSectionOpen((v) => !v)}
              >
                <span>Pinned</span>
                {pinnedSectionOpen ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
              </button>
            </div>
            {pinnedSectionOpen ? (
              <>
                {pinnedGroupies.map((groupie) => (
                  <div
                    key={`pinned-g-${groupie.id}`}
                    className="zbChatRow"
                    onMouseEnter={(e) => handleGroupieEnter(e, groupie)}
                    onMouseLeave={handleGroupieLeave}
                    onContextMenu={(e) => handleGroupieContextMenu(e, groupie)}
                  >
                    <button
                      type="button"
                      className="zbChatMainBtn"
                      onClick={() => toggleGroupie(groupie.id)}
                    >
                      <Folder size={13} style={{ flexShrink: 0, color: "var(--accent)" }} />
                      <span className="zbChatTitle">{groupie.name}</span>
                    </button>
                    <div className="zbChatHoverActions">
                      <button
                        type="button"
                        className="zbRowActionBtn zbRowActionBtn--pinned"
                        title="Unpin Groupie"
                        aria-label={`Unpin ${groupie.name}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          togglePinGroupie(groupie.id);
                        }}
                      >
                        <Pin size={13} />
                      </button>
                    </div>
                  </div>
                ))}
                {pinnedChats.map((chat) => renderChatRow(chat, "pinned"))}
              </>
            ) : null}
          </section>
        ) : null}

        {/* Agents created by the Main Assistant (above Groupies) */}
        <section className="zbNavGroup" aria-label="Agents">
          <div className="zbSectionHead">
            <button
              type="button"
              className="zbSectionToggleBtn"
              aria-expanded={agentsSectionOpen}
              onClick={() => setAgentsSectionOpen((v) => !v)}
            >
              <span>Agents</span>
              {agentsSectionOpen ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
            </button>
          </div>
          {agentsSectionOpen ? (
            agentChats.length > 0 ? (
              agentChats.map((chat) => renderChatRow(chat, "agent"))
            ) : (
              <span className="zbEmptyGroupieHint">No agents yet</span>
            )
          ) : null}
        </section>

        {/* Groupies (Clicking header collapses/expands all Groupies; clicking row collapses/expands that Groupie) */}
        <section className="zbNavGroup" aria-label="Groupies">
          <div className="zbSectionHead">
            <button
              type="button"
              className="zbSectionToggleBtn"
              aria-expanded={groupiesSectionOpen}
              onClick={() => setGroupiesSectionOpen((v) => !v)}
            >
              <span>Groupies</span>
              {groupiesSectionOpen ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
            </button>
            <button
              type="button"
              className="zbMiniIconBtn"
              title="Create new Groupie"
              aria-label="New Groupie"
              onClick={() => {
                setGroupiesSectionOpen(true);
                onOpenNewGroupie();
              }}
            >
              <Plus size={14} />
            </button>
          </div>

          {groupiesSectionOpen
            ? groupies.map((groupie) => {
            const isExpanded = expandedGroupies[groupie.id] ?? true;
            const groupChats = chats.filter((c) => c.groupieId === groupie.id && !isAgentChatItem(c));
            const isGroupSelected =
              section.kind === "groupie" && section.groupieId === groupie.id;
            const isPopoverOpen = groupiePopover?.groupieId === groupie.id;

            return (
              <div key={groupie.id} className="zbGroupieBlock">
                <div
                  className={`zbGroupieRow${isGroupSelected ? " zbGroupieRow--active" : ""}${isPopoverOpen ? " zbGroupieRow--hovered" : ""}`}
                  onMouseEnter={(e) => handleGroupieEnter(e, groupie)}
                  onMouseLeave={handleGroupieLeave}
                  onContextMenu={(e) => handleGroupieContextMenu(e, groupie)}
                >
                  <button
                    type="button"
                    className="zbGroupieMainBtn"
                    aria-expanded={isExpanded}
                    onClick={() => toggleGroupie(groupie.id)}
                  >
                    {isExpanded ? (
                      <FolderOpen size={15} className="zbGroupieFolderIcon" />
                    ) : (
                      <Folder size={15} className="zbGroupieFolderIcon" />
                    )}
                    <span>{groupie.name}</span>
                  </button>

                  <div className="zbGroupieHoverActions">
                    <button
                      type="button"
                      className="zbRowActionBtn"
                      title={`New chat in ${groupie.name}`}
                      aria-label={`New chat in ${groupie.name}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        setExpandedGroupies((prev) => ({ ...prev, [groupie.id]: true }));
                        setGroupiePopover(null);
                        onCreateChat(groupie.id);
                      }}
                    >
                      <SquarePen size={13.5} />
                    </button>
                  </div>
                </div>

                {isExpanded ? (
                  <div className="zbGroupieChats">
                    {groupChats.map((chat) => renderChatRow(chat, "groupie"))}
                    {groupChats.length === 0 ? (
                      <span className="zbEmptyGroupieHint">No chats</span>
                    ) : null}
                  </div>
                ) : null}
              </div>
            );
          })
            : null}
        </section>

        {/* Standalone Chats (Clicking header collapses/expands all standalone chats) */}
        <section className="zbNavGroup" aria-label="Standalone chats">
          <div className="zbSectionHead">
            <button
              type="button"
              className="zbSectionToggleBtn"
              aria-expanded={chatsSectionOpen}
              onClick={() => setChatsSectionOpen((v) => !v)}
            >
              <span>Chats</span>
              {chatsSectionOpen ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
            </button>
            <button
              type="button"
              className="zbMiniIconBtn"
              title="New standalone chat"
              aria-label="New standalone chat"
              onClick={() => {
                setChatsSectionOpen(true);
                onCreateChat(null);
              }}
            >
              <Plus size={14} />
            </button>
          </div>

          {chatsSectionOpen
            ? standaloneChats.map((chat) => renderChatRow(chat, "standalone"))
            : null}
        </section>
      </div>

      <LeftSidebarFooter
        signedIn={signedIn}
        nickname={nickname}
        email={email}
        theme={theme}
        profileMenuOpen={profileMenuOpen}
        profileBtnRef={profileBtnRef}
        profileMenuRef={profileMenuRef}
        onToggleProfileMenu={() => setProfileMenuOpen((prev) => !prev)}
        onCloseProfileMenu={() => setProfileMenuOpen(false)}
        onOpenSettings={onOpenSettings}
        onToggleTheme={onToggleTheme}
        onLogout={onLogout}
      />

      <LeftSidebarOverlays
        groupiePopover={groupiePopover}
        activePopoverGroupie={activePopoverGroupie}
        popoverRef={popoverRef}
        chats={chats}
        groupies={groupies}
        pinnedGroupieIds={pinnedGroupieIds}
        contextMenu={contextMenu}
        contextMenuChat={contextMenuChat}
        contextMenuRef={contextMenuRef}
        groupieContextMenu={groupieContextMenu}
        contextMenuGroupie={contextMenuGroupie}
        groupieContextMenuRef={groupieContextMenuRef}
        onCloseGroupieContextMenu={() => setGroupieContextMenu(null)}
        onArchiveGroupie={onArchiveGroupie}
        onDeleteGroupie={onDeleteGroupie}
        moveSubmenuOpen={moveSubmenuOpen}
        setMoveSubmenuOpen={setMoveSubmenuOpen}
        hoveredChat={hoveredChat}
        onCancelPopoverClose={cancelPopoverClose}
        onGroupieLeave={handleGroupieLeave}
        onTogglePinGroupie={togglePinGroupie}
        onCloseGroupiePopover={() => setGroupiePopover(null)}
        onEditGroupie={onEditGroupie}
        onStartRename={startRename}
        onCloseContextMenu={() => {
          setContextMenu(null);
          setMoveSubmenuOpen(false);
        }}
        onBranchChat={onBranchChat}
        onExpandGroupie={(groupieId) => setExpandedGroupies((prev) => ({ ...prev, [groupieId]: true }))}
        onMoveChatToProject={onMoveChatToProject}
        onDeleteChat={onDeleteChat}
      />
    </aside>
  );
}
