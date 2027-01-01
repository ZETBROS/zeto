import { useState, type FormEvent } from "react";
import { FolderOpen, Check, X } from "lucide-react";
import { pickFolderFromSystem } from "./center/helpers";

export function DefaultFolderSetupModal({
  onSave,
  onSkip,
}: {
  readonly onSave: (folder: string) => void;
  readonly onSkip: () => void;
}) {
  const [folder, setFolder] = useState("");
  const [err, setErr] = useState<string | null>(null);

  function handleBrowse() {
    setErr(null);
    void pickFolderFromSystem(
      (picked) => setFolder(picked),
      () => setErr("Folder picker unavailable here — paste a folder path manually."),
    );
  }

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    const clean = folder.trim();
    if (!clean) {
      setErr("Choose a folder first, or select Skip to use your system home directory.");
      return;
    }
    onSave(clean);
  }

  return (
    <div
      className="zbModalBackdrop zbModalBackdrop--blur"
      role="dialog"
      aria-modal="true"
      aria-labelledby="zb-default-folder-title"
    >
      <div
        style={{
          maxWidth: 480,
          width: "calc(100vw - 32px)",
          background: "var(--bg-surface)",
          border: "1px solid var(--border-strong)",
          borderRadius: 16,
          boxShadow: "var(--shadow-float)",
          padding: "20px 22px",
          display: "flex",
          flexDirection: "column",
          gap: 12,
        }}
      >
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 12,
          }}
        >
          <div style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
            <FolderOpen size={16} style={{ color: "var(--accent)" }} />
            <h2 id="zb-default-folder-title" className="zbCardTitle" style={{ margin: 0, fontSize: 15 }}>
              Choose Default Chat Folder
            </h2>
          </div>
          <button
            type="button"
            className="zbMiniIconBtn"
            aria-label="Skip folder setup"
            onClick={onSkip}
          >
            <X size={14} />
          </button>
        </div>

        <form onSubmit={handleSubmit} style={{ display: "flex", flexDirection: "column", gap: 12, paddingTop: 6 }}>
          <p className="zbMuted" style={{ fontSize: 13, margin: 0, lineHeight: 1.45 }}>
            Every new standalone chat starts in this folder. You can change it anytime in Settings.
          </p>

          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <input
              type="text"
              className="zbInput"
              style={{ flex: 1, fontFamily: "var(--font-mono)", fontSize: 12.5 }}
              value={folder}
              onChange={(e) => {
                setFolder(e.target.value);
                if (err) setErr(null);
              }}
              placeholder="Select or enter a folder path…"
              autoFocus
            />
            <button type="button" className="zbBtn" onClick={handleBrowse}>
              <FolderOpen size={14} />
              <span>Browse</span>
            </button>
          </div>

          {err ? (
            <div style={{ fontSize: 12, color: "var(--err, #ef4444)" }}>{err}</div>
          ) : null}

          <div style={{ display: "flex", justifyContent: "flex-end", gap: 8, marginTop: 4 }}>
            <button type="button" className="zbBtn" onClick={onSkip}>
              Use system home
            </button>
            <button type="submit" className="zbBtn zbBtn--primary">
              <Check size={14} />
              <span>Save &amp; Continue</span>
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
