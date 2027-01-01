import { useEffect, useRef, useState } from "react";
import { FileText, Folder, Lock, Plus, X } from "lucide-react";
import type { GroupieProject } from "../types";

export const MAX_GROUPIE_SOURCE_BYTES = 16 * 1024 * 1024;

export function readFileAsBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const result = typeof reader.result === "string" ? reader.result : "";
      const comma = result.indexOf(",");
      resolve(comma >= 0 ? result.slice(comma + 1) : result);
    };
    reader.onerror = () => reject(new Error(`Failed to read ${file.name}.`));
    reader.readAsDataURL(file);
  });
}

export function EditGroupieModal({
  groupie,
  onClose,
  onUpdateGroupie,
  onAddSourceFile,
  onDeleteSourceFile,
  onDeleteGroupie,
}: {
  readonly groupie: GroupieProject;
  readonly onClose: () => void;
  readonly onUpdateGroupie: (
    groupieId: string,
    patch: Partial<Pick<GroupieProject, "name" | "agentInstructions">>,
  ) => void;
  readonly onAddSourceFile: (
    groupieId: string,
    name: string,
    path: string,
    snippet: string,
    contentBase64?: string,
    sizeBytes?: number,
  ) => Promise<void> | void;
  readonly onDeleteSourceFile: (groupieId: string, fileId: string) => void;
  readonly onDeleteGroupie: (groupieId: string) => void;
}) {
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [uploadErr, setUploadErr] = useState<string | null>(null);

  useEffect(() => {
    function handleKey(e: KeyboardEvent) {
      if (e.key === "Escape") onClose();
    }
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, [onClose]);

  async function handlePickFiles(fileList: FileList | null) {
    if (!fileList || fileList.length === 0) return;
    setUploadErr(null);
    const files = Array.from(fileList);
    for (const f of files) {
      if (f.size > MAX_GROUPIE_SOURCE_BYTES) {
        setUploadErr(`"${f.name}" exceeds the 16 MB upload limit.`);
        continue;
      }
      let snippet = "";
      try {
        if (f.size <= 128 * 1024) {
          snippet = (await f.text()).slice(0, 600);
        }
      } catch {
        // binary or unreadable file — keep empty snippet
      }
      try {
        const contentBase64 = await readFileAsBase64(f);
        const normalizedRoot = groupie.workspacePath.replace(/[\\/]+$/, "");
        const path = `${normalizedRoot}\\groupie-sources\\${f.name}`;
        await onAddSourceFile(groupie.id, f.name, path, snippet, contentBase64, f.size);
      } catch (err) {
        setUploadErr(err instanceof Error ? err.message : `Failed to upload "${f.name}".`);
      }
    }
    if (fileInputRef.current) fileInputRef.current.value = "";
  }

  return (
    <div
      className="zbModalBackdrop zbModalBackdrop--blur"
      role="dialog"
      aria-modal="true"
      aria-label="Groupie settings"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="zbEditGroupieModal">
        <header className="zbEditGroupieHeader">
          <h2 className="zbEditGroupieTitle">Groupie settings</h2>
          <button
            type="button"
            className="zbRowActionBtn"
            style={{ width: 30, height: 30 }}
            aria-label="Close Groupie settings"
            onClick={onClose}
          >
            <X size={16} />
          </button>
        </header>

        <div className="zbEditGroupieBody">
          {/* 1. Groupie name */}
          <div className="zbEditGroupieSection">
            <label className="zbEditGroupieLabel" htmlFor="edit-groupie-modal-name">
              Groupie name
            </label>
            <div className="zbFolderInputBox">
              <span className="zbFolderInputPrefix" aria-hidden="true">
                <Folder size={16} />
              </span>
              <input
                id="edit-groupie-modal-name"
                type="text"
                className="zbFolderInputField"
                value={groupie.name}
                placeholder="Groupie name"
                onChange={(e) => onUpdateGroupie(groupie.id, { name: e.target.value })}
              />
            </div>
          </div>

          {/* 2. Instructions */}
          <div className="zbEditGroupieSection">
            <label className="zbEditGroupieLabel" htmlFor="edit-groupie-modal-instructions">
              Instructions
            </label>
            <p className="zbEditGroupieSub">
              Set context and customize how ZetBros responds in this Groupie.
            </p>
            <textarea
              id="edit-groupie-modal-instructions"
              className="zbEditGroupieTextarea"
              value={groupie.agentInstructions}
              placeholder='e.g. "Follow strict TypeScript rules. Keep responses concise and always verify changes with tests."'
              onChange={(e) =>
                onUpdateGroupie(groupie.id, { agentInstructions: e.target.value })
              }
            />
          </div>

          {/* 3. Memory (Read-only — cannot be changed) */}
          <div className="zbEditGroupieSection">
            <span className="zbEditGroupieLabel">Memory</span>
            <div
              className="zbLockedMemoryPill"
              aria-label={`Memory: ${groupie.memoryType === "default" ? "Default" : "Individual"} (locked)`}
            >
              <span>{groupie.memoryType === "default" ? "Default" : "Individual"}</span>
              <span className="zbLockedMemoryBadge">
                <Lock size={12} />
                <span>Cannot be changed</span>
              </span>
            </div>
            <p className="zbEditGroupieSub">
              {groupie.memoryType === "default"
                ? "Shares Profile & Preference with workspace memory; Episodic always starts fresh and stays inside this Groupie."
                : "Starts empty and keeps its own isolated 3-tier memory (Profile, Preference, Episodic) shared only across chats inside this Groupie."}
            </p>
          </div>

          {/* 4. Source files (Add or Remove) */}
          <div className="zbEditGroupieSection">
            <div className="zbEditGroupieRowHead">
              <span className="zbEditGroupieLabel">Source files</span>
              <input
                ref={fileInputRef}
                type="file"
                multiple
                style={{ display: "none" }}
                onChange={(e) => {
                  void handlePickFiles(e.target.files);
                  e.target.value = "";
                }}
              />
              <button
                type="button"
                className="zbBtn"
                style={{ padding: "5px 10px", fontSize: 12 }}
                onClick={() => fileInputRef.current?.click()}
              >
                <Plus size={13} />
                <span>Add files</span>
              </button>
            </div>

            <div className="zbSourceFilesBox">
              {uploadErr ? (
                <div style={{ color: "var(--err)", fontSize: 12, padding: "6px 10px" }} role="alert">
                  {uploadErr}
                </div>
              ) : null}
              {groupie.sourceFiles.length === 0 ? (
                <div className="zbSourceFilesEmpty">
                  No source files attached yet. Click <strong>Add files</strong> to attach files to this Groupie.
                </div>
              ) : (
                groupie.sourceFiles.map((file) => (
                  <div key={file.id} className="zbSourceFileRow">
                    <FileText size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
                    <div className="zbSourceFileMeta">
                      <span className="zbSourceFileName">{file.name}</span>
                    </div>
                    <button
                      type="button"
                      className="zbRowActionBtn zbRowActionBtn--danger"
                      title={`Remove ${file.name}`}
                      aria-label={`Remove ${file.name}`}
                      onClick={() => onDeleteSourceFile(groupie.id, file.id)}
                    >
                      <X size={14} />
                    </button>
                  </div>
                ))
              )}
            </div>
          </div>

          {/* 5. Centered Delete Button */}
          <div className="zbEditGroupieFooterCenter">
            <button
              type="button"
              className="zbDeleteGroupieBtn"
              onClick={() => onDeleteGroupie(groupie.id)}
            >
              Delete Groupie
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
