import { Fragment } from "react";
import { BookOpen, Plug, Puzzle } from "lucide-react";

export type MentionKind = "skill" | "plugin" | "mcp";

export interface MentionEntry {
  readonly kind: MentionKind;
  readonly id: string;
  readonly slug: string;
  readonly label: string;
  readonly description?: string;
}

export interface AtQueryMatch {
  readonly start: number;
  readonly end: number;
  readonly query: string;
}

/**
 * Matches an `@query` token at the start of the text or after whitespace, up to the caret.
 */
export function detectAtQuery(value: string, caretPos?: number | null): AtQueryMatch | null {
  const end = typeof caretPos === "number" && caretPos >= 0 ? caretPos : value.length;
  const before = value.slice(0, end);
  const m = /(^|\s)@([^\s@]*)$/.exec(before);
  if (!m) return null;
  const start = m.index + m[1].length;
  return { start, end, query: m[2] ?? "" };
}

export function filterMentionEntries(
  entries: readonly MentionEntry[],
  query: string,
): MentionEntry[] {
  const q = query.trim().toLowerCase();
  if (!q) return [...entries];
  return entries.filter(
    (e) =>
      e.slug.toLowerCase().includes(q) ||
      e.label.toLowerCase().includes(q) ||
      (e.description ?? "").toLowerCase().includes(q),
  );
}

export function applyMentionSelection(
  value: string,
  match: AtQueryMatch,
  entry: MentionEntry,
): { readonly nextValue: string; readonly nextCaret: number } {
  const inserted = `@${entry.slug} `;
  const prefix = value.slice(0, match.start);
  const suffix = value.slice(match.end);
  const nextValue = `${prefix}${inserted}${suffix}`;
  return { nextValue, nextCaret: prefix.length + inserted.length };
}

const SECTION_LABELS: Readonly<Record<MentionKind, string>> = {
  skill: "Skills",
  plugin: "Plugins",
  mcp: "MCP Servers",
};

function renderMentionIcon(kind: MentionKind) {
  if (kind === "plugin") return <Puzzle size={13.5} style={{ color: "var(--accent)", flexShrink: 0 }} />;
  if (kind === "mcp") return <Plug size={13.5} style={{ color: "var(--accent)", flexShrink: 0 }} />;
  return <BookOpen size={13.5} style={{ color: "var(--accent)", flexShrink: 0 }} />;
}

export function MentionMenu({
  matches,
  activeIndex,
  onSelect,
}: {
  readonly matches: readonly MentionEntry[];
  readonly activeIndex: number;
  readonly onSelect: (entry: MentionEntry) => void;
}) {
  if (matches.length === 0) return null;
  const safeIdx = ((activeIndex % matches.length) + matches.length) % matches.length;

  return (
    <div
      className="zbSlashMenu"
      role="listbox"
      aria-label="Mention skills, plugins, and MCP servers"
      style={{ maxHeight: 268, overflowY: "auto", width: "min(360px, 100%)" }}
    >
      {matches.map((entry, idx) => {
        const showHeader = idx === 0 || matches[idx - 1].kind !== entry.kind;
        const active = idx === safeIdx;
        return (
          <Fragment key={`${entry.kind}-${entry.id}`}>
            {showHeader ? (
              <div className="zbComposerMenuSection">{SECTION_LABELS[entry.kind]}</div>
            ) : null}
            <button
              type="button"
              role="option"
              aria-selected={active}
              className={`zbComposerMenuItem${active ? " zbComposerMenuItem--active" : ""}`}
              onMouseDown={(e) => {
                e.preventDefault();
                onSelect(entry);
              }}
            >
              {renderMentionIcon(entry.kind)}
              <span className="zbComposerMenuText" style={{ minWidth: 0 }}>
                <strong style={{ display: "inline-flex", alignItems: "center", gap: 5, flexWrap: "wrap" }}>
                  <span>{entry.label}</span>
                  <code>@{entry.slug}</code>
                </strong>
                {entry.description ? (
                  <span
                    className="zbMuted"
                    style={{
                      display: "block",
                      fontSize: 11,
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {entry.description}
                  </span>
                ) : null}
              </span>
            </button>
          </Fragment>
        );
      })}
    </div>
  );
}
