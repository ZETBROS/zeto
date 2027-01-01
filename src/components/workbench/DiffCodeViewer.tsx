import { useMemo, useState, type ReactNode } from "react";
import type { DiffFile, DiffLine } from "../../types";
import "../../styles/diff.css";

const KEYWORDS = new Set([
  "async", "await", "break", "case", "catch", "class", "const", "continue",
  "crate", "def", "default", "elif", "else", "enum", "export", "extends",
  "false", "fn", "for", "from", "function", "if", "impl", "import", "in",
  "interface", "let", "loop", "match", "mod", "mut", "new", "null", "None",
  "pub", "readonly", "return", "self", "Some", "Ok", "Err", "static", "struct",
  "super", "switch", "this", "throw", "trait", "true", "try", "type", "typeof",
  "undefined", "use", "var", "where", "while", "yield",
]);

const TOKEN_RE =
  /(\/\/.*$|\/\*.*?\*\/|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`|(?<=^|\s)#(?![0-9A-Fa-f]{3,8}\b|!\[|include\b|define\b|ifdef\b|ifndef\b|endif\b|pragma\b).*$|\b\d+(?:\.\d+)?\b|\b[A-Z][A-Za-z0-9_]*\b|\b[a-z_][A-Za-z0-9_]*(?=\s*\()|\b[a-z_][A-Za-z0-9_]*\b)/gm;

function highlightCodeLine(text: string): ReactNode {
  if (!text) return " ";
  const nodes: ReactNode[] = [];
  let last = 0;
  TOKEN_RE.lastIndex = 0;
  let m: RegExpExecArray | null;
  let idx = 0;
  while ((m = TOKEN_RE.exec(text)) !== null) {
    if (m.index > last) {
      nodes.push(text.slice(last, m.index));
    }
    const tok = m[0];
    let cls = "";
    if (tok.startsWith("//") || tok.startsWith("/*") || (tok.startsWith("#") && !text.trimStart().startsWith("#["))) {
      cls = "zbTokCom";
    } else if (tok.startsWith('"') || tok.startsWith("'") || tok.startsWith("`")) {
      cls = "zbTokStr";
    } else if (/^\d/.test(tok)) {
      cls = "zbTokNum";
    } else if (KEYWORDS.has(tok)) {
      cls = "zbTokKw";
    } else if (/^[A-Z]/.test(tok)) {
      cls = "zbTokType";
    } else {
      const nextCh = text[m.index + tok.length];
      if (nextCh === "(" || (text.slice(m.index + tok.length).trimStart().startsWith("("))) {
        cls = "zbTokFn";
      }
    }
    nodes.push(cls ? <span key={idx++} className={cls}>{tok}</span> : tok);
    last = m.index + tok.length;
    if (tok.length === 0) TOKEN_RE.lastIndex += 1;
  }
  if (last < text.length) nodes.push(text.slice(last));
  return nodes;
}

type DiffChunk =
  | { readonly type: "line"; readonly line: DiffLine; readonly idx: number }
  | { readonly type: "collapsed"; readonly id: string; readonly lines: readonly { readonly line: DiffLine; readonly idx: number }[] };

function groupDiffChunks(lines: readonly DiffLine[], expandedIds: ReadonlySet<string>): DiffChunk[] {
  const ctxPad = 3;
  const minFold = 6;
  const isChanged = lines.map((l) => l.kind === "add" || l.kind === "del" || l.kind === "gap");
  const keep = lines.map(() => false);
  for (let i = 0; i < lines.length; i += 1) {
    if (!isChanged[i]) continue;
    for (let j = Math.max(0, i - ctxPad); j <= Math.min(lines.length - 1, i + ctxPad); j += 1) {
      keep[j] = true;
    }
  }
  // If no lines changed (e.g. context-only), show everything directly.
  if (!isChanged.some(Boolean)) {
    return lines.map((line, idx) => ({ type: "line", line, idx }));
  }
  const chunks: DiffChunk[] = [];
  let i = 0;
  while (i < lines.length) {
    if (keep[i]) {
      chunks.push({ type: "line", line: lines[i], idx: i });
      i += 1;
      continue;
    }
    const start = i;
    while (i < lines.length && !keep[i]) i += 1;
    const runLen = i - start;
    const id = `fold-${start}-${i}`;
    if (runLen < minFold || expandedIds.has(id)) {
      for (let k = start; k < i; k += 1) {
        chunks.push({ type: "line", line: lines[k], idx: k });
      }
    } else {
      const hidden: { line: DiffLine; idx: number }[] = [];
      for (let k = start; k < i; k += 1) hidden.push({ line: lines[k], idx: k });
      chunks.push({ type: "collapsed", id, lines: hidden });
    }
  }
  return chunks;
}

export function matchDiffFileByPath(fp: string, list: readonly DiffFile[]): DiffFile | undefined {
  const norm = (s: string) => s.replace(/^\\\\\?\\/, "").replace(/\\/g, "/").replace(/^\.\//, "").toLowerCase();
  const target = norm(fp);
  const exact = list.find((f) => norm(f.path) === target);
  if (exact) return exact;
  return list.find((f) => {
    const fn = norm(f.path);
    return target.endsWith(`/${fn}`) || fn.endsWith(`/${target}`);
  });
}

export function DiffCodeViewer({ file }: { readonly file: DiffFile }) {
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(() => new Set());
  const chunks = useMemo(
    () => groupDiffChunks(file.lines ?? [], expanded),
    [file.lines, expanded],
  );

  return (
    <div className="zbDiffScrollV2" role="region" aria-label={`Diff for ${file.path}`}>
      {chunks.map((chunk) => {
        if (chunk.type === "collapsed") {
          return (
          <button
            key={`${file.id}-${chunk.id}`}
            type="button"
            className="zbDiffCollapsePill"
            onClick={() =>
              setExpanded((prev) => {
                const next = new Set(prev);
                next.add(chunk.id);
                return next;
              })
            }
          >
            {chunk.lines.length} unmodified {chunk.lines.length === 1 ? "line" : "lines"}
          </button>
        );
      }
      const { line, idx } = chunk;
      if (line.kind === "gap") {
        return (
          <div key={`${file.id}-gap-${idx}`} className="zbDiffCollapsePill" style={{ cursor: "default" }}>
            {line.text}
          </div>
        );
      }
      const lineNum =
        line.kind === "del"
          ? (line.oldNum ?? line.newNum ?? "")
          : (line.newNum ?? line.oldNum ?? "");
      return (
        <div
          key={`${file.id}-${idx}`}
          className={`zbDiffRowV2${
            line.kind === "add"
              ? " zbDiffRowV2--add"
              : line.kind === "del"
                ? " zbDiffRowV2--del"
                : ""
          }`}
        >
          <span className="zbDiffNumV2">{lineNum}</span>
          <span className="zbDiffCodeV2">
              {line.segs && line.segs.length > 0
                ? line.segs.map((seg, si) =>
                    seg.kind === "ctx" ? (
                      <span key={si}>{seg.text}</span>
                    ) : (
                      <span
                        key={si}
                        className={seg.kind === "add" ? "zbDiffSeg--add" : "zbDiffSeg--del"}
                      >
                        {seg.text}
                      </span>
                    ),
                  )
                : highlightCodeLine(line.text)}
            </span>
          </div>
        );
      })}
    </div>
  );
}
