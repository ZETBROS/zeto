import { useMemo, useState } from "react";
import {
  Check,
  Clapperboard,
  Code2,
  Copy,
  Download,
  Eye,
  FileSpreadsheet,
  FileText,
  Loader2,
  Maximize2,
  Minimize2,
  PanelRightOpen,
  Play,
  Presentation,
} from "lucide-react";
import type { BtwEntry, CanvasArtifact, CanvasArtifactKind } from "../types";
import { api } from "../lib/api";
import { DeclarativeZetoUi, SeamlessWidgetFrame } from "./InlineGenerativeWidgets";
import { WidgetErrorBoundary } from "./WidgetErrorBoundary";
import {
  parseMessageBlocks,
  renderInlineSpans,
  renderProseBlock,
  stripInternalMarkers,
  type LegacyBtwItem,
} from "./chat/chatContentParsing";

export { stripInternalMarkers, renderInlineSpans };

function copyTextToClipboard(text: string): Promise<boolean> {
  if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
    return navigator.clipboard
      .writeText(text)
      .then(() => true)
      .catch(() => fallbackCopy(text));
  }
  return Promise.resolve(fallbackCopy(text));
}

function fallbackCopy(text: string): boolean {
  try {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand("copy");
    document.body.removeChild(ta);
    return ok;
  } catch {
    return false;
  }
}

function formatBytes(n?: number): string {
  if (!n || n <= 0) return "";
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / (1024 * 1024)).toFixed(2)} MB`;
}

function CodeBox({
  language,
  title,
  code,
  onOpenCanvas,
  onOpenFile,
}: {
  readonly language: string;
  readonly title?: string;
  readonly code: string;
  readonly onOpenCanvas?: (artifact: CanvasArtifact) => void;
  readonly onOpenFile?: (filePath: string) => void;
}) {
  const isProseText = /^(md|markdown|prose)$/i.test((language || "").trim());
  const lineCount = useMemo(() => code.split(/\r?\n/).length, [code]);
  const collapsible = lineCount > 10;
  // Shrink to 10 lines with scrollbar when closed/collapsed
  const [extended, setExtended] = useState(false);
  const [copied, setCopied] = useState(false);
  const [showRaw, setShowRaw] = useState(false);
  const parsedMarkdown = useMemo(
    () => (isProseText && !showRaw ? parseMessageBlocks(code).blocks : []),
    [isProseText, showRaw, code],
  );

  function handleCopy() {
    void copyTextToClipboard(code).then((ok) => {
      if (!ok) return;
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    });
  }

  return (
    <div className={`zbCodeBox${!extended && collapsible ? " zbCodeBox--shrunk" : ""}`}>
      <div className="zbCodeBoxHeader">
        <div className="zbCodeBoxMeta">
          {isProseText ? (
            <FileText size={13.5} style={{ color: "var(--accent)", flexShrink: 0 }} />
          ) : (
            <Code2 size={13.5} style={{ color: "var(--accent)", flexShrink: 0 }} />
          )}
          <span className="zbCodeBoxLang">
            {title || (isProseText ? "Canvas" : language || "code")}
          </span>
          {!isProseText ? (
            <span className="zbCodeBoxLines">{lineCount} {lineCount === 1 ? "line" : "lines"}</span>
          ) : null}
        </div>
        <div className="zbCodeBoxActions">
          {isProseText ? (
            <button
              type="button"
              className="zbCodeBoxBtn zbCodeBoxBtn--icon"
              title={showRaw ? "Rendered preview" : "View raw Markdown"}
              aria-label={showRaw ? "Rendered preview" : "View raw Markdown"}
              onClick={() => setShowRaw((v) => !v)}
            >
              {showRaw ? <Eye size={14} /> : <Code2 size={14} />}
            </button>
          ) : null}
          {onOpenCanvas ? (
            <button
              type="button"
              className="zbCodeBoxBtn zbCodeBoxBtn--icon"
              title="Open in Canvas"
              aria-label="Open in Canvas"
              onClick={() =>
                onOpenCanvas({
                  id: `code-${Date.now().toString(36)}`,
                  kind: isProseText ? "markdown" : "code",
                  title: title || (isProseText ? "Canvas" : language || "Canvas"),
                  language,
                  content: code,
                })
              }
            >
              <PanelRightOpen size={14} />
            </button>
          ) : null}
          {collapsible ? (
            <button
              type="button"
              className="zbCodeBoxBtn zbCodeBoxBtn--icon"
              aria-expanded={extended}
              title={extended ? "Collapse" : "Extend"}
              aria-label={extended ? "Collapse" : "Extend"}
              onClick={() => setExtended((prev) => !prev)}
            >
              {extended ? <Minimize2 size={14} /> : <Maximize2 size={14} />}
            </button>
          ) : null}
          <button
            type="button"
            className={`zbCodeBoxBtn zbCodeBoxBtn--icon${copied ? " zbCodeBoxBtn--ok" : ""}`}
            title={copied ? "Copied" : "Copy"}
            aria-label={copied ? "Copied" : "Copy"}
            onClick={handleCopy}
          >
            {copied ? <Check size={14} /> : <Copy size={14} />}
          </button>
        </div>
      </div>
      <div className={`zbCodeBoxBody${!extended && collapsible ? " zbCodeBoxBody--collapsed10" : ""}`}>
        {isProseText && !showRaw ? (
          <div className="zbRichContent zbCodeBoxMarkdown">
            {parsedMarkdown.map((blk, bIdx) => {
              if (blk.type === "prose") {
                return (
                  <div key={bIdx} className="zbMdProseGroup">
                    {renderProseBlock(blk.text, onOpenFile, onOpenCanvas)}
                  </div>
                );
              }
              if (blk.type === "table") {
                return (
                  <div key={bIdx} className="zbMdTableWrap">
                    <table className="zbMdTable">
                      <thead>
                        <tr>
                          {blk.headers.map((h, i) => (
                            <th key={i}>{renderInlineSpans(h, onOpenFile)}</th>
                          ))}
                        </tr>
                      </thead>
                      <tbody>
                        {blk.rows.map((row, rIdx) => (
                          <tr key={rIdx}>
                            {row.map((cell, cIdx) => (
                              <td key={cIdx}>{renderInlineSpans(cell, onOpenFile)}</td>
                            ))}
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                );
              }
              if (blk.type === "code") {
                return (
                  <pre key={bIdx} className="zbCodeBoxPre">
                    <code>{blk.code}</code>
                  </pre>
                );
              }
              const rawFallback =
                "code" in blk
                  ? blk.code
                  : "rawJson" in blk
                    ? blk.rawJson
                    : JSON.stringify(blk, null, 2);
              return (
                <pre key={bIdx} className="zbCodeBoxPre">
                  <code>{rawFallback}</code>
                </pre>
              );
            })}
          </div>
        ) : (
          <pre className={`zbCodeBoxPre${isProseText ? " zbCodeBoxPre--wrap" : ""}`}>
            <code>{code}</code>
          </pre>
        )}
      </div>
    </div>
  );
}

function VisualCard({
  kind,
  title,
  code,
  htmlDoc,
  onOpenCanvas,
}: {
  readonly kind: "svg" | "html" | "orkas_motion";
  readonly title: string;
  readonly code: string;
  readonly htmlDoc?: string;
  readonly onOpenCanvas?: (artifact: CanvasArtifact) => void;
}) {
  const [viewMode, setViewMode] = useState<"visual" | "code">("visual");
  const [extended, setExtended] = useState(false);
  const [copied, setCopied] = useState(false);

  const iframeSrcDoc = useMemo(() => {
    if (htmlDoc) return htmlDoc;
    const isDark =
      typeof document !== "undefined" &&
      document.documentElement.getAttribute("data-theme") !== "light";
    const fg = isDark ? "#eef1f4" : "#16181d";
    const bg = isDark ? "#121214" : "#f8faf8";
    if (kind === "svg") {
      return `<!doctype html><html><head><meta charset="utf-8"/><meta name="color-scheme" content="${isDark ? "dark" : "light"}"/><style>html,body{margin:0;padding:12px;box-sizing:border-box;height:100%;display:grid;place-items:center;background:${bg};color:${fg};overflow:hidden}svg{max-width:100%;max-height:100%;height:auto}</style></head><body>${code}</body></html>`;
    }
    if (kind === "html" && !/<(?:!doctype|html|style)\b/i.test(code)) {
      return `<!doctype html><html><head><meta charset="utf-8"/><meta name="color-scheme" content="${isDark ? "dark" : "light"}"/><style>html,body{margin:0;padding:16px;background:${bg};color:${fg};font-family:'Segoe UI Variable Text','Segoe UI',system-ui,sans-serif;font-size:15px;font-weight:500;line-height:1.6;}</style></head><body>${code}</body></html>`;
    }
    return code;
  }, [kind, code, htmlDoc]);

  const kindLabel =
    kind === "orkas_motion"
      ? "Orkas Motions"
      : kind === "svg"
        ? "SVG Visual"
        : "Interactive Visual";

  return (
    <div className="zbVisualBox">
      <div className="zbCodeBoxHeader">
        <div className="zbCodeBoxMeta">
          {kind === "orkas_motion" ? (
            <Clapperboard size={13.5} style={{ color: "var(--accent)" }} />
          ) : (
            <Eye size={13.5} style={{ color: "var(--accent)" }} />
          )}
          <span className="zbCodeBoxLang">{title}</span>
          {title.trim().toLowerCase() !== kindLabel.toLowerCase() ? (
            <span className="zbCodeBoxLines">{kindLabel}</span>
          ) : null}
        </div>
        <div className="zbCodeBoxActions">
          <button
            type="button"
            className="zbCodeBoxBtn zbCodeBoxBtn--icon"
            title={viewMode === "visual" ? "View code" : "View visual"}
            aria-label={viewMode === "visual" ? "View code" : "View visual"}
            onClick={() => setViewMode((m) => (m === "visual" ? "code" : "visual"))}
          >
            {viewMode === "visual" ? <Code2 size={14} /> : <Eye size={14} />}
          </button>
          {onOpenCanvas ? (
            <button
              type="button"
              className="zbCodeBoxBtn zbCodeBoxBtn--icon"
              title="Open in Canvas"
              aria-label="Open in Canvas"
              onClick={() =>
                onOpenCanvas({
                  id: `vis-${Date.now().toString(36)}`,
                  kind,
                  title,
                  language: kind === "orkas_motion" ? "json" : kind,
                  content: htmlDoc || code,
                })
              }
            >
              <PanelRightOpen size={14} />
            </button>
          ) : null}
          <button
            type="button"
            className="zbCodeBoxBtn zbCodeBoxBtn--icon"
            title={extended ? "Collapse" : "Extend"}
            aria-label={extended ? "Collapse" : "Extend"}
            onClick={() => setExtended((prev) => !prev)}
          >
            {extended ? <Minimize2 size={14} /> : <Maximize2 size={14} />}
          </button>
          <button
            type="button"
            className={`zbCodeBoxBtn zbCodeBoxBtn--icon${copied ? " zbCodeBoxBtn--ok" : ""}`}
            title={copied ? "Copied" : "Copy"}
            aria-label={copied ? "Copied" : "Copy"}
            onClick={() => {
              void copyTextToClipboard(code).then((ok) => {
                if (!ok) return;
                setCopied(true);
                window.setTimeout(() => setCopied(false), 1600);
              });
            }}
          >
            {copied ? <Check size={14} /> : <Copy size={14} />}
          </button>
        </div>
      </div>

      {viewMode === "visual" ? (
        <div className={`zbVisualStage${extended ? " zbVisualStage--extended" : ""}`}>
          <iframe
            title={title}
            sandbox="allow-scripts"
            srcDoc={iframeSrcDoc}
            className="zbVisualFrame"
          />
        </div>
      ) : (
        <div className={`zbCodeBoxBody${!extended ? " zbCodeBoxBody--collapsed10" : ""}`}>
          <pre className="zbCodeBoxPre">
            <code>{code}</code>
          </pre>
        </div>
      )}
    </div>
  );
}

function ArtifactCard({
  artifact,
  onOpenCanvas,
}: {
  readonly artifact: CanvasArtifact;
  readonly onOpenCanvas?: (artifact: CanvasArtifact) => void;
}) {
  const [extended, setExtended] = useState(false);

  const badgeLabel: Record<CanvasArtifactKind, string> = {
    pdf: "PDF Document",
    docx: "Word (.docx)",
    xlsx: "Excel (.xlsx)",
    csv: "CSV Sheet",
    pptx: "Slides (.pptx)",
    orkas_motion: "Orkas Motions",
    svg: "SVG Visual",
    html: "Interactive Canvas",
    code: artifact.language || "Code",
    markdown: "Document",
  };

  const Icon =
    artifact.kind === "xlsx" || artifact.kind === "csv"
      ? FileSpreadsheet
      : artifact.kind === "pptx"
        ? Presentation
        : artifact.kind === "orkas_motion"
          ? Play
          : FileText;

  const addressLabel = artifact.filePath || artifact.url || artifact.filename || "";

  return (
    <div
      className={`zbArtifactCard${onOpenCanvas ? " zbArtifactCard--clickable" : ""}`}
      onClick={() => {
        if (onOpenCanvas) onOpenCanvas(artifact);
      }}
    >
      <div className="zbArtifactCardTop">
        <div className="zbArtifactCardInfo">
          <span className="zbArtifactIconWrap">
            <Icon size={16} />
          </span>
          <div style={{ minWidth: 0 }}>
            <div className="zbArtifactTitle">{artifact.title}</div>
            <div className="zbArtifactMeta">
              <span>{badgeLabel[artifact.kind] || artifact.kind.toUpperCase()}</span>
              {artifact.sizeBytes ? <span>· {formatBytes(artifact.sizeBytes)}</span> : null}
            </div>
            {addressLabel ? (
              <div className="zbArtifactAddress" title={addressLabel}>
                {addressLabel}
              </div>
            ) : null}
          </div>
        </div>
        <div
          className="zbCodeBoxActions"
          onClick={(e) => e.stopPropagation()}
        >
          {artifact.kind === "orkas_motion" && artifact.url ? (
            <button
              type="button"
              className="zbCodeBoxBtn"
              onClick={() => setExtended((e) => !e)}
            >
              {extended ? <Minimize2 size={12.5} /> : <Maximize2 size={12.5} />}
              <span>{extended ? "Collapse" : "Extend"}</span>
            </button>
          ) : null}
          {onOpenCanvas ? (
            <button
              type="button"
              className="zbCodeBoxBtn zbCodeBoxBtn--accent"
              title="Open document in right panel"
              onClick={() => onOpenCanvas(artifact)}
            >
              <PanelRightOpen size={12.5} />
              <span>Open</span>
            </button>
          ) : null}
          {artifact.downloadUrl ? (
            <a
              href={api.uploads.resolveUrl(artifact.downloadUrl.replace(/^\/api\/artifacts\//i, "/api/docs/"))}
              download={artifact.filename || true}
              className="zbCodeBoxBtn"
              style={{ textDecoration: "none" }}
            >
              <Download size={12.5} />
              <span>Download</span>
            </a>
          ) : null}
        </div>
      </div>

      {artifact.kind === "orkas_motion" && artifact.url ? (
        <div className={`zbVisualStage${extended ? " zbVisualStage--extended" : ""}`}>
          <iframe
            title={artifact.title}
            sandbox="allow-scripts"
            src={artifact.url}
            className="zbVisualFrame"
          />
        </div>
      ) : null}
    </div>
  );
}

interface MergedBtwGroup {
  readonly key: string;
  readonly question: string;
  readonly answers: { readonly text: string; readonly modelId?: string }[];
  latestModelId?: string;
  readonly ephemeral: boolean;
}

function shortBtwModelLabel(modelId?: string): string {
  if (!modelId) return "";
  const cleaned = modelId.trim().replace(/^models\//i, "");
  return cleaned.length > 26 ? `${cleaned.slice(0, 25)}…` : cleaned;
}

export function BtwCard({
  legacyItems = [],
  entries = [],
  pending = [],
  onOpenFile,
  onOpenCanvas,
}: {
  readonly legacyItems?: readonly LegacyBtwItem[];
  readonly entries?: readonly BtwEntry[];
  readonly pending?: readonly string[];
  readonly onOpenFile?: (filePath: string) => void;
  readonly onOpenCanvas?: (artifact: CanvasArtifact) => void;
}) {
  const groups: MergedBtwGroup[] = [];
  const byKey = new Map<string, MergedBtwGroup>();

  const addItem = (
    rawQuestion: string,
    rawAnswer: string,
    modelId?: string,
    ephemeral = false,
  ) => {
    const question = rawQuestion.trim() || "Side question";
    const answer = stripInternalMarkers(rawAnswer).trim();
    const key = question.toLowerCase().replace(/\s+/g, " ");
    let group = byKey.get(key);
    if (!group) {
      group = { key, question, answers: [], latestModelId: modelId, ephemeral };
      byKey.set(key, group);
      groups.push(group);
    } else if (modelId) {
      group.latestModelId = modelId;
    }
    if (answer && !group.answers.some((a) => a.text.trim() === answer)) {
      group.answers.push({ text: answer, modelId });
    }
  };

  for (const item of legacyItems) {
    addItem(item.question, item.answer, undefined, false);
  }
  for (const entry of entries) {
    addItem(entry.question, entry.answer, entry.modelId, true);
  }

  // Drop pending items as soon as a matching answered BTW group exists so we never
  // show both the finished answer and a stuck "Answering…" spinner simultaneously.
  const remainingPending = pending.filter((q) => {
    const k = q.trim().toLowerCase().replace(/\s+/g, " ");
    return !k || !byKey.has(k);
  });

  if (groups.length === 0 && remainingPending.length === 0) return null;

  return (
    <aside className="zbBtwCard" aria-label="BTW side replies">
      {groups.map((group) => {
        const modelTag = shortBtwModelLabel(group.latestModelId);
        return (
          <div key={group.key} className="zbBtwItem">
            <div className="zbBtwHead">
              <span className="zbBtwBadge">BTW</span>
              <span className="zbBtwQuestion">
                {renderInlineSpans(group.question, onOpenFile)}
              </span>
              {modelTag ? <span className="zbBtwMeta">{modelTag}</span> : null}
            </div>
            {group.answers.length > 0 ? (
              <div className="zbBtwAnswers">
                {group.answers.map((ans, aIdx) => (
                  <div key={aIdx} className="zbBtwAnswer">
                    {renderProseBlock(ans.text, onOpenFile, onOpenCanvas)}
                  </div>
                ))}
              </div>
            ) : null}
          </div>
        );
      })}
      {remainingPending.map((q, pIdx) => (
        <div key={`pending-${q}-${pIdx}`} className="zbBtwItem">
          <div className="zbBtwHead">
            <span className="zbBtwBadge">BTW</span>
            <span className="zbBtwQuestion">{renderInlineSpans(q, onOpenFile)}</span>
          </div>
          <div className="zbBtwPendingRow">
            <Loader2 size={12} className="zbSpin" style={{ color: "var(--accent)", flexShrink: 0 }} />
            <span>Answering…</span>
          </div>
        </div>
      ))}
    </aside>
  );
}

export function ChatContentRenderer({
  text,
  btwEntries,
  pendingBtw,
  onOpenCanvas,
  onOpenFile,
}: {
  readonly text: string;
  readonly btwEntries?: readonly BtwEntry[];
  readonly pendingBtw?: readonly string[];
  readonly onOpenCanvas?: (artifact: CanvasArtifact) => void;
  readonly onOpenFile?: (filePath: string) => void;
}) {
  const { blocks, legacyBtw } = useMemo(() => parseMessageBlocks(text), [text]);
  const hasBtw =
    legacyBtw.length > 0 || (btwEntries?.length ?? 0) > 0 || (pendingBtw?.length ?? 0) > 0;

  if (blocks.length === 0 && !hasBtw) return null;

  return (
    <div className="zbRichContent">
      {blocks.map((block, idx) => {
        if (block.type === "prose") {
          return (
            <div key={idx} className="zbMdProseGroup">
              {renderProseBlock(block.text, onOpenFile, onOpenCanvas)}
            </div>
          );
        }
        if (block.type === "code") {
          return (
            <WidgetErrorBoundary key={idx} label="code block" fallbackRaw={block.code}>
              <CodeBox
                language={block.language}
                title={block.title}
                code={block.code}
                onOpenCanvas={onOpenCanvas}
                onOpenFile={onOpenFile}
              />
            </WidgetErrorBoundary>
          );
        }
        if (block.type === "widget") {
          return (
            <WidgetErrorBoundary key={idx} label="widget" fallbackRaw={block.code}>
              <SeamlessWidgetFrame code={block.code} />
            </WidgetErrorBoundary>
          );
        }
        if (block.type === "zeto-ui") {
          return (
            <WidgetErrorBoundary key={idx} label="visual" fallbackRaw={block.rawJson}>
              <DeclarativeZetoUi rawJson={block.rawJson} />
            </WidgetErrorBoundary>
          );
        }
        if (block.type === "svg") {
          return (
            <WidgetErrorBoundary key={idx} label="SVG visual" fallbackRaw={block.code}>
              <VisualCard
                kind="svg"
                title={block.title}
                code={block.code}
                onOpenCanvas={onOpenCanvas}
              />
            </WidgetErrorBoundary>
          );
        }
        if (block.type === "html") {
          return (
            <WidgetErrorBoundary key={idx} label="HTML visual" fallbackRaw={block.code}>
              <VisualCard
                kind="html"
                title={block.title}
                code={block.code}
                onOpenCanvas={onOpenCanvas}
              />
            </WidgetErrorBoundary>
          );
        }
        if (block.type === "orkas") {
          return (
            <WidgetErrorBoundary key={idx} label="Orkas motion" fallbackRaw={block.rawJson}>
              <VisualCard
                kind="orkas_motion"
                title={block.title}
                code={block.rawJson}
                htmlDoc={block.html}
                onOpenCanvas={onOpenCanvas}
              />
            </WidgetErrorBoundary>
          );
        }
        if (block.type === "artifact") {
          return (
            <ArtifactCard
              key={idx}
              artifact={block.artifact}
              onOpenCanvas={onOpenCanvas}
            />
          );
        }
        if (block.type === "table") {
          return (
            <div key={idx} className="zbMdTableWrap">
              <table className="zbMdTable">
                <thead>
                  <tr>
                    {block.headers.map((h, i) => (
                      <th key={i}>{renderInlineSpans(h, onOpenFile)}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {block.rows.map((row, rIdx) => (
                    <tr key={rIdx}>
                      {row.map((cell, cIdx) => (
                        <td key={cIdx}>{renderInlineSpans(cell, onOpenFile)}</td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          );
        }
        return null;
      })}
      {hasBtw ? (
        <BtwCard
          legacyItems={legacyBtw}
          entries={btwEntries}
          pending={pendingBtw}
          onOpenFile={onOpenFile}
          onOpenCanvas={onOpenCanvas}
        />
      ) : null}
    </div>
  );
}
