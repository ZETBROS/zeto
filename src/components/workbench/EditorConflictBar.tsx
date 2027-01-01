import { AlertTriangle, Loader2, RefreshCw, RotateCw, Save } from "lucide-react";
import { formatUserError } from "../../lib/formatError";
import type { WorkbenchFileDoc } from "./WorkbenchCoreTabs";

export interface EditorConflictInfo {
  readonly message: string;
  readonly diskContent?: string;
  readonly diskVersion?: string;
  readonly deletedOnDisk?: boolean;
}

export function EditorConflictBar({
  conflict,
  readOnly,
  saving,
  onReload,
  onOverwrite,
}: {
  readonly conflict: EditorConflictInfo;
  readonly readOnly: boolean;
  readonly saving?: boolean;
  readonly onReload: () => void;
  readonly onOverwrite: () => void;
}) {
  return (
    <div
      role="alert"
      style={{
        display: "flex",
        alignItems: "center",
        justifyContent: "space-between",
        gap: 10,
        padding: "8px 12px",
        borderBottom: "1px solid color-mix(in srgb, var(--warn) 45%, transparent)",
        background: "var(--warn-soft)",
        color: "var(--ink)",
        fontSize: 12,
        flexWrap: "wrap",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 7, minWidth: 0, flex: 1 }}>
        <AlertTriangle size={14} style={{ color: "var(--warn)", flexShrink: 0 }} />
        <span>{formatUserError(conflict.message)}</span>
      </div>
      <div style={{ display: "inline-flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
        {!conflict.deletedOnDisk ? (
          <button
            type="button"
            className="zbBtn"
            style={{ padding: "3px 9px", fontSize: 11.5 }}
            disabled={saving}
            onClick={onReload}
          >
            <RotateCw size={12} />
            <span>Reload latest</span>
          </button>
        ) : null}
        {!readOnly ? (
          <button
            type="button"
            className="zbBtn zbBtn--danger"
            style={{ padding: "3px 9px", fontSize: 11.5 }}
            disabled={saving}
            onClick={onOverwrite}
          >
            <Save size={12} />
            <span>{conflict.deletedOnDisk ? "Recreate file" : "Overwrite disk"}</span>
          </button>
        ) : null}
      </div>
    </div>
  );
}

export function WorkbenchFileEditor({
  filePath,
  doc,
  readOnly,
  onReload,
  onSave,
  onChange,
}: {
  readonly filePath: string;
  readonly doc: WorkbenchFileDoc | undefined;
  readonly readOnly: boolean;
  readonly onReload: (forceReload: boolean) => void;
  readonly onSave: (force: boolean) => void;
  readonly onChange: (nextVal: string) => void;
}) {
  const isDirty = Boolean(doc && doc.content !== doc.original);
  return (
    <section className="zbFsPane" aria-label={`File ${filePath.split(/[\\/]/).pop() || filePath}`}>
      <div className="zbChangesToolbar">
        <span
          style={{
            fontFamily: "var(--font-mono)",
            fontSize: 11.5,
            color: "var(--ink-secondary)",
            overflow: "hidden",
            textOverflow: "ellipsis",
            whiteSpace: "nowrap",
          }}
          title={filePath}
        >
          {filePath}
        </span>
        <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
          {doc?.notice ? <span className="zbBadge zbBadge--ok">{doc.notice}</span> : null}
          {readOnly ? <span className="zbBadge">Sandbox (read-only)</span> : null}
          <button
            type="button"
            className="zbMiniIconBtn"
            title="Reload from disk"
            disabled={doc?.loading || doc?.saving}
            onClick={() => onReload(false)}
          >
            <RefreshCw size={13} className={doc?.loading ? "zbSpinIcon" : undefined} />
          </button>
          <button
            type="button"
            className="zbBtn zbBtn--primary"
            style={{ padding: "3px 10px", fontSize: 11.5 }}
            disabled={readOnly || !isDirty || doc?.saving}
            onClick={() => onSave(false)}
          >
            <Save size={12} /> {doc?.saving ? "Saving…" : "Save"}
          </button>
        </div>
      </div>
      {doc?.conflict ? (
        <EditorConflictBar
          conflict={doc.conflict}
          readOnly={readOnly}
          saving={doc.saving}
          onReload={() => onReload(true)}
          onOverwrite={() => onSave(true)}
        />
      ) : null}
      {doc?.error && !doc?.conflict?.deletedOnDisk ? (
        <div style={{ padding: "8px 12px" }}>
          <div className="zbInlineNotice zbInlineNotice--err">{formatUserError(doc.error)}</div>
        </div>
      ) : null}
      {doc?.loading ? (
        <div className="zbEmptyCenter">
          <Loader2 size={18} className="zbSpinIcon" />
        </div>
      ) : (
        <textarea
          className="zbCodeEditorArea"
          spellCheck={false}
          readOnly={readOnly}
          value={doc?.content ?? ""}
          onChange={(e) => onChange(e.target.value)}
        />
      )}
    </section>
  );
}
