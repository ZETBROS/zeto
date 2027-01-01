import { useEffect } from "react";
import { AlertTriangle, Trash2, X } from "lucide-react";

export interface PendingPermanentDelete {
  readonly title: string;
  readonly targetName: string;
  readonly warning: string;
  readonly confirmLabel?: string;
  readonly onConfirm: () => void | Promise<void>;
}

export function ConfirmDeleteModal({
  pending,
  onCancel,
}: {
  readonly pending: PendingPermanentDelete;
  readonly onCancel: () => void;
}) {
  useEffect(() => {
    function handleKey(e: KeyboardEvent) {
      if (e.key === "Escape") onCancel();
    }
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, [onCancel]);

  return (
    <div
      className="zbModalBackdrop zbModalBackdrop--blur zbModalBackdrop--confirm"
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="zb-confirm-delete-title"
      aria-describedby="zb-confirm-delete-desc"
      onClick={(e) => {
        if (e.target === e.currentTarget) onCancel();
      }}
    >
      <div className="zbConfirmDeleteModal">
        <div className="zbConfirmDeleteHead">
          <span className="zbConfirmDeleteIcon" aria-hidden="true">
            <AlertTriangle size={18} />
          </span>
          <div style={{ flex: "1 1 auto", minWidth: 0 }}>
            <h2 id="zb-confirm-delete-title" className="zbConfirmDeleteTitle">
              {pending.title}
            </h2>
          </div>
          <button
            type="button"
            className="zbRowActionBtn"
            style={{ width: 28, height: 28 }}
            aria-label="Cancel delete"
            onClick={onCancel}
          >
            <X size={15} />
          </button>
        </div>

        <div id="zb-confirm-delete-desc" className="zbConfirmDeleteBody">
          <div className="zbConfirmDeleteTarget">{pending.targetName}</div>
          <p className="zbConfirmDeleteWarning">{pending.warning}</p>
        </div>

        <div className="zbConfirmDeleteActions">
          <button type="button" className="zbBtn" onClick={onCancel}>
            Cancel
          </button>
          <button
            type="button"
            className="zbDeleteGroupieBtn zbDeleteGroupieBtn--solid"
            onClick={() => {
              const fn = pending.onConfirm;
              onCancel();
              void fn();
            }}
          >
            <Trash2 size={14} />
            <span>{pending.confirmLabel ?? "Permanently delete"}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
