import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";

export function detectDesktopPlatform(): "win32" | "darwin" | "linux" {
  if (typeof navigator === "undefined") return "win32";
  const ua = `${navigator.platform ?? ""} ${navigator.userAgent ?? ""}`.toLowerCase();
  if (ua.includes("mac") || ua.includes("darwin")) return "darwin";
  if (ua.includes("linux")) return "linux";
  return "win32";
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function initDesktopBridge(): void {
  if (!isTauriRuntime()) return;

  const w = window as unknown as Record<string, unknown>;
  if (w.zetbrosWindow) return;

  const appWin = getCurrentWindow();

  const bridge = {
    isDesktop: true,
    platform: detectDesktopPlatform(),
    minimize: async () => {
      try {
        await invoke("window_minimize");
      } catch {
        await appWin.minimize().catch(() => undefined);
      }
    },
    toggleMaximize: async () => {
      try {
        return await invoke<boolean>("window_toggle_maximize");
      } catch {
        try {
          await appWin.toggleMaximize();
          return await appWin.isMaximized();
        } catch {
          return false;
        }
      }
    },
    maximize: async () => {
      try {
        await invoke<boolean>("window_toggle_maximize");
      } catch {
        await appWin.toggleMaximize().catch(() => undefined);
      }
    },
    isMaximized: async () => {
      try {
        return await invoke<boolean>("window_is_maximized");
      } catch {
        return appWin.isMaximized().catch(() => false);
      }
    },
    onMaximizedChanged: (callback: (maximized: boolean) => void) => {
      let unlisten: (() => void) | null = null;
      void appWin
        .onResized(() => {
          void bridge.isMaximized().then((m) => callback(Boolean(m))).catch(() => undefined);
        })
        .then((fn) => {
          unlisten = fn;
        })
        .catch(() => undefined);
      return () => {
        unlisten?.();
      };
    },
    close: async () => {
      try {
        await invoke("window_close");
      } catch {
        await appWin.close().catch(() => undefined);
      }
    },
    startDragging: () => {
      void appWin.startDragging().catch(() => undefined);
    },
    pickFolder: async (defaultPath?: string) => {
      const picked = await openDialog({
        directory: true,
        multiple: false,
        title: "Select Workspace Folder",
        defaultPath: defaultPath || undefined,
      });
      return typeof picked === "string" ? picked : null;
    },
    pickFiles: async (defaultPath?: string) => {
      const picked = await openDialog({
        directory: false,
        multiple: true,
        title: "Select Files",
        defaultPath: defaultPath || undefined,
      });
      if (Array.isArray(picked)) return picked;
      return typeof picked === "string" ? [picked] : [];
    },
    openExternal: async (url: string) => {
      try {
        await openUrl(url);
        return true;
      } catch {
        window.open(url, "_blank", "noopener,noreferrer");
        return true;
      }
    },
    revealInExplorer: async (filePath: string) => {
      await revealItemInDir(filePath);
      return true;
    },
    openAgentPopup: async (chatId: string, title: string) => {
      await invoke("open_agent_popup_window", { chatId, title });
      return true;
    },
  };

  w.zetbrosWindow = bridge;
  w.zetoDesktop = bridge;
}
