import type { MouseEvent, RefObject } from "react";
import { createPortal } from "react-dom";
import {
  Archive,
  Bot,
  Calendar,
  Check,
  ChevronRight,
  Folder,
  FolderInput,
  FolderMinus,
  FolderOpen,
  GitFork,
  LogOut,
  Mail,
  MessageCircle,
  MessageSquare,
  Pencil,
  PictureInPicture2,
  Pin,
  Settings,
  Trash2,
  User,
} from "lucide-react";
import type { ChatItem, GroupieProject, ThemeMode } from "../../types";
import { SidebarUpdateControl } from "./SidebarUpdateControl";

export interface HoveredChatInfo {
  readonly chat: ChatItem;
  readonly top: number;
  readonly left: number;
}

export interface ActiveGroupiePopover {
  readonly groupieId: string;
  readonly top: number;
  readonly left: number;
  readonly locked: boolean;
}

export interface ChatContextMenuState {
  readonly chatId: string;
  readonly top: number;
  readonly left: number;
}

export function isAgentChatItem(c: ChatItem): boolean {
  return Boolean(c.isAgentChat || c.id.startsWith("agent-"));
}

function formatLastUsed(chat: ChatItem): string {
  const raw = chat.lastUsedAt;
  if (raw) {
    const parsed = new Date(raw);
    if (!Number.isNaN(parsed.getTime())) {
      const datePart = parsed.toLocaleDateString("en-US", {
        month: "short",
        day: "numeric",
        year: "numeric",
      });
      const timePart = parsed.toLocaleTimeString("en-US", {
        hour: "2-digit",
        minute: "2-digit",
      });
      return `${datePart} · ${timePart}`;
    }
    return raw;
  }
  return chat.createdAt;
}

export function SidebarChatRow({
  chat,
  variant,
  active,
  isPinned,
  isRunning,
  isRenaming,
  isContextOpen,
  renameDraft,
  renameInputRef,
  onSetRenameDraft,
  onCommitRename,
  onCancelRename,
  onMouseEnter,
  onMouseLeave,
  onContextMenu,
  onSelect,
  onPopout,
  onTogglePin,
  onArchive,
}: {
  readonly chat: ChatItem;
  readonly variant: "groupie" | "standalone" | "pinned" | "agent";
  readonly active: boolean;
  readonly isPinned: boolean;
  readonly isRunning: boolean;
  readonly isRenaming: boolean;
  readonly isContextOpen: boolean;
  readonly renameDraft: string;
  readonly renameInputRef: RefObject<HTMLInputElement | null>;
  readonly onSetRenameDraft: (val: string) => void;
  readonly onCommitRename: () => void;
  readonly onCancelRename: () => void;
  readonly onMouseEnter: (event: MouseEvent<HTMLDivElement>) => void;
  readonly onMouseLeave: () => void;
  readonly onContextMenu: (event: MouseEvent<HTMLDivElement>) => void;
  readonly onSelect: () => void;
  readonly onPopout: () => void;
  readonly onTogglePin: () => void;
  readonly onArchive: () => void;
}) {
  const totalAdd = chat.changedFiles?.reduce((sum, f) => sum + f.added, 0) ?? 0;
  const totalDel = chat.changedFiles?.reduce((sum, f) => sum + f.removed, 0) ?? 0;

  return (
    <div
      className={`zbChatRow${active ? " zbChatRow--active" : ""}${isRunning ? " zbChatRow--running" : ""}${isContextOpen ? " zbChatRow--context" : ""}`}
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
      onContextMenu={onContextMenu}
    >
      {isRenaming ? (
        <div className="zbInlineRenameWrap">
          <span
            className={`zbStatusDot ${isRunning ? "zbStatusDot--running" : `zbStatusDot--${chat.status}`}`}
          />
          <input
            ref={renameInputRef}
            type="text"
            className="zbInlineRenameInput"
            value={renameDraft}
            aria-label="Rename chat"
            onChange={(e) => onSetRenameDraft(e.target.value)}
            onBlur={onCommitRename}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                onCommitRename();
              } else if (e.key === "Escape") {
                e.preventDefault();
                onCancelRename();
              }
            }}
          />
        </div>
      ) : (
        <>
          <button
            type="button"
            className="zbChatMainBtn"
            onClick={onSelect}
          >
            {isRunning ? (
              <span
                className="zbStatusDot zbStatusDot--running"
                title="Running"
                aria-label="Running"
              />
            ) : variant === "agent" || isAgentChatItem(chat) ? (
              chat.agentEmoji ? (
                <span className="zbAgentEmoji zbAgentEmoji--sm" aria-hidden="true">
                  {chat.agentEmoji}
                </span>
              ) : (
                <Bot size={13} style={{ flexShrink: 0, color: "#a855f7" }} />
              )
            ) : variant === "groupie" ? (
              <span className={`zbStatusDot zbStatusDot--${chat.status}`} />
            ) : variant === "standalone" ? (
              <MessageSquare size={13} style={{ flexShrink: 0, opacity: 0.6 }} />
            ) : (
              <span className={`zbStatusDot zbStatusDot--${chat.status}`} />
            )}
            <span className="zbChatTitle">{chat.title}</span>
          </button>

          <span className="zbChatMetaRight">
            {variant === "groupie" && (totalAdd > 0 || totalDel > 0) ? (
              <span className="zbChatDiffTiny">
                <span className="zbDiffAdd">+{totalAdd}</span>
                <span className="zbDiffDel">-{totalDel}</span>
              </span>
            ) : null}
            <span>{chat.updatedAgo}</span>
          </span>

          <div className="zbChatHoverActions">
            <button
              type="button"
              className="zbRowActionBtn"
              title={`Pop out ${chat.title}`}
              aria-label={`Pop out ${chat.title}`}
              onClick={(e) => {
                e.stopPropagation();
                onPopout();
              }}
            >
              <PictureInPicture2 size={13} />
            </button>
            <button
              type="button"
              className={`zbRowActionBtn${isPinned ? " zbRowActionBtn--pinned" : ""}`}
              title={isPinned ? "Unpin chat" : "Pin chat"}
              aria-label={isPinned ? `Unpin ${chat.title}` : `Pin ${chat.title}`}
              onClick={(e) => {
                e.stopPropagation();
                onTogglePin();
              }}
            >
              <Pin size={13} />
            </button>
            {!chat.isBuiltinAgent ? (
              <button
                type="button"
                className="zbRowActionBtn"
                title="Archive chat"
                aria-label={`Archive ${chat.title}`}
                onClick={(e) => {
                  e.stopPropagation();
                  onArchive();
                }}
              >
                <Archive size={13} />
              </button>
            ) : null}
          </div>
        </>
      )}
    </div>
  );
}

export function LeftSidebarFooter({
  signedIn,
  nickname,
  email,
  profileMenuOpen,
  profileBtnRef,
  profileMenuRef,
  onToggleProfileMenu,
  onCloseProfileMenu,
  onOpenSettings,
  onLogout,
}: {
  readonly signedIn: boolean;
  readonly nickname: string;
  readonly email: string;
  readonly theme?: ThemeMode;
  readonly profileMenuOpen: boolean;
  readonly profileBtnRef: RefObject<HTMLButtonElement | null>;
  readonly profileMenuRef: RefObject<HTMLDivElement | null>;
  readonly onToggleProfileMenu: () => void;
  readonly onCloseProfileMenu: () => void;
  readonly onOpenSettings: () => void;
  readonly onToggleTheme?: () => void;
  readonly onLogout: () => void;
}) {
  return (
    <footer className="zbLeftFooter">
      <button
        ref={profileBtnRef}
        type="button"
        className={`zbProfileChip${profileMenuOpen ? " zbProfileChip--open" : ""}`}
        aria-haspopup="menu"
        aria-expanded={profileMenuOpen}
        onClick={onToggleProfileMenu}
        title={signedIn && email ? `${nickname || "ZetBros Member"} (${email})` : "Local mode — ZetBros sign-in optional"}
      >
        <span className="zbProfileAvatar" aria-hidden="true">
          <User size={15} />
        </span>
        <span className="zbProfileName">{nickname || (signedIn ? "ZetBros" : "Local Mode")}</span>
      </button>

      {profileMenuOpen ? (
        <div
          ref={profileMenuRef}
          className="zbProfilePopover"
          role="menu"
          aria-label="Account profile"
        >
          <div className="zbProfilePopHeader">
            <span className="zbProfileAvatar" aria-hidden="true">
              <User size={15} />
            </span>
            <div className="zbProfilePopIdentity">
              <div className="zbProfilePopName">
                {nickname || (signedIn ? "ZetBros Member" : "Local Mode")}
              </div>
              <div className="zbProfilePopEmail" title={email || "No account required"}>
                <Mail size={12} style={{ flexShrink: 0, opacity: 0.72 }} />
                <span>{signedIn && email ? email : "Using your own API keys"}</span>
              </div>
            </div>
          </div>
          <div className="zbProfilePopDivider" />
          {signedIn ? (
            <button
              type="button"
              role="menuitem"
              className="zbProfilePopLogout"
              onClick={() => {
                onCloseProfileMenu();
                onLogout();
              }}
            >
              <LogOut size={14} />
              <span>Sign out</span>
            </button>
          ) : (
            <button
              type="button"
              role="menuitem"
              className="zbProfilePopLogout"
              onClick={() => {
                onCloseProfileMenu();
                onOpenSettings();
              }}
            >
              <User size={14} />
              <span>Link zeto.zetbros.com account</span>
            </button>
          )}
        </div>
      ) : null}

      <div className="zbLeftFooterIcons">
        <SidebarUpdateControl />
        <button
          type="button"
          className="zbThemeQuickBtn"
          onClick={onOpenSettings}
          title="Settings"
          aria-label="Settings"
        >
          <Settings size={16} />
        </button>
      </div>
    </footer>
  );
}

export function LeftSidebarOverlays({
  groupiePopover,
  activePopoverGroupie,
  popoverRef,
  chats,
  groupies,
  pinnedGroupieIds,
  contextMenu,
  contextMenuChat,
  contextMenuRef,
  groupieContextMenu,
  contextMenuGroupie,
  groupieContextMenuRef,
  onCloseGroupieContextMenu,
  onArchiveGroupie,
  onDeleteGroupie,
  moveSubmenuOpen,
  setMoveSubmenuOpen,
  hoveredChat,
  onCancelPopoverClose,
  onGroupieLeave,
  onTogglePinGroupie,
  onCloseGroupiePopover,
  onEditGroupie,
  onStartRename,
  onCloseContextMenu,
  onBranchChat,
  onExpandGroupie,
  onMoveChatToProject,
  onDeleteChat,
}: {
  readonly groupiePopover: ActiveGroupiePopover | null;
  readonly activePopoverGroupie: GroupieProject | null;
  readonly popoverRef: RefObject<HTMLDivElement | null>;
  readonly chats: readonly ChatItem[];
  readonly groupies: readonly GroupieProject[];
  readonly pinnedGroupieIds: readonly string[];
  readonly contextMenu: ChatContextMenuState | null;
  readonly contextMenuChat: ChatItem | null;
  readonly contextMenuRef: RefObject<HTMLDivElement | null>;
  readonly groupieContextMenu?: { readonly groupieId: string; readonly top: number; readonly left: number } | null;
  readonly contextMenuGroupie?: GroupieProject | null;
  readonly groupieContextMenuRef?: RefObject<HTMLDivElement | null>;
  readonly onCloseGroupieContextMenu?: () => void;
  readonly onArchiveGroupie?: (groupieId: string) => void;
  readonly onDeleteGroupie?: (groupieId: string) => void;
  readonly moveSubmenuOpen: boolean;
  readonly setMoveSubmenuOpen: (updater: boolean | ((v: boolean) => boolean)) => void;
  readonly hoveredChat: HoveredChatInfo | null;
  readonly onCancelPopoverClose: () => void;
  readonly onGroupieLeave: () => void;
  readonly onTogglePinGroupie: (groupieId: string) => void;
  readonly onCloseGroupiePopover: () => void;
  readonly onEditGroupie: (groupieId: string) => void;
  readonly onStartRename: (chat: ChatItem) => void;
  readonly onCloseContextMenu: () => void;
  readonly onBranchChat: (chatId: string) => void;
  readonly onExpandGroupie: (groupieId: string) => void;
  readonly onMoveChatToProject: (chatId: string, targetGroupieId: string | null) => void;
  readonly onDeleteChat: (chatId: string) => void;
}) {
  return (
    <>
      {/* Minimal Floating Project Popover (Project Name + Pin · N chat(s) · Path · Edit project) */}
      {groupiePopover && activePopoverGroupie ? (() => {
        const g = activePopoverGroupie;
        const gChatsCount = chats.filter((c) => c.groupieId === g.id).length;
        const isGroupPinned = pinnedGroupieIds.includes(g.id);
        return (
          <div
            ref={popoverRef}
            className="zbProjectPopover"
            role="dialog"
            aria-label={`${g.name} Groupie details`}
            style={{ top: groupiePopover.top, left: groupiePopover.left }}
            onMouseEnter={onCancelPopoverClose}
            onMouseLeave={onGroupieLeave}
          >
            <div className="zbProjectPopHeader">
              <div className="zbProjectPopTitleWrap">
                <Folder size={15} className="zbProjectPopIcon" />
                <span className="zbProjectPopTitle">{g.name}</span>
              </div>
              <button
                type="button"
                className={`zbRowActionBtn${isGroupPinned ? " zbRowActionBtn--pinned" : ""}`}
                title={isGroupPinned ? "Unpin Groupie" : "Pin Groupie"}
                aria-label={isGroupPinned ? `Unpin ${g.name}` : `Pin ${g.name}`}
                onClick={() => onTogglePinGroupie(g.id)}
              >
                <Pin size={14} />
              </button>
            </div>

            <div className="zbProjectPopRow">
              <MessageCircle size={14} className="zbProjectPopIcon" />
              <span>
                {gChatsCount} {gChatsCount === 1 ? "chat" : "chats"}
              </span>
            </div>

            <div className="zbProjectPopDivider" />

            <div className="zbProjectPopRow" title={g.workspacePath}>
              <Folder size={14} className="zbProjectPopIcon" />
              <span className="zbProjectPopPath">{g.workspacePath}</span>
            </div>

            <div className="zbProjectPopDivider" />

            <button
              type="button"
              className="zbProjectPopEditBtn"
              onClick={() => {
                onCloseGroupiePopover();
                onEditGroupie(g.id);
              }}
            >
              <Settings size={14} />
              <span>Edit Groupie</span>
            </button>
          </div>
        );
      })() : null}

      {/* Right-Click Chat Context Menu (Rename · Branch chat · Move to Groupies · Permanently delete) */}
      {contextMenu && contextMenuChat && typeof document !== "undefined"
        ? createPortal(
            <div
              ref={contextMenuRef}
              className="zbContextMenu"
              role="menu"
              aria-label="Chat actions"
              style={{ top: contextMenu.top, left: contextMenu.left }}
            >
              <button
                type="button"
                role="menuitem"
                className="zbContextMenuItem"
                onClick={() => onStartRename(contextMenuChat)}
              >
                <Pencil size={14} />
                <span>Rename</span>
              </button>

              <button
                type="button"
                role="menuitem"
                className="zbContextMenuItem"
                onClick={() => {
                  const targetId = contextMenuChat.id;
                  onCloseContextMenu();
                  onBranchChat(targetId);
                }}
              >
                <GitFork size={14} />
                <span>Branch chat</span>
              </button>

              <div
                className="zbContextSubmenuWrap"
                onMouseEnter={() => setMoveSubmenuOpen(true)}
                onMouseLeave={() => setMoveSubmenuOpen(false)}
              >
                <button
                  type="button"
                  role="menuitem"
                  aria-haspopup="menu"
                  aria-expanded={moveSubmenuOpen}
                  className="zbContextMenuItem"
                  onClick={() => setMoveSubmenuOpen((v) => !v)}
                >
                  <FolderInput size={14} />
                  <span>Move to Groupies</span>
                  <ChevronRight size={13} className="zbContextMenuChevron" />
                </button>

                {moveSubmenuOpen ? (
                  <div className="zbContextSubmenu" role="menu" aria-label="Target Groupie">
                    {groupies.map((g) => {
                      const isCurrent = contextMenuChat.groupieId === g.id;
                      return (
                        <button
                          key={g.id}
                          type="button"
                          role="menuitem"
                          className="zbContextMenuItem"
                          onClick={() => {
                            onExpandGroupie(g.id);
                            onMoveChatToProject(contextMenuChat.id, g.id);
                            onCloseContextMenu();
                          }}
                        >
                          <Folder size={13.5} style={{ color: "var(--accent)" }} />
                          <span className="zbContextSubmenuLabel">{g.name}</span>
                          {isCurrent ? <Check size={13} style={{ color: "var(--accent)" }} /> : null}
                        </button>
                      );
                    })}
                    {contextMenuChat.groupieId !== null ? (
                      <>
                        <div className="zbContextMenuDivider" />
                        <button
                          type="button"
                          role="menuitem"
                          className="zbContextMenuItem"
                          onClick={() => {
                            onMoveChatToProject(contextMenuChat.id, null);
                            onCloseContextMenu();
                          }}
                        >
                          <MessageSquare size={13.5} />
                          <span>Standalone chats</span>
                        </button>
                      </>
                    ) : null}
                  </div>
                ) : null}
              </div>

              {contextMenuChat.groupieId !== null ? (
                <button
                  type="button"
                  role="menuitem"
                  className="zbContextMenuItem"
                  onClick={() => {
                    const targetId = contextMenuChat.id;
                    onCloseContextMenu();
                    onMoveChatToProject(targetId, null);
                  }}
                >
                  <FolderMinus size={14} />
                  <span>Remove from groupie</span>
                </button>
              ) : null}

              {!contextMenuChat.isBuiltinAgent ? (
                <>
                  <div className="zbContextMenuDivider" />

                  <button
                    type="button"
                    role="menuitem"
                    className="zbContextMenuItem zbContextMenuItem--danger"
                    onClick={() => {
                      const targetId = contextMenuChat.id;
                      onCloseContextMenu();
                      onDeleteChat(targetId);
                    }}
                  >
                    <Trash2 size={14} />
                    <span>Permanently delete</span>
                  </button>
                </>
              ) : null}
            </div>,
            document.body,
          )
        : null}

      {/* Right-Click Groupie Folder Context Menu (Edit · Archive · Delete) */}
      {groupieContextMenu && contextMenuGroupie && typeof document !== "undefined"
        ? createPortal(
            <div
              ref={groupieContextMenuRef}
              className="zbContextMenu"
              role="menu"
              aria-label="Groupie actions"
              style={{ top: groupieContextMenu.top, left: groupieContextMenu.left }}
            >
              <button
                type="button"
                role="menuitem"
                className="zbContextMenuItem"
                onClick={() => {
                  const targetId = contextMenuGroupie.id;
                  onCloseGroupieContextMenu?.();
                  onEditGroupie(targetId);
                }}
              >
                <Pencil size={14} />
                <span>Edit</span>
              </button>

              <button
                type="button"
                role="menuitem"
                className="zbContextMenuItem"
                onClick={() => {
                  const targetId = contextMenuGroupie.id;
                  onCloseGroupieContextMenu?.();
                  onArchiveGroupie?.(targetId);
                }}
              >
                <Archive size={14} />
                <span>Archive</span>
              </button>

              <div className="zbContextMenuDivider" />

              <button
                type="button"
                role="menuitem"
                className="zbContextMenuItem zbContextMenuItem--danger"
                onClick={() => {
                  const targetId = contextMenuGroupie.id;
                  onCloseGroupieContextMenu?.();
                  onDeleteGroupie?.(targetId);
                }}
              >
                <Trash2 size={14} />
                <span>Delete</span>
              </button>
            </div>,
            document.body,
          )
        : null}

      {/* Chat Hover Tooltip: Shows Workspace & Last Used Date ONLY */}
      {hoveredChat && !contextMenu && typeof document !== "undefined"
        ? createPortal(
            <div
              className="zbChatHoverCard"
              role="tooltip"
              style={{ top: hoveredChat.top, left: hoveredChat.left }}
            >
              <div className="zbChatHoverRow" title={hoveredChat.chat.workspacePath}>
                <FolderOpen size={13} style={{ color: "var(--accent)", flexShrink: 0 }} />
                <span className="zbChatHoverValue">{hoveredChat.chat.workspaceName}</span>
              </div>
              <div className="zbChatHoverRow">
                <Calendar size={13} style={{ color: "var(--accent)", flexShrink: 0 }} />
                <span>
                  Last used: <strong>{formatLastUsed(hoveredChat.chat)}</strong>
                </span>
              </div>
            </div>,
            document.body,
          )
        : null}
    </>
  );
}
