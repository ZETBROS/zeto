import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { apiFetch } from "./apiClient";
import { APP_VERSION } from "../appVersion";

export interface CrashReportConfig {
  readonly enabled: boolean;
  readonly autoSend: boolean;
  readonly endpoint?: string;
}

export interface DiagnosticsSnapshot {
  readonly ok: boolean;
  readonly appVersion: string;
  readonly os: string;
  readonly arch: string;
  readonly dbHealthy: boolean;
  readonly bugReportsReady: boolean;
  readonly bugReportsCount: number;
  readonly pendingReports: number;
  readonly remoteConfigured: boolean;
  readonly browserAttached: boolean;
}

export interface CrashReportRecord {
  readonly id: string;
  readonly source: string;
  readonly appVersion: string;
  readonly os: string;
  readonly arch: string;
  readonly timestamp: string;
  readonly message: string;
  readonly location: string;
  readonly stack: string;
  readonly sent: boolean;
  readonly sentAt?: string | null;
  readonly lastSendError?: string | null;
}

export interface UpdaterStatus {
  readonly ok: boolean;
  readonly supported: boolean;
  readonly currentVersion: string;
  readonly configured: boolean;
  readonly pubkeyConfigured: boolean;
  readonly pubkeyValid?: boolean;
  readonly keyId?: string | null;
  readonly fromTauriConf?: boolean;
  readonly endpoints: readonly string[];
}

export interface UpdaterCheckResult {
  readonly ok: boolean;
  readonly configured: boolean;
  readonly available: boolean;
  readonly currentVersion: string;
  readonly version?: string;
  readonly date?: string | null;
  readonly body?: string;
  readonly message?: string;
  readonly endpoints?: readonly string[];
}

export interface UpdaterProgressEvent {
  readonly phase: "downloading" | "installing" | "ready";
  readonly downloaded?: number;
  readonly total?: number;
  readonly percent?: number;
  readonly version?: string;
}

function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

let lastUpdateCheck: UpdaterCheckResult | null = null;

export function getCachedUpdateCheck(): UpdaterCheckResult | null {
  return lastUpdateCheck;
}

export function broadcastUpdateResult(result: UpdaterCheckResult): void {
  lastUpdateCheck = result;
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent<UpdaterCheckResult>("zeto:update-result", { detail: result }));
  }
}

export const systemApi = {
  crashReports: {
    list: () =>
      apiFetch<{
        readonly ok: boolean;
        readonly config: CrashReportConfig;
        readonly folderName?: string;
        readonly folderReady?: boolean;
        readonly reports: readonly CrashReportRecord[];
        readonly pendingCount: number;
        readonly remoteConfigured?: boolean;
        readonly appVersion: string;
      }>("/api/crash-reports", { timeoutMs: 10_000 }),
    submitBug: (payload: { readonly title: string; readonly description: string }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly delivered?: boolean;
        readonly remoteConfigured?: boolean;
        readonly sendError?: string | null;
        readonly report: CrashReportRecord;
        readonly reports: readonly CrashReportRecord[];
      }>("/api/crash-reports/bug", {
        method: "POST",
        body: payload,
        timeoutMs: 15_000,
      }),
    openFolder: () =>
      apiFetch<{ readonly ok: boolean; readonly folderName?: string }>(
        "/api/crash-reports/open-folder",
        { method: "POST", body: {}, timeoutMs: 10_000 },
      ),
    diagnostics: () =>
      apiFetch<DiagnosticsSnapshot>("/api/diagnostics", { timeoutMs: 10_000 }),
    record: (payload: {
      readonly source: string;
      readonly message: string;
      readonly location?: string;
      readonly stack?: string;
    }) =>
      apiFetch<{
        readonly ok: boolean;
        readonly recorded: boolean;
        readonly report?: CrashReportRecord | null;
      }>("/api/crash-reports", {
        method: "POST",
        body: payload,
        timeoutMs: 8_000,
      }),
    updateConfig: (patch: Partial<CrashReportConfig>) =>
      apiFetch<{
        readonly ok: boolean;
        readonly config: CrashReportConfig;
      }>("/api/crash-reports/config", {
        method: "PUT",
        body: patch,
        timeoutMs: 10_000,
      }),
    send: (id?: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly sent: number;
        readonly failed: number;
        readonly error?: string;
        readonly errors: readonly string[];
        readonly reports: readonly CrashReportRecord[];
      }>("/api/crash-reports/send", {
        method: "POST",
        body: id ? { id } : {},
        timeoutMs: 30_000,
      }),
    sendTest: () =>
      apiFetch<{
        readonly ok: boolean;
        readonly sent?: number;
        readonly failed?: number;
        readonly savedOnly?: boolean;
        readonly message?: string;
        readonly error?: string;
        readonly reports: readonly CrashReportRecord[];
      }>("/api/crash-reports/test", {
        method: "POST",
        body: {},
        timeoutMs: 20_000,
      }),
    clear: () =>
      apiFetch<{
        readonly ok: boolean;
        readonly removed: number;
        readonly reports: readonly CrashReportRecord[];
      }>("/api/crash-reports", {
        method: "DELETE",
        timeoutMs: 10_000,
      }),
  },
  updater: {
    getStatus: async (): Promise<UpdaterStatus> => {
      if (!isTauri()) {
        return {
          ok: true,
          supported: false,
          currentVersion: APP_VERSION,
          configured: false,
          pubkeyConfigured: false,
          endpoints: [],
        };
      }
      return invoke<UpdaterStatus>("updater_get_status");
    },
    check: async (): Promise<UpdaterCheckResult> => {
      if (!isTauri()) {
        const res: UpdaterCheckResult = {
          ok: true,
          configured: false,
          available: false,
          currentVersion: APP_VERSION,
          message: "Updates are managed in the Zeto desktop app.",
        };
        broadcastUpdateResult(res);
        return res;
      }
      const res = await invoke<UpdaterCheckResult>("updater_check");
      broadcastUpdateResult(res);
      return res;
    },
    downloadAndInstall: async (
      onProgress?: (ev: UpdaterProgressEvent) => void,
    ): Promise<{ readonly ok: boolean; readonly installed: boolean; readonly version?: string; readonly message?: string }> => {
      if (!isTauri()) {
        throw new Error("Auto-updates are only available in the Zeto desktop app.");
      }
      let unlisten: (() => void) | null = null;
      if (onProgress) {
        unlisten = await listen<UpdaterProgressEvent>("zeto:updater-progress", (event) => {
          onProgress(event.payload);
        });
      }
      try {
        return await invoke("updater_download_and_install");
      } finally {
        unlisten?.();
      }
    },
    restart: async (): Promise<void> => {
      if (!isTauri()) return;
      await invoke("updater_restart");
    },
  },
};
