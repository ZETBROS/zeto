import { useEffect, useRef, useState } from "react";
import { Wallet } from "lucide-react";
import { billingApi, type AccountBillingResponse } from "../lib/api/apiBilling";
import { detectDesktopPlatform, initDesktopBridge, isTauriRuntime } from "../lib/desktop-bridge";
import type { SettingsTab, ThemeMode } from "../types";

type MenuId = "file" | "edit" | "view" | "help";

interface MenuEntry {
  readonly kind: "item";
  readonly label: string;
  readonly shortcut?: string;
  readonly onSelect: () => void;
}

interface MenuSeparator {
  readonly kind: "separator";
}

type MenuRow = MenuEntry | MenuSeparator;

interface DesktopWindowBridge {
  readonly minimize?: () => Promise<void> | void;
  readonly toggleMaximize?: () => Promise<boolean> | void;
  readonly maximize?: () => Promise<void> | void;
  readonly isMaximized?: () => Promise<boolean>;
  readonly onMaximizedChanged?: (cb: (maximized: boolean) => void) => () => void;
  readonly close?: () => Promise<void> | void;
}

function getDesktopBridge(): DesktopWindowBridge | undefined {
  if (isTauriRuntime()) {
    initDesktopBridge();
  }
  const w = window as unknown as {
    zetbrosWindow?: DesktopWindowBridge;
    electronAPI?: DesktopWindowBridge;
  };
  return w.zetbrosWindow ?? w.electronAPI;
}

export function WindowTitleBar({
  theme,
  leftCollapsed,
  rightCollapsed,
  hideRightToggle = false,
  popupTitle,
  popupEmoji,
  signedIn = false,
  backendOnline = false,
  onNewChat,
  onNewGroupie,
  onOpenSettings,
  onToggleLeft,
  onToggleRight,
  onToggleTheme,
  onNotify,
}: {
  readonly theme: ThemeMode;
  readonly leftCollapsed: boolean;
  readonly rightCollapsed: boolean;
  readonly hideRightToggle?: boolean;
  readonly popupTitle?: string;
  readonly popupEmoji?: string;
  readonly signedIn?: boolean;
  readonly backendOnline?: boolean;
  readonly onNewChat: () => void;
  readonly onNewGroupie: () => void;
  readonly onOpenSettings: (tab?: SettingsTab) => void;
  readonly onToggleLeft: () => void;
  readonly onToggleRight: () => void;
  readonly onToggleTheme: () => void;
  readonly onNotify: (msg: string) => void;
}) {
  const [openMenu, setOpenMenu] = useState<MenuId | null>(null);
  const [creditsBalance, setCreditsBalance] = useState<number | null>(null);
  const [isMaximized, setIsMaximized] = useState<boolean>(
    () => typeof document !== "undefined" && Boolean(document.fullscreenElement),
  );
  const barRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!signedIn || !backendOnline) {
      setCreditsBalance(null);
      return;
    }
    let cancelled = false;
    void billingApi
      .getBilling()
      .then((res) => {
        if (cancelled) return;
        const bal = res.credits?.balanceCredits;
        setCreditsBalance(res.signedIn && typeof bal === "number" ? bal : null);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [signedIn, backendOnline]);

  useEffect(() => {
    function onAuthEvent(ev: Event) {
      const detail = (ev as CustomEvent<{
        readonly signedIn?: boolean;
        readonly billing?: AccountBillingResponse;
      }>).detail;
      if (detail?.signedIn === false) {
        setCreditsBalance(null);
        return;
      }
      const bal = detail?.billing?.credits?.balanceCredits;
      if (typeof bal === "number" && Number.isFinite(bal)) {
        setCreditsBalance(bal);
      }
    }
    window.addEventListener("zeto-account-auth-changed", onAuthEvent);
    return () => window.removeEventListener("zeto-account-auth-changed", onAuthEvent);
  }, []);

  useEffect(() => {
    const bridge = getDesktopBridge();
    if (bridge?.isMaximized) {
      void bridge.isMaximized().then((m) => setIsMaximized(Boolean(m))).catch(() => undefined);
    }
    const unsub = bridge?.onMaximizedChanged?.((m) => setIsMaximized(Boolean(m)));
    function onFsChange() {
      setIsMaximized(Boolean(document.fullscreenElement));
    }
    document.addEventListener("fullscreenchange", onFsChange);
    return () => {
      unsub?.();
      document.removeEventListener("fullscreenchange", onFsChange);
    };
  }, []);

  useEffect(() => {
    if (!openMenu) return;
    function onPointerDown(e: MouseEvent) {
      if (barRef.current && !barRef.current.contains(e.target as Node)) {
        setOpenMenu(null);
      }
    }
    function onKeyDown(e: KeyboardEvent) {
      if (e.key === "Escape") setOpenMenu(null);
    }
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [openMenu]);

  useEffect(() => {
    function onShortcut(e: KeyboardEvent) {
      const mod = e.metaKey || e.ctrlKey;
      if (!mod || e.altKey) return;
      const key = e.key.toLowerCase();
      if (popupTitle) {
        if (key === "j" && !e.shiftKey && !hideRightToggle) {
          e.preventDefault();
          onToggleRight();
        }
        return;
      }
      if (key === ",") {
        e.preventDefault();
        onOpenSettings("skills");
      } else if (key === "b" && !e.shiftKey) {
        e.preventDefault();
        onToggleLeft();
      } else if (key === "j" && !e.shiftKey) {
        if (hideRightToggle) return;
        e.preventDefault();
        onToggleRight();
      }
    }
    window.addEventListener("keydown", onShortcut);
    return () => window.removeEventListener("keydown", onShortcut);
  }, [hideRightToggle, onOpenSettings, onToggleLeft, onToggleRight, popupTitle]);

  async function handleToggleFullscreen() {
    const bridge = getDesktopBridge();
    if (bridge?.toggleMaximize) {
      try {
        const next = await bridge.toggleMaximize();
        if (typeof next === "boolean") {
          setIsMaximized(next);
        } else {
          setIsMaximized((prev) => !prev);
        }
      } catch {
        setIsMaximized((prev) => !prev);
      }
      return;
    }
    if (bridge?.maximize) {
      await Promise.resolve(bridge.maximize()).catch(() => undefined);
      setIsMaximized((prev) => !prev);
      return;
    }
    try {
      if (document.fullscreenElement) {
        await document.exitFullscreen();
      } else {
        await document.documentElement.requestFullscreen();
      }
    } catch {
      setIsMaximized((prev) => !prev);
    }
  }

  function handleMinimize() {
    const bridge = getDesktopBridge();
    if (bridge?.minimize) {
      void Promise.resolve(bridge.minimize()).catch(() => undefined);
      return;
    }
    if (document.fullscreenElement) {
      void document.exitFullscreen().catch(() => undefined);
    }
    window.blur();
    onNotify("Window minimize works natively in desktop shell mode.");
  }

  function handleClose() {
    const bridge = getDesktopBridge();
    if (bridge?.close) {
      void Promise.resolve(bridge.close()).catch(() => undefined);
      return;
    }
    window.close();
    onNotify("Close the browser tab to exit Zeto.");
  }

  const modLabel = detectDesktopPlatform() === "darwin" ? "⌘" : "Ctrl+";

  const menus: Record<MenuId, { readonly label: string; readonly items: readonly MenuRow[] }> = {
    file: {
      label: "File",
      items: [
        { kind: "item", label: "New Chat", onSelect: onNewChat },
        { kind: "item", label: "New Groupie…", onSelect: onNewGroupie },
        { kind: "separator" },
        {
          kind: "item",
          label: "Settings",
          shortcut: `${modLabel},`,
          onSelect: () => onOpenSettings("skills"),
        },
        {
          kind: "item",
          label: "Reload Window",
          shortcut: `${modLabel}R`,
          onSelect: () => window.location.reload(),
        },
      ],
    },
    edit: {
      label: "Edit",
      items: [
        {
          kind: "item",
          label: "Undo",
          shortcut: `${modLabel}Z`,
          onSelect: () => document.execCommand("undo"),
        },
        {
          kind: "item",
          label: "Redo",
          shortcut: `${modLabel}Y`,
          onSelect: () => document.execCommand("redo"),
        },
        { kind: "separator" },
        {
          kind: "item",
          label: "Cut",
          shortcut: `${modLabel}X`,
          onSelect: () => document.execCommand("cut"),
        },
        {
          kind: "item",
          label: "Copy",
          shortcut: `${modLabel}C`,
          onSelect: () => document.execCommand("copy"),
        },
        { kind: "separator" },
        {
          kind: "item",
          label: "Find in Chat",
          shortcut: `${modLabel}F`,
          onSelect: () => {
            window.dispatchEvent(new CustomEvent("zeto:open-chat-find"));
          },
        },
      ],
    },
    view: {
      label: "View",
      items: [
        {
          kind: "item",
          label: leftCollapsed ? "Show Left Sidebar" : "Hide Left Sidebar",
          shortcut: `${modLabel}B`,
          onSelect: onToggleLeft,
        },
        ...(hideRightToggle
          ? []
          : [
              {
                kind: "item" as const,
                label: rightCollapsed ? "Show Right Bar" : "Hide Right Bar",
                shortcut: `${modLabel}J`,
                onSelect: onToggleRight,
              },
            ]),
        { kind: "separator" },
        {
          kind: "item",
          label: theme === "dark" ? "Switch to Light Theme" : "Switch to Dark Theme",
          onSelect: onToggleTheme,
        },
        {
          kind: "item",
          label: isMaximized ? "Exit Full Screen" : "Full Screen",
          shortcut: "F11",
          onSelect: () => {
            void handleToggleFullscreen();
          },
        },
      ],
    },
    help: {
      label: "Help",
      items: [
        {
          kind: "item",
          label: "Skills & Settings",
          onSelect: () => onOpenSettings("skills"),
        },
        {
          kind: "item",
          label: "Models",
          onSelect: () => onOpenSettings("api-keys"),
        },
        { kind: "separator" },
        {
          kind: "item",
          label: "About Zeto",
          onSelect: () => onNotify("Zeto · A product of ZetBros"),
        },
      ],
    },
  };

  const menuOrder: readonly MenuId[] = ["file", "edit", "view", "help"];

  return (
    <header
      ref={barRef}
      className="zbWindowBar"
      role="banner"
      aria-label="Application menu and window controls"
    >
      {popupTitle ? (
        <div
          className="zbWindowPopupTitle"
          data-tauri-drag-region
          onDoubleClick={() => {
            void handleToggleFullscreen();
          }}
        >
          {popupEmoji ? (
            <span className="zbWindowPopupEmoji" aria-hidden="true" data-tauri-drag-region>
              {popupEmoji}
            </span>
          ) : null}
          <span className="zbWindowPopupLabel" data-tauri-drag-region>
            {popupTitle}
          </span>
        </div>
      ) : (
      <div className="zbWindowMenus" role="menubar" aria-label="Main menu">
        {menuOrder.map((id) => {
          const menu = menus[id];
          const isOpen = openMenu === id;
          return (
            <div key={id} className="zbWindowMenuWrap">
              <button
                type="button"
                role="menuitem"
                aria-haspopup="menu"
                aria-expanded={isOpen}
                className={`zbWindowMenuBtn${isOpen ? " zbWindowMenuBtn--open" : ""}`}
                onClick={() => setOpenMenu(isOpen ? null : id)}
                onMouseEnter={() => {
                  if (openMenu !== null && openMenu !== id) setOpenMenu(id);
                }}
              >
                {menu.label}
              </button>

              {isOpen ? (
                <div className="zbWindowMenuPop" role="menu" aria-label={menu.label}>
                  {menu.items.map((row, idx) =>
                    row.kind === "separator" ? (
                      <div key={`sep-${idx}`} className="zbWindowMenuSep" role="separator" />
                    ) : (
                      <button
                        key={row.label}
                        type="button"
                        role="menuitem"
                        className="zbWindowMenuItem"
                        onClick={() => {
                          setOpenMenu(null);
                          row.onSelect();
                        }}
                      >
                        <span>{row.label}</span>
                        {row.shortcut ? (
                          <span className="zbWindowMenuShortcut">{row.shortcut}</span>
                        ) : null}
                      </button>
                    ),
                  )}
                </div>
              ) : null}
            </div>
          );
        })}
      </div>
      )}

      <div
        className="zbWindowDragSpacer"
        data-tauri-drag-region
        onDoubleClick={() => {
          void handleToggleFullscreen();
        }}
      />

      {signedIn && creditsBalance !== null ? (
        <button
          type="button"
          className={`zbCreditsPill${
            creditsBalance <= 0
              ? " zbCreditsPill--empty"
              : creditsBalance <= 10
                ? " zbCreditsPill--low"
                : ""
          }`}
          title="ZetBros credits available — click to open Billing"
          aria-label={`${creditsBalance} credits available. Open Billing.`}
          onMouseDown={(e) => e.stopPropagation()}
          onClick={() => onOpenSettings("billing")}
        >
          <Wallet size={12} aria-hidden="true" />
          <span>{creditsBalance.toLocaleString("en-US", { maximumFractionDigits: 2 })} cr</span>
        </button>
      ) : null}

      <div
        className="zbWindowControls"
        aria-label="Window controls"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <button
          type="button"
          className="zbWinCtrlBtn"
          aria-label="Minimize"
          title="Minimize"
          onMouseDown={(e) => e.stopPropagation()}
          onClick={handleMinimize}
        >
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
            <path d="M1 5H9" stroke="currentColor" strokeWidth="1.15" strokeLinecap="round" />
          </svg>
        </button>

        <button
          type="button"
          className="zbWinCtrlBtn"
          aria-label={isMaximized ? "Restore" : "Maximize"}
          title={isMaximized ? "Restore" : "Maximize"}
          onMouseDown={(e) => e.stopPropagation()}
          onClick={() => {
            void handleToggleFullscreen();
          }}
        >
          {isMaximized ? (
            <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
              <path
                d="M3 3V1.5H8.5V7H7M1.5 3H7V8.5H1.5V3Z"
                stroke="currentColor"
                strokeWidth="1.05"
                strokeLinejoin="round"
              />
            </svg>
          ) : (
            <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
              <rect
                x="1.5"
                y="1.5"
                width="7"
                height="7"
                rx="0.8"
                stroke="currentColor"
                strokeWidth="1.05"
              />
            </svg>
          )}
        </button>

        <button
          type="button"
          className="zbWinCtrlBtn zbWinCtrlBtn--close"
          aria-label="Close"
          title="Close"
          onMouseDown={(e) => e.stopPropagation()}
          onClick={handleClose}
        >
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
            <path
              d="M1.75 1.75L8.25 8.25M8.25 1.75L1.75 8.25"
              stroke="currentColor"
              strokeWidth="1.15"
              strokeLinecap="round"
            />
          </svg>
        </button>
      </div>
    </header>
  );
}
