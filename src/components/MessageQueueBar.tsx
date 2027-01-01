import { useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  Check,
  CornerDownRight,
  GripVertical,
  MessageSquare,
  Paperclip,
  Pencil,
  Trash2,
  X,
} from "lucide-react";
import type { QueuedMessageItem } from "../types";

export function MessageQueueBar({
  items,
  onSteer,
  onBtw,
  onEdit,
  onDelete,
  onReorder,
}: {
  readonly items: readonly QueuedMessageItem[];
  readonly onSteer: (itemId: string) => void;
  readonly onBtw?: (itemId: string) => void;
  readonly onEdit: (itemId: string, nextText: string) => void;
  readonly onDelete: (itemId: string) => void;
  readonly onReorder: (fromIndex: number, toIndex: number) => void;
}) {
  const [editingId, setEditingId] = useState<string | null>(null);
  const [draftText, setDraftText] = useState("");
  const [dragIndex, setDragIndex] = useState<number | null>(null);
  const [dropTargetIndex, setDropTargetIndex] = useState<number | null>(null);

  if (items.length === 0) return null;

  function beginEdit(item: QueuedMessageItem) {
    setEditingId(item.id);
    setDraftText(item.text);
  }

  function commitEdit(itemId: string) {
    const trimmed = draftText.trim();
    if (trimmed) {
      onEdit(itemId, trimmed);
    }
    setEditingId(null);
  }

  return (
    <div className="zbQueueTray" role="region" aria-label="Queued messages">
      <div className="zbQueueList">
        {items.map((item, idx) => {
          const isEditing = editingId === item.id;
          const isDragging = dragIndex === idx;
          const isDropTarget = dropTargetIndex === idx && dragIndex !== null && dragIndex !== idx;

          return (
            <div
              key={item.id}
              className={`zbQueueItem${isDragging ? " zbQueueItem--dragging" : ""}${isDropTarget ? " zbQueueItem--dropTarget" : ""}`}
              draggable={items.length > 1 && !isEditing}
              onDragStart={(e) => {
                if (items.length <= 1 || isEditing) return;
                setDragIndex(idx);
                e.dataTransfer.effectAllowed = "move";
                e.dataTransfer.setData("text/plain", String(idx));
              }}
              onDragOver={(e) => {
                if (dragIndex === null) return;
                e.preventDefault();
                e.dataTransfer.dropEffect = "move";
                if (dropTargetIndex !== idx) setDropTargetIndex(idx);
              }}
              onDragLeave={() => {
                if (dropTargetIndex === idx) setDropTargetIndex(null);
              }}
              onDrop={(e) => {
                e.preventDefault();
                if (dragIndex !== null && dragIndex !== idx) {
                  onReorder(dragIndex, idx);
                }
                setDragIndex(null);
                setDropTargetIndex(null);
              }}
              onDragEnd={() => {
                setDragIndex(null);
                setDropTargetIndex(null);
              }}
            >
              {items.length > 1 ? (
                <span className="zbQueueGrip" title="Drag to reorder" aria-hidden="true">
                  <GripVertical size={12.5} />
                </span>
              ) : null}

              {isEditing ? (
                <div className="zbQueueEditRow">
                  <input
                    type="text"
                    className="zbQueueEditInput"
                    value={draftText}
                    autoFocus
                    aria-label="Edit queued message"
                    onChange={(e) => setDraftText(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        commitEdit(item.id);
                      } else if (e.key === "Escape") {
                        e.preventDefault();
                        setEditingId(null);
                      }
                    }}
                  />
                  <button
                    type="button"
                    className="zbQueueIconBtn"
                    title="Save"
                    aria-label="Save edit"
                    onClick={() => commitEdit(item.id)}
                  >
                    <Check size={13} />
                  </button>
                  <button
                    type="button"
                    className="zbQueueIconBtn"
                    title="Cancel"
                    aria-label="Cancel edit"
                    onClick={() => setEditingId(null)}
                  >
                    <X size={13} />
                  </button>
                </div>
              ) : (
                <>
                  <div className="zbQueueTextWrap">
                    <span className="zbQueueText" title={item.text}>
                      {item.text}
                    </span>
                    {item.attachments.length > 0 ? (
                      <span className="zbQueueAttachCount">
                        <Paperclip size={11} />
                        {item.attachments.length}
                      </span>
                    ) : null}
                  </div>

                  <div className="zbQueueActions">
                    {items.length > 1 ? (
                      <>
                        <button
                          type="button"
                          className="zbQueueIconBtn"
                          title="Move up"
                          aria-label={`Move queued message ${idx + 1} up`}
                          disabled={idx === 0}
                          onClick={() => onReorder(idx, idx - 1)}
                        >
                          <ArrowUp size={12.5} />
                        </button>
                        <button
                          type="button"
                          className="zbQueueIconBtn"
                          title="Move down"
                          aria-label={`Move queued message ${idx + 1} down`}
                          disabled={idx === items.length - 1}
                          onClick={() => onReorder(idx, idx + 1)}
                        >
                          <ArrowDown size={12.5} />
                        </button>
                      </>
                    ) : null}

                    <button
                      type="button"
                      className="zbQueueActionBtn zbQueueActionBtn--steer"
                      title="Steer now"
                      onClick={() => onSteer(item.id)}
                    >
                      <CornerDownRight size={12} />
                      <span>Steer</span>
                    </button>

                    {onBtw ? (
                      <button
                        type="button"
                        className="zbQueueActionBtn zbQueueActionBtn--btw"
                        title="Ask immediately as an ephemeral BTW without interrupting"
                        onClick={() => onBtw(item.id)}
                      >
                        <MessageSquare size={12} />
                        <span>BTW</span>
                      </button>
                    ) : null}

                    <button
                      type="button"
                      className="zbQueueIconBtn"
                      title="Edit"
                      aria-label={`Edit queued message ${idx + 1}`}
                      onClick={() => beginEdit(item)}
                    >
                      <Pencil size={12.5} />
                    </button>

                    <button
                      type="button"
                      className="zbQueueIconBtn zbQueueIconBtn--danger"
                      title="Delete"
                      aria-label={`Delete queued message ${idx + 1}`}
                      onClick={() => onDelete(item.id)}
                    >
                      <Trash2 size={12.5} />
                    </button>
                  </div>
                </>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
