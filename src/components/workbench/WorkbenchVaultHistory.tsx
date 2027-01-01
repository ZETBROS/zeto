import { useCallback, useEffect, useRef, useState } from "react";
import { History, Loader2, Plus, RotateCcw } from "lucide-react";
import { api } from "../../lib/api";
import type { VaultCheckpointItem, VaultStats } from "../../types";

function fmtBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / (1024 * 1024)).toFixed(2)} MB`;
}

export function WorkbenchVaultHistory({
  workspacePath,
  vaultStats,
  onRestored,
}: {
  readonly workspacePath: string;
  readonly vaultStats?: VaultStats;
  readonly onRestored: () => void;
}) {
  const [items, setItems] = useState<readonly VaultCheckpointItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [confirmId, setConfirmId] = useState<string | null>(null);
  const [confirmInfo, setConfirmInfo] = useState<string>("");
  const [creating, setCreating] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const reqSeqRef = useRef(0);

  const load = useCallback(async () => {
    if (!workspacePath) {
      setItems([]);
      setErr(null);
      return;
    }
    const seq = ++reqSeqRef.current;
    setLoading(true);
    setErr(null);
    try {
      const res = await api.vault.listCheckpoints(workspacePath);
      if (seq !== reqSeqRef.current) return;
      setItems(Array.isArray(res.checkpoints) ? res.checkpoints : []);
    } catch (e) {
      if (seq !== reqSeqRef.current) return;
      setItems([]);
      setErr(e instanceof Error ? e.message : "Failed to load checkpoints.");
    } finally {
      if (seq === reqSeqRef.current) setLoading(false);
    }
  }, [workspacePath]);

  useEffect(() => {
    void load();
    return () => {
      reqSeqRef.current += 1;
    };
  }, [load, vaultStats?.latestCheckpointId, vaultStats?.checkpoints]);

  async function handleSaveSnapshot() {
    if (!workspacePath) return;
    const seq = reqSeqRef.current;
    setCreating(true);
    setErr(null);
    try {
      await api.vault.createCheckpoint(workspacePath, "Manual snapshot");
      if (seq !== reqSeqRef.current) return;
      await load();
      onRestored();
    } catch (e) {
      if (seq === reqSeqRef.current) setErr(e instanceof Error ? e.message : "Failed to save snapshot.");
    } finally {
      if (seq === reqSeqRef.current) setCreating(false);
    }
  }

  async function handleRequestRestore(ck: VaultCheckpointItem) {
    if (!workspacePath) return;
    if (confirmId === ck.id) {
      const seq = reqSeqRef.current;
      setBusyId(ck.id);
      setErr(null);
      try {
        await api.vault.restoreCheckpoint(workspacePath, ck.id, false);
        if (seq !== reqSeqRef.current) return;
        setConfirmId(null);
        setConfirmInfo("");
        await load();
        onRestored();
      } catch (e) {
        if (seq === reqSeqRef.current) setErr(e instanceof Error ? e.message : "Restore failed.");
      } finally {
        if (seq === reqSeqRef.current) setBusyId(null);
      }
      return;
    }
    setBusyId(ck.id);
    setErr(null);
    try {
      const preview = await api.vault.restoreCheckpoint(workspacePath, ck.id, true);
      setConfirmId(ck.id);
      setConfirmInfo(
        `Restore ${preview.restoreCount ?? 0} file(s), delete ${preview.deleteCount ?? 0} added file(s)?`,
      );
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Preview failed.");
    } finally {
      setBusyId(null);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 6, flex: 1, minHeight: 0, overflow: "hidden" }}>
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6, padding: "0 2px" }}>
        <span className="zbMuted" style={{ fontSize: 10.5 }}>
          {vaultStats
            ? `${vaultStats.uniqueBlobs} blobs · ${fmtBytes(vaultStats.storedBytes)}${vaultStats.dedupSavedPct > 0 ? ` (${vaultStats.dedupSavedPct}% saved)` : ""}`
            : "Shadow Vault"}
        </span>
        <button
          type="button"
          className="zbBtn"
          style={{ padding: "2px 7px", fontSize: 10.5, gap: 4 }}
          disabled={creating}
          onClick={() => void handleSaveSnapshot()}
          title="Save a manual workspace checkpoint"
        >
          {creating ? <Loader2 size={10} className="zbSpinIcon" /> : <Plus size={10} />}
          <span>Snapshot</span>
        </button>
      </div>

      {err ? (
        <div style={{ fontSize: 11, color: "var(--err, #ef4444)", padding: "2px 4px" }}>{err}</div>
      ) : null}

      <div className="zbTreeList" style={{ gap: 6 }}>
        {loading && items.length === 0 ? (
          <div className="zbMuted" style={{ fontSize: 11.5, padding: "12px 6px", textAlign: "center" }}>
            Loading checkpoints…
          </div>
        ) : items.length === 0 ? (
          <div className="zbMuted" style={{ fontSize: 11.5, padding: "12px 6px", textAlign: "center", lineHeight: 1.45 }}>
            <History size={15} style={{ display: "block", margin: "0 auto 6px", opacity: 0.7 }} />
            Checkpoints save automatically after turns and shell commands.
          </div>
        ) : (
          items.map((ck) => (
            <div key={ck.id} className="zbVaultCkptCard">
              <div className="zbVaultCkptTop">
                <span className="zbVaultCkptLabel">{ck.label}</span>
                <span className="zbVaultCkptTag">{ck.trigger}</span>
              </div>
              {confirmId === ck.id ? (
                <div style={{ display: "flex", flexDirection: "column", gap: 4, fontSize: 10.5, color: "var(--ink-secondary)" }}>
                  <span>{confirmInfo} (safety backup saved first)</span>
                  <div style={{ display: "flex", gap: 5 }}>
                    <button
                      type="button"
                      className="zbBtn zbBtn--primary"
                      style={{ padding: "1px 7px", fontSize: 10.5 }}
                      disabled={busyId === ck.id}
                      onClick={() => void handleRequestRestore(ck)}
                    >
                      {busyId === ck.id ? "Restoring…" : "Confirm"}
                    </button>
                    <button
                      type="button"
                      className="zbBtn"
                      style={{ padding: "1px 7px", fontSize: 10.5 }}
                      onClick={() => { setConfirmId(null); setConfirmInfo(""); }}
                    >
                      Cancel
                    </button>
                  </div>
                </div>
              ) : (
                <div className="zbVaultCkptMeta">
                  <span>
                    {ck.createdAt}
                    {ck.filesChanged > 0 ? ` · ${ck.filesChanged}f` : ""}
                    {ck.added > 0 || ck.removed > 0 ? ` (+${ck.added} -${ck.removed})` : ""}
                  </span>
                  <button
                    type="button"
                    className="zbBtn"
                    style={{ padding: "1px 6px", fontSize: 10.5, gap: 3 }}
                    disabled={busyId === ck.id}
                    onClick={() => void handleRequestRestore(ck)}
                    title="Preview and restore workspace to this checkpoint"
                  >
                    {busyId === ck.id ? <Loader2 size={10} className="zbSpinIcon" /> : <RotateCcw size={10} />}
                    <span>Restore</span>
                  </button>
                </div>
              )}
            </div>
          ))
        )}
      </div>
    </div>
  );
}
