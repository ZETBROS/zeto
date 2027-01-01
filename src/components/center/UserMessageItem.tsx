import { Check, Copy, Maximize2, Minimize2, Paperclip, Pencil } from "lucide-react";
import type { ChatMessage } from "../../types";
import { attachmentImgSrc, isImageAttachment } from "./helpers";

export function UserMessageItem({
  msg,
  isEditing,
  editingDraft,
  onChangeDraft,
  onCancelEdit,
  onSubmitEdit,
  onStartEdit,
  isExpanded,
  onToggleExpand,
  isCopied,
  onCopy,
  allowEdit = true,
}: {
  readonly msg: ChatMessage;
  readonly isEditing: boolean;
  readonly editingDraft: string;
  readonly onChangeDraft: (val: string) => void;
  readonly onCancelEdit: () => void;
  readonly onSubmitEdit: (nextText: string) => void;
  readonly onStartEdit: () => void;
  readonly isExpanded: boolean;
  readonly onToggleExpand: () => void;
  readonly isCopied: boolean;
  readonly onCopy: () => void;
  readonly allowEdit?: boolean;
}) {
  return (
    <div className="zbMsgUserWrap">
      {msg.edited && !isEditing ? (
        <span className="zbMsgEditedLabel">Edited</span>
      ) : null}
      <div className={`zbMsgUser${isEditing ? " zbMsgUser--editing" : ""}`}>
        {isEditing ? (
          <div className="zbMsgInlineEditor">
            <textarea
              className="zbMsgInlineTextarea"
              value={editingDraft}
              rows={Math.max(1, editingDraft.split("\n").length)}
              autoFocus
              aria-label="Edit message"
              onChange={(e) => onChangeDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  const next = editingDraft.trim();
                  if (next) {
                    onSubmitEdit(next);
                  }
                  onCancelEdit();
                } else if (e.key === "Escape") {
                  onCancelEdit();
                }
              }}
            />
            <div className="zbMsgInlineEditorActions">
              <button
                type="button"
                className="zbMsgEditCancelBtn"
                onClick={onCancelEdit}
              >
                Cancel
              </button>
              <button
                type="button"
                className="zbMsgEditSendBtn"
                disabled={!editingDraft.trim()}
                onClick={() => {
                  const next = editingDraft.trim();
                  if (next) {
                    onSubmitEdit(next);
                  }
                  onCancelEdit();
                }}
              >
                Send
              </button>
            </div>
          </div>
        ) : (() => {
          const isLongUserMsg =
            msg.text.length > 360 || msg.text.split(/\r?\n/).length > 6;
          return (
            <>
              <div
                className={`zbMsgUserText${isLongUserMsg && !isExpanded ? " zbMsgUserText--collapsed" : ""}`}
              >
                {msg.text}
              </div>
              {isLongUserMsg ? (
                <button
                  type="button"
                  className="zbMsgUserExpandBtn"
                  onClick={onToggleExpand}
                >
                  {isExpanded ? (
                    <>
                      <Minimize2 size={11.5} /> Show less
                    </>
                  ) : (
                    <>
                      <Maximize2 size={11.5} /> Extend
                    </>
                  )}
                </button>
              ) : null}
              {msg.attachments && msg.attachments.length > 0 ? (
                <div style={{ display: "flex", flexWrap: "wrap", gap: 6, marginTop: 7 }}>
                  {msg.attachments.map((file, fIdx) =>
                    isImageAttachment(file) ? (
                      <img
                        key={`${file}-${fIdx}`}
                        src={attachmentImgSrc(file)}
                        alt="Pasted screenshot"
                        className="zbUserMsgImgThumb"
                      />
                    ) : (
                      <span key={`${file}-${fIdx}`} className="zbAttachChip">
                        <Paperclip size={11} /> {file}
                      </span>
                    ),
                  )}
                </div>
              ) : null}
            </>
          );
        })()}
      </div>

      {!isEditing ? (
        <div className="zbMsgMetaRow zbMsgMetaRow--right">
          <div className="zbMsgHoverBar zbMsgHoverBar--right">
            <button
              type="button"
              className={`zbMsgHoverBtn${isCopied ? " zbMsgHoverBtn--ok" : ""}`}
              title="Copy message"
              aria-label="Copy message"
              onClick={onCopy}
            >
              {isCopied ? <Check size={12.5} /> : <Copy size={12.5} />}
              <span>{isCopied ? "Copied" : "Copy"}</span>
            </button>
            {allowEdit ? (
              <button
                type="button"
                className="zbMsgHoverBtn"
                title="Edit message"
                aria-label="Edit message"
                onClick={onStartEdit}
              >
                <Pencil size={12.5} />
                <span>Edit</span>
              </button>
            ) : null}
          </div>
          {msg.timestamp ? <span className="zbMsgTime">{msg.timestamp}</span> : null}
        </div>
      ) : null}
    </div>
  );
}
