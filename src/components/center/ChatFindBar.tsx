import type { RefObject } from "react";
import { ChevronDown, ChevronUp, Search, X } from "lucide-react";

export function ChatFindBar({
  isAssistant,
  inputRef,
  query,
  matchCount,
  index,
  onChangeQuery,
  onJump,
  onClose,
}: {
  readonly isAssistant: boolean;
  readonly inputRef: RefObject<HTMLInputElement | null>;
  readonly query: string;
  readonly matchCount: number;
  readonly index: number;
  readonly onChangeQuery: (value: string) => void;
  readonly onJump: (delta: 1 | -1) => void;
  readonly onClose: () => void;
}) {
  return (
    <div
      className={`zbChatFindBar${isAssistant ? " zbChatFindBar--assistant" : ""}`}
      role="search"
      aria-label="Find in chat"
      data-find-ignore="true"
    >
      <Search size={13.5} className="zbChatFindIcon" aria-hidden="true" />
      <input
        ref={inputRef}
        type="text"
        className="zbChatFindInput"
        placeholder="Find in chat…"
        aria-label="Find in chat"
        value={query}
        onChange={(e) => onChangeQuery(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            onJump(e.shiftKey ? -1 : 1);
          } else if (e.key === "Escape") {
            e.preventDefault();
            onClose();
          }
        }}
      />
      {query.trim() ? (
        <span
          className={`zbChatFindCount${matchCount === 0 ? " zbChatFindCount--empty" : ""}`}
          aria-live="polite"
        >
          {matchCount === 0 ? "0 / 0" : `${index + 1} / ${matchCount}`}
        </span>
      ) : null}
      <button
        type="button"
        className="zbChatFindBtn"
        title="Previous match (Shift+Enter)"
        aria-label="Previous match"
        disabled={matchCount === 0}
        onClick={() => onJump(-1)}
      >
        <ChevronUp size={14} />
      </button>
      <button
        type="button"
        className="zbChatFindBtn"
        title="Next match (Enter)"
        aria-label="Next match"
        disabled={matchCount === 0}
        onClick={() => onJump(1)}
      >
        <ChevronDown size={14} />
      </button>
      <button
        type="button"
        className="zbChatFindBtn"
        title="Close (Esc)"
        aria-label="Close find bar"
        onClick={onClose}
      >
        <X size={13.5} />
      </button>
    </div>
  );
}
