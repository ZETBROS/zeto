import { useRef, useState } from "react";
import {
  Code2,
  Database,
  FileCode2,
  FileText,
  FolderGit2,
  FolderSearch,
  Pencil,
  Pin,
  Plus,
  ScrollText,
  Trash2,
  Upload,
  User,
} from "lucide-react";
import { MAX_GROUPIE_SOURCE_BYTES, readFileAsBase64 } from "../EditGroupieModal";
import type { ChatItem, GroupieProject, MemoryMode, PrimarySection } from "../../types";
import { pickFolderFromSystem } from "./helpers";
import type { GroupieFormState } from "./hooks/useGroupieFormState";
import type { GroupiePatch, MemoryTier } from "./types";

export function GroupieHubView({
  activeGroupie,
  chats,
  formState,
  onSelectSection,
  onUpdateGroupie,
  onAddGroupieMemory,
  onToggleGroupieMemoryPin,
  onDeleteGroupieMemory,
  onAddGroupieSourceFile,
  onDeleteGroupieSourceFile,
  onCreateChatInGroupie,
}: {
  readonly activeGroupie: GroupieProject;
  readonly chats: readonly ChatItem[];
  readonly formState: GroupieFormState;
  readonly onSelectSection: (next: PrimarySection) => void;
  readonly onUpdateGroupie: (groupieId: string, patch: GroupiePatch) => void;
  readonly onAddGroupieMemory: (
    groupieId: string,
    title: string,
    content: string,
    tier?: MemoryTier,
  ) => void;
  readonly onToggleGroupieMemoryPin: (groupieId: string, memoryId: string) => void;
  readonly onDeleteGroupieMemory: (groupieId: string, memoryId: string) => void;
  readonly onAddGroupieSourceFile: (
    groupieId: string,
    name: string,
    path: string,
    snippet: string,
    contentBase64?: string,
    sizeBytes?: number,
  ) => Promise<void> | void;
  readonly onDeleteGroupieSourceFile: (groupieId: string, fileId: string) => void;
  readonly onCreateChatInGroupie: (groupieId: string) => void;
}) {
  const projectFolderInputRef = useRef<HTMLInputElement>(null);
  const sourceFilesInputRef = useRef<HTMLInputElement>(null);
  const [sourceUploadErr, setSourceUploadErr] = useState<string | null>(null);

  const {
    editingProjectDetails,
    setEditingProjectDetails,
    groupieMemFilter,
    setGroupieMemFilter,
    newMemTier,
    setNewMemTier,
    newMemTitle,
    setNewMemTitle,
    newMemContent,
    setNewMemContent,
    newFileName,
    setNewFileName,
    newFilePath,
    setNewFilePath,
    newFileSnippet,
    setNewFileSnippet,
    activeFileId,
    setActiveFileId,
  } = formState;

  async function handleBrowseProjectFolder(groupieId: string) {
    await pickFolderFromSystem(
      (picked) => onUpdateGroupie(groupieId, { workspacePath: picked }),
      () => projectFolderInputRef.current?.click(),
    );
  }

  async function handlePickSourceFiles(
    groupieId: string,
    workspacePath: string,
    fileList: FileList | null,
  ) {
    if (!fileList || fileList.length === 0) return;
    setSourceUploadErr(null);
    for (const file of Array.from(fileList)) {
      if (file.size > MAX_GROUPIE_SOURCE_BYTES) {
        setSourceUploadErr(`"${file.name}" exceeds the 16 MB upload limit.`);
        continue;
      }
      let snippet = `// Attached source file: ${file.name} (${Math.max(1, Math.round(file.size / 1024))} KB)`;
      try {
        if (file.size <= 64 * 1024) {
          const text = await file.text();
          if (text.trim()) {
            snippet = text.slice(0, 900);
          }
        }
      } catch {
        // Fallback to metadata comment for binary files
      }
      try {
        const contentBase64 = await readFileAsBase64(file);
        const root = workspacePath.replace(/[\\/]+$/, "");
        await onAddGroupieSourceFile(
          groupieId,
          file.name,
          `${root}\\groupie-sources\\${file.name}`,
          snippet,
          contentBase64,
          file.size,
        );
      } catch (err) {
        setSourceUploadErr(
          err instanceof Error ? err.message : `Failed to copy "${file.name}" to Groupie sources.`,
        );
      }
    }
    if (sourceFilesInputRef.current) sourceFilesInputRef.current.value = "";
  }

  const normTier = (t: string | undefined): MemoryTier =>
    t === "user_profile" || t === "episodic" ? t : "preference";
  const tierLabel = (t: MemoryTier) =>
    t === "user_profile" ? "Profile" : t === "episodic" ? "Episodic" : "Preference";
  const counts = {
    all: activeGroupie.sharedMemories.length,
    user_profile: activeGroupie.sharedMemories.filter((m) => normTier(m.tier) === "user_profile")
      .length,
    preference: activeGroupie.sharedMemories.filter((m) => normTier(m.tier) === "preference")
      .length,
    episodic: activeGroupie.sharedMemories.filter((m) => normTier(m.tier) === "episodic").length,
  };
  const visibleMemories =
    groupieMemFilter === "all"
      ? activeGroupie.sharedMemories
      : activeGroupie.sharedMemories.filter((m) => normTier(m.tier) === groupieMemFilter);

  const groupieChats = chats.filter((c) => c.groupieId === activeGroupie.id);

  return (
    <div className="zbMiddleBody">
      <div
        style={{
          width: "100%",
          maxWidth: 880,
          margin: "0 auto",
          display: "flex",
          flexDirection: "column",
          gap: 16,
        }}
      >
        <section className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
          <div className="zbCardHead" style={{ marginBottom: 0 }}>
            <div style={{ minWidth: 0 }}>
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 8,
                  flexWrap: "wrap",
                  marginBottom: 4,
                }}
              >
                <FolderGit2 size={17} style={{ color: "var(--accent)", flexShrink: 0 }} />
                <h2 className="zbCardTitle" style={{ fontSize: 16 }}>
                  {activeGroupie.name}
                </h2>
                <span className="zbBadge zbBadge--accent">
                  <Database size={11} />
                  <span>
                    {activeGroupie.memoryType === "default"
                      ? "Default (Shared Memory)"
                      : "Individual Groupie Memory"}
                  </span>
                </span>
              </div>
              <p className="zbMuted" style={{ margin: "0 0 6px" }}>
                {activeGroupie.description}
              </p>
              <div
                style={{
                  display: "flex",
                  gap: 10,
                  flexWrap: "wrap",
                  alignItems: "center",
                  fontSize: 12,
                }}
              >
                <code>{activeGroupie.workspacePath}</code>
                <span className="zbMuted">Created {activeGroupie.createdAt}</span>
              </div>
            </div>
            <div style={{ display: "flex", gap: 7, flexShrink: 0, flexWrap: "wrap" }}>
              <button
                type="button"
                className={`zbBtn${editingProjectDetails ? " zbIconBtn--active" : ""}`}
                onClick={() => setEditingProjectDetails((prev) => !prev)}
              >
                <Pencil size={13} /> {editingProjectDetails ? "Done Editing" : "Edit Groupie"}
              </button>
              <button
                type="button"
                className="zbBtn zbBtn--primary"
                onClick={() => onCreateChatInGroupie(activeGroupie.id)}
              >
                <Plus size={14} /> New Thread
              </button>
            </div>
          </div>

          {editingProjectDetails ? (
            <div
              style={{
                borderTop: "1px solid var(--border)",
                paddingTop: 14,
                display: "flex",
                flexDirection: "column",
                gap: 12,
              }}
            >
              <div className="zbGrid2">
                <div className="zbField">
                  <label className="zbLabel" htmlFor="edit-groupie-name">
                    Groupie Name
                  </label>
                  <input
                    id="edit-groupie-name"
                    className="zbInput"
                    value={activeGroupie.name}
                    onChange={(e) => onUpdateGroupie(activeGroupie.id, { name: e.target.value })}
                  />
                </div>
                <div className="zbField">
                  <label className="zbLabel" htmlFor="edit-groupie-path">
                    Workspace Location
                  </label>
                  <div className="zbPathPickerRow">
                    <input
                      id="edit-groupie-path"
                      className="zbInput"
                      style={{ fontFamily: "var(--font-mono)", fontSize: 12 }}
                      value={activeGroupie.workspacePath}
                      onChange={(e) =>
                        onUpdateGroupie(activeGroupie.id, { workspacePath: e.target.value })
                      }
                    />
                    <input
                      ref={projectFolderInputRef}
                      type="file"
                      style={{ display: "none" }}
                      {...({ webkitdirectory: "", directory: "" } as Record<string, string>)}
                      onChange={(e) => {
                        const first = e.target.files?.[0] as
                          | (File & { readonly webkitRelativePath?: string })
                          | undefined;
                        const folderName = first?.webkitRelativePath?.split("/")[0] || first?.name;
                        if (folderName) {
                          onUpdateGroupie(activeGroupie.id, {
                            workspacePath: folderName,
                          });
                        }
                        e.target.value = "";
                      }}
                    />
                    <button
                      type="button"
                      className="zbBtn"
                      style={{ flexShrink: 0 }}
                      onClick={() => {
                        void handleBrowseProjectFolder(activeGroupie.id);
                      }}
                    >
                      <FolderSearch size={13} /> Browse…
                    </button>
                  </div>
                </div>
              </div>

              <div className="zbField">
                <label className="zbLabel" htmlFor="edit-groupie-desc">
                  Description
                </label>
                <input
                  id="edit-groupie-desc"
                  className="zbInput"
                  value={activeGroupie.description}
                  onChange={(e) =>
                    onUpdateGroupie(activeGroupie.id, { description: e.target.value })
                  }
                />
              </div>

              <div className="zbField">
                <label className="zbLabel">
                  Groupie Memory Type (applies to all chats in this Groupie)
                </label>
                <div className="zbMemTypeGrid">
                  <button
                    type="button"
                    className={`zbMemTypeCard${activeGroupie.memoryType === "default" ? " zbMemTypeCard--active" : ""}`}
                    onClick={() =>
                      onUpdateGroupie(activeGroupie.id, { memoryType: "default" as MemoryMode })
                    }
                  >
                    <Database size={15} style={{ color: "var(--accent)" }} />
                    <strong>Default (Shared)</strong>
                    <span>
                      Shares Profile &amp; Preference with workspace memory inside this Groupie.
                    </span>
                  </button>
                  <button
                    type="button"
                    className={`zbMemTypeCard${activeGroupie.memoryType === "individual" ? " zbMemTypeCard--active" : ""}`}
                    onClick={() =>
                      onUpdateGroupie(activeGroupie.id, {
                        memoryType: "individual" as MemoryMode,
                      })
                    }
                  >
                    <User size={15} style={{ color: "var(--accent)" }} />
                    <strong>Individual Memory</strong>
                    <span>
                      Starts empty with its own isolated memory shared only inside this Groupie.
                    </span>
                  </button>
                </div>
              </div>
            </div>
          ) : null}
        </section>

        {/* Instructions to Agents */}
        <section className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 9 }}>
          <div className="zbCardHead" style={{ marginBottom: 0 }}>
            <div>
              <h3 className="zbCardTitle">
                <ScrollText
                  size={14}
                  style={{ verticalAlign: "-2px", marginRight: 6, color: "var(--accent)" }}
                />
                Instructions to Agents
              </h3>
              <p className="zbMuted" style={{ margin: "3px 0 0", fontSize: 12 }}>
                Directives injected automatically into every agent running inside{" "}
                <strong>{activeGroupie.name}</strong>.
              </p>
            </div>
            <span className="zbBadge zbBadge--ok">Live Saved</span>
          </div>
          <textarea
            aria-label="Groupie instructions to agents"
            className="zbTextarea"
            style={{ minHeight: 78 }}
            placeholder="Write coding conventions, allowed commands, architecture rules, or QA gates…"
            value={activeGroupie.agentInstructions}
            onChange={(e) =>
              onUpdateGroupie(activeGroupie.id, { agentInstructions: e.target.value })
            }
          />
        </section>

        <div className="zbGrid2">
          {/* Group-Controlled Groupie Memory */}
          <section className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <div className="zbCardHead" style={{ marginBottom: 0, flexWrap: "wrap", gap: 8 }}>
              <div>
                <h3 className="zbCardTitle">
                  <Database
                    size={14}
                    style={{ verticalAlign: "-2px", marginRight: 6, color: "var(--accent)" }}
                  />
                  Groupie Memory ({activeGroupie.sharedMemories.length})
                </h3>
                <p className="zbMuted" style={{ margin: "3px 0 0", fontSize: 12 }}>
                  {activeGroupie.memoryType === "individual"
                    ? "Starts empty and stays isolated. Anything saved here is shared only across chats in this Groupie."
                    : "Profile & Preference are shared with workspace memory inside this Groupie."}
                </p>
              </div>
              <div className="zbMemSwitch" role="group" aria-label="Groupie memory type">
                <button
                  type="button"
                  className={`zbMemSwitchBtn${activeGroupie.memoryType === "default" ? " zbMemSwitchBtn--active" : ""}`}
                  onClick={() => onUpdateGroupie(activeGroupie.id, { memoryType: "default" })}
                >
                  Default (Shared)
                </button>
                <button
                  type="button"
                  className={`zbMemSwitchBtn${activeGroupie.memoryType === "individual" ? " zbMemSwitchBtn--active" : ""}`}
                  onClick={() => onUpdateGroupie(activeGroupie.id, { memoryType: "individual" })}
                >
                  Individual
                </button>
              </div>
            </div>

            <div className="zbGroupieMemTierRow" role="group" aria-label="Filter Groupie memory tier">
              <div className="zbMemSwitch">
                {(
                  [
                    ["all", "All"],
                    ["user_profile", "Profile"],
                    ["preference", "Preference"],
                  ] as const
                ).map(([id, label]) => (
                  <button
                    key={id}
                    type="button"
                    className={`zbMemSwitchBtn${groupieMemFilter === id ? " zbMemSwitchBtn--active" : ""}`}
                    onClick={() => setGroupieMemFilter(id)}
                  >
                    {counts[id] > 0 ? `${label} (${counts[id]})` : label}
                  </button>
                ))}
              </div>
            </div>

            <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
              {visibleMemories.length === 0 ? (
                <p className="zbMuted" style={{ margin: "2px 0", fontSize: 12 }}>
                  {activeGroupie.sharedMemories.length === 0
                    ? activeGroupie.memoryType === "individual"
                      ? "Empty for now — anything saved in this Groupie's chats will be shared only inside this Groupie."
                      : "No Groupie memories saved yet."
                    : `No ${tierLabel(groupieMemFilter === "all" ? "preference" : groupieMemFilter)} memories in this Groupie yet.`}
                </p>
              ) : (
                visibleMemories.map((mem) => {
                  const nt = normTier(mem.tier);
                  return (
                    <div
                      key={mem.id}
                      style={{
                        padding: "9px 11px",
                        borderRadius: 9,
                        background: "var(--bg-surface-2)",
                        border: `1px solid ${mem.pinned ? "var(--border-accent)" : "var(--border)"}`,
                      }}
                    >
                      <div
                        style={{
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "space-between",
                          gap: 8,
                          marginBottom: 3,
                        }}
                      >
                        <div style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
                          <strong style={{ fontSize: 12.5 }}>{mem.title}</strong>
                          <span className="zbGroupieMemBadge">{tierLabel(nt)}</span>
                        </div>
                        <div style={{ display: "flex", gap: 4 }}>
                          <button
                            type="button"
                            className="zbMiniIconBtn"
                            title={mem.pinned ? "Unpin memory" : "Pin memory"}
                            onClick={() => onToggleGroupieMemoryPin(activeGroupie.id, mem.id)}
                            style={{ color: mem.pinned ? "var(--accent)" : undefined }}
                          >
                            <Pin size={12} />
                          </button>
                          <button
                            type="button"
                            className="zbMiniIconBtn"
                            title="Delete memory"
                            onClick={() => onDeleteGroupieMemory(activeGroupie.id, mem.id)}
                          >
                            <Trash2 size={12} />
                          </button>
                        </div>
                      </div>
                      <p className="zbMuted" style={{ margin: 0, fontSize: 12 }}>
                        {mem.content}
                      </p>
                    </div>
                  );
                })
              )}
            </div>

            <div
              style={{
                borderTop: "1px solid var(--border)",
                paddingTop: 10,
                display: "flex",
                flexDirection: "column",
                gap: 7,
              }}
            >
              <div
                className="zbMemSwitch"
                role="radiogroup"
                aria-label="Memory category"
                style={{ alignSelf: "flex-start" }}
              >
                {(
                  [
                    ["user_profile", "Profile"],
                    ["preference", "Preference"],
                  ] as const
                ).map(([id, label]) => (
                  <button
                    key={id}
                    type="button"
                    role="radio"
                    aria-checked={newMemTier === id}
                    className={`zbMemSwitchBtn${newMemTier === id ? " zbMemSwitchBtn--active" : ""}`}
                    onClick={() => setNewMemTier(id)}
                  >
                    {label}
                  </button>
                ))}
              </div>
              <input
                className="zbInput"
                placeholder="Memory title (e.g., Auth invariant, Coding convention)…"
                value={newMemTitle}
                onChange={(e) => setNewMemTitle(e.target.value)}
              />
              <textarea
                className="zbTextarea"
                style={{ minHeight: 54 }}
                placeholder="Fact recorded into this Groupie's memory…"
                value={newMemContent}
                onChange={(e) => setNewMemContent(e.target.value)}
              />
              <button
                type="button"
                className="zbBtn zbBtn--primary"
                style={{ alignSelf: "flex-start" }}
                onClick={() => {
                  if (!newMemTitle.trim() || !newMemContent.trim()) return;
                  onAddGroupieMemory(
                    activeGroupie.id,
                    newMemTitle.trim(),
                    newMemContent.trim(),
                    newMemTier,
                  );
                  setNewMemTitle("");
                  setNewMemContent("");
                }}
              >
                <Plus size={13} /> Record to Groupie Memory
              </button>
            </div>
          </section>

          {/* Source Files */}
          <section className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <div className="zbCardHead" style={{ marginBottom: 0, flexWrap: "wrap", gap: 8 }}>
              <div>
                <h3 className="zbCardTitle">
                  <Code2
                    size={14}
                    style={{ verticalAlign: "-2px", marginRight: 6, color: "var(--accent)" }}
                  />
                  Source Files ({activeGroupie.sourceFiles.length})
                </h3>
                <p className="zbMuted" style={{ margin: "3px 0 0", fontSize: 12 }}>
                  Add or remove reference files shared across this Groupie.
                </p>
              </div>
              <div>
                <input
                  ref={sourceFilesInputRef}
                  type="file"
                  multiple
                  style={{ display: "none" }}
                  onChange={(e) => {
                    void handlePickSourceFiles(
                      activeGroupie.id,
                      activeGroupie.workspacePath,
                      e.target.files,
                    );
                    e.target.value = "";
                  }}
                />
                <button
                  type="button"
                  className="zbBtn"
                  onClick={() => sourceFilesInputRef.current?.click()}
                >
                  <Upload size={13} /> Browse Files…
                </button>
              </div>
            </div>

            <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
              {activeGroupie.sourceFiles.length === 0 ? (
                <div
                  className="zbMuted"
                  style={{
                    padding: "14px 12px",
                    borderRadius: 9,
                    border: "1px dashed var(--border-strong)",
                    fontSize: 12,
                    textAlign: "center",
                  }}
                >
                  No source files attached yet. Click <strong>Browse Files…</strong> or add one
                  below.
                </div>
              ) : null}
              {activeGroupie.sourceFiles.map((file) => {
                const selected = (activeFileId || activeGroupie.sourceFiles[0]?.id) === file.id;
                return (
                  <div
                    key={file.id}
                    style={{
                      borderRadius: 9,
                      border: `1px solid ${selected ? "var(--border-accent)" : "var(--border)"}`,
                      background: "var(--bg-surface-2)",
                      overflow: "hidden",
                    }}
                  >
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        justifyContent: "space-between",
                        padding: "8px 10px",
                        cursor: "pointer",
                      }}
                      onClick={() => setActiveFileId(file.id)}
                    >
                      <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
                        {file.kind === "doc" ? (
                          <FileText size={13} style={{ color: "var(--accent)", flexShrink: 0 }} />
                        ) : (
                          <FileCode2 size={13} style={{ color: "var(--accent)", flexShrink: 0 }} />
                        )}
                        <div style={{ minWidth: 0 }}>
                          <div style={{ fontWeight: 500, fontSize: 12.5 }}>{file.name}</div>
                          <div
                            style={{
                              fontFamily: "var(--font-mono)",
                              fontSize: 11,
                              color: "var(--ink-muted)",
                              overflow: "hidden",
                              textOverflow: "ellipsis",
                              whiteSpace: "nowrap",
                            }}
                          >
                            {file.path} · {file.sizeLabel}
                          </div>
                        </div>
                      </div>
                      <button
                        type="button"
                        className="zbMiniIconBtn"
                        title="Remove source file"
                        aria-label={`Remove ${file.name}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          onDeleteGroupieSourceFile(activeGroupie.id, file.id);
                        }}
                      >
                        <Trash2 size={12} />
                      </button>
                    </div>
                    {selected ? (
                      <pre
                        className="zbCodeSnippet"
                        style={{ borderRadius: 0, borderWidth: "1px 0 0 0" }}
                      >
                        {file.snippet}
                      </pre>
                    ) : null}
                  </div>
                );
              })}
            </div>

            <div
              style={{
                borderTop: "1px solid var(--border)",
                paddingTop: 10,
                display: "flex",
                flexDirection: "column",
                gap: 7,
              }}
            >
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 7 }}>
                <input
                  className="zbInput"
                  placeholder="File name (e.g., hooks.ts)"
                  value={newFileName}
                  onChange={(e) => setNewFileName(e.target.value)}
                />
                <input
                  className="zbInput"
                  placeholder="Path (optional)"
                  value={newFilePath}
                  onChange={(e) => setNewFilePath(e.target.value)}
                />
              </div>
              <textarea
                className="zbTextarea"
                style={{ minHeight: 50, fontFamily: "var(--font-mono)", fontSize: 12 }}
                placeholder="Optional source snippet or notes…"
                value={newFileSnippet}
                onChange={(e) => setNewFileSnippet(e.target.value)}
              />
              {sourceUploadErr ? (
                <div style={{ color: "var(--err)", fontSize: 12 }} role="alert">
                  {sourceUploadErr}
                </div>
              ) : null}
              <button
                type="button"
                className="zbBtn"
                style={{ alignSelf: "flex-start" }}
                onClick={async () => {
                  if (!newFileName.trim()) return;
                  setSourceUploadErr(null);
                  const root = activeGroupie.workspacePath.replace(/[\\/]+$/, "");
                  const resolvedPath =
                    newFilePath.trim() || `${root}\\groupie-sources\\${newFileName.trim()}`;
                  try {
                    await onAddGroupieSourceFile(
                      activeGroupie.id,
                      newFileName.trim(),
                      resolvedPath,
                      newFileSnippet.trim() || `// Linked source file: ${newFileName.trim()}`,
                    );
                    setNewFileName("");
                    setNewFilePath("");
                    setNewFileSnippet("");
                  } catch (err) {
                    setSourceUploadErr(
                      err instanceof Error ? err.message : "Could not add source file.",
                    );
                  }
                }}
              >
                <Plus size={13} /> Add Source File
              </button>
            </div>
          </section>
        </div>

        {/* Chats Inside This Groupie */}
        <section className="zbCard">
          <h3 className="zbCardTitle" style={{ marginBottom: 10 }}>
            Threads inside {activeGroupie.name}
          </h3>
          <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
            {groupieChats.length === 0 ? (
              <p className="zbMuted" style={{ margin: 0, fontSize: 12 }}>
                No threads yet. Click <strong>New Thread</strong> above to start one.
              </p>
            ) : null}
            {groupieChats.map((c) => (
              <div key={c.id} className="zbWorkerRow">
                <div>
                  <strong style={{ color: "var(--ink)" }}>{c.title}</strong>
                  <div className="zbMuted" style={{ fontSize: 11.5 }}>
                    Created {c.createdAt} · {c.gitBranch} · {c.mode.toUpperCase()}
                  </div>
                </div>
                <button
                  type="button"
                  className="zbBtn"
                  onClick={() => onSelectSection({ kind: "chat", chatId: c.id })}
                >
                  Open Thread
                </button>
              </div>
            ))}
          </div>
        </section>
      </div>
    </div>
  );
}
