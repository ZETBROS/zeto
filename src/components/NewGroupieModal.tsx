import { useRef, useState } from "react";
import { Database, FolderOpen, FolderSearch, User, X } from "lucide-react";
import type { MemoryMode } from "../types";

export function NewGroupieModal({
  defaultWorkspaceDir = "",
  onClose,
  onCreate,
}: {
  readonly defaultWorkspaceDir?: string;
  readonly onClose: () => void;
  readonly onCreate: (name: string, workspacePath: string, memoryType: MemoryMode) => void;
}) {
  const [name, setName] = useState("");
  const [workspacePath, setWorkspacePath] = useState(defaultWorkspaceDir);
  const [memoryType, setMemoryType] = useState<MemoryMode>("default");
  const [browseHint, setBrowseHint] = useState("");
  const folderInputRef = useRef<HTMLInputElement>(null);

  function joinSubfolder(folderName: string): string {
    const base = (workspacePath.trim() || defaultWorkspaceDir.trim()).replace(/[\\/]+$/, "");
    if (!base) return folderName;
    const sep = base.includes("\\") ? "\\" : "/";
    return `${base}${sep}${folderName}`;
  }

  async function handleBrowseExplorer() {
    setBrowseHint("");
    const desktopBridge = (
      window as unknown as {
        zetoDesktop?: { readonly pickFolder?: (defaultPath?: string) => Promise<string | null> };
      }
    ).zetoDesktop;

    if (typeof desktopBridge?.pickFolder === "function") {
      try {
        const picked = await desktopBridge.pickFolder(workspacePath || undefined);
        if (picked) {
          const base = picked.split(/[\\/]/).filter(Boolean).pop() || picked;
          setWorkspacePath(picked);
          if (!name.trim()) setName(base);
          setBrowseHint(`Selected folder "${picked}".`);
          return;
        }
        return;
      } catch {
        // fall through to browser picker
      }
    }

    const picker = (
      window as unknown as {
        showDirectoryPicker?: () => Promise<{ readonly name: string }>;
      }
    ).showDirectoryPicker;

    if (typeof picker === "function") {
      try {
        const handle = await picker();
        if (handle?.name) {
          setWorkspacePath(joinSubfolder(handle.name));
          if (!name.trim()) setName(handle.name);
          setBrowseHint(`Selected folder "${handle.name}".`);
          return;
        }
      } catch (err) {
        if ((err as { name?: string })?.name === "AbortError") return;
      }
    }
    // Fallback to native HTML folder explorer input
    folderInputRef.current?.click();
  }

  function handleSubmit() {
    const cleanName = name.trim();
    if (!cleanName) return;
    const cleanPath =
      workspacePath.trim() ||
      defaultWorkspaceDir.trim() ||
      cleanName.toLowerCase().replace(/[^a-z0-9]+/g, "-");
    onCreate(cleanName, cleanPath, memoryType);
    onClose();
  }

  return (
    <div
      className="zbModalBackdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Create new Groupie"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="zbProjectModal">
        <header className="zbDrawerHeader">
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <FolderOpen size={17} style={{ color: "var(--accent)" }} />
            <h2 className="zbCardTitle" style={{ fontSize: 16 }}>
              New Groupie
            </h2>
          </div>
          <button
            type="button"
            className="zbIconBtn"
            style={{ width: 32, height: 32, padding: 0 }}
            aria-label="Close modal"
            onClick={onClose}
          >
            <X size={15} />
          </button>
        </header>

        <div style={{ padding: "18px 20px 20px", display: "flex", flexDirection: "column", gap: 15 }}>
          {/* 1. Groupie Name */}
          <div className="zbField">
            <label className="zbLabel" htmlFor="new-groupie-name">
              Groupie Name
            </label>
            <input
              id="new-groupie-name"
              className="zbInput"
              autoFocus
              placeholder="e.g., ZetBros Mobile App"
              value={name}
              onChange={(e) => setName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleSubmit();
              }}
            />
          </div>

          {/* 2. Workspace Location (Opens File Explorer) */}
          <div className="zbField">
            <label className="zbLabel" htmlFor="new-groupie-path">
              Workspace Location
            </label>
            <div className="zbPathPickerRow">
              <input
                id="new-groupie-path"
                className="zbInput"
                style={{ fontFamily: "var(--font-mono)", fontSize: 12.5 }}
                placeholder="Choose a folder via File Explorer…"
                value={workspacePath}
                onChange={(e) => setWorkspacePath(e.target.value)}
              />
              <input
                ref={folderInputRef}
                type="file"
                style={{ display: "none" }}
                {...({ webkitdirectory: "", directory: "" } as Record<string, string>)}
                onChange={(e) => {
                  const first = e.target.files?.[0] as
                    | (File & { readonly webkitRelativePath?: string })
                    | undefined;
                  const folderName = first?.webkitRelativePath?.split("/")[0] || first?.name;
                  if (folderName) {
                    setWorkspacePath(joinSubfolder(folderName));
                    if (!name.trim()) setName(folderName);
                    setBrowseHint(`Selected folder "${folderName}".`);
                  }
                  e.target.value = "";
                }}
              />
              <button
                type="button"
                className="zbBtn"
                style={{ flexShrink: 0 }}
                onClick={() => {
                  void handleBrowseExplorer();
                }}
              >
                <FolderSearch size={14} /> Browse…
              </button>
            </div>
            {browseHint ? (
              <span style={{ fontSize: 11.5, color: "var(--ok)" }}>{browseHint}</span>
            ) : (
              <span className="zbMuted" style={{ fontSize: 11.5 }}>
                Click Browse… to open your PC File Explorer and pick the Groupie folder.
              </span>
            )}
          </div>

          {/* 3. Memory Type */}
          <div className="zbField">
            <label className="zbLabel">Groupie Memory Type</label>
            <div className="zbMemTypeGrid" role="radiogroup" aria-label="Groupie memory type">
              <button
                type="button"
                role="radio"
                aria-checked={memoryType === "default"}
                className={`zbMemTypeCard${memoryType === "default" ? " zbMemTypeCard--active" : ""}`}
                onClick={() => setMemoryType("default")}
              >
                <Database size={16} style={{ color: "var(--accent)" }} />
                <strong>Default (Shared)</strong>
                <span>Shares Profile &amp; Preference with workspace memory; Episodic always starts fresh inside this Groupie.</span>
              </button>

              <button
                type="button"
                role="radio"
                aria-checked={memoryType === "individual"}
                className={`zbMemTypeCard${memoryType === "individual" ? " zbMemTypeCard--active" : ""}`}
                onClick={() => setMemoryType("individual")}
              >
                <User size={16} style={{ color: "var(--accent)" }} />
                <strong>Individual Memory</strong>
                <span>Starts empty with its own isolated 3-tier memory (Profile, Preference, Episodic) shared only inside this Groupie.</span>
              </button>
            </div>
          </div>

          <div
            style={{
              display: "flex",
              justifyContent: "flex-end",
              gap: 8,
              borderTop: "1px solid var(--border)",
              paddingTop: 14,
              marginTop: 2,
            }}
          >
            <button type="button" className="zbBtn" onClick={onClose}>
              Cancel
            </button>
            <button
              type="button"
              className="zbBtn zbBtn--primary"
              disabled={!name.trim()}
              onClick={handleSubmit}
            >
              Create Groupie
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
