import { apiFetch } from "./apiClient";
import type { DiffFile, VaultCheckpointItem, VaultStats } from "../../types";

export const vaultApi = {
  vault: {
    listCheckpoints: (workspacePath: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly engine: string;
        readonly workspacePath: string;
        readonly checkpoints: readonly VaultCheckpointItem[];
      }>(`/api/vault/checkpoints?workspacePath=${encodeURIComponent(workspacePath)}`, {
        timeoutMs: 12_000,
      }),
    createCheckpoint: (workspacePath: string, label: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly checkpoint: VaultCheckpointItem;
      }>("/api/vault/checkpoints", {
        method: "POST",
        body: { workspacePath, label },
        timeoutMs: 25_000,
      }),
    diffCheckpoint: (workspacePath: string, checkpointId: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly checkpointId: string;
        readonly label: string;
        readonly files: readonly DiffFile[];
        readonly totals: { readonly files: number; readonly added: number; readonly removed: number };
      }>(
        `/api/vault/diff?workspacePath=${encodeURIComponent(workspacePath)}&checkpointId=${encodeURIComponent(checkpointId)}`,
        { timeoutMs: 20_000 },
      ),
    restoreCheckpoint: (workspacePath: string, checkpointId: string, dryRun = false) =>
      apiFetch<{
        readonly ok: boolean;
        readonly checkpointId: string;
        readonly label: string;
        readonly restoredCount?: number;
        readonly deletedCount?: number;
        readonly restoreCount?: number;
        readonly deleteCount?: number;
      }>("/api/vault/restore", {
        method: "POST",
        body: { workspacePath, checkpointId, dryRun },
        timeoutMs: 30_000,
      }),
    restoreFile: (workspacePath: string, filePath: string, checkpointId?: string) =>
      apiFetch<{
        readonly ok: boolean;
        readonly path: string;
        readonly action: string;
      }>("/api/vault/restore-file", {
        method: "POST",
        body: { workspacePath, filePath, ...(checkpointId ? { checkpointId } : {}) },
        timeoutMs: 20_000,
      }),
    stats: (workspacePath: string) =>
      apiFetch<VaultStats>(
        `/api/vault/stats?workspacePath=${encodeURIComponent(workspacePath)}`,
        { timeoutMs: 10_000 },
      ),
  },
};
