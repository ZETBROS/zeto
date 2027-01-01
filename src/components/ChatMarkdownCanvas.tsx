import { useEffect, useRef, useState } from "react";
import {
  Check,
  ChevronDown,
  Copy,
  Download,
  Eye,
  PenLine,
  X,
} from "lucide-react";
import { api } from "../lib/api";

export interface ChatCanvasDoc {
  readonly title: string;
  readonly content: string;
}

function triggerBlobDownload(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function safeBaseName(title: string): string {
  return (
    title
      .replace(/\.(md|txt|doc|docx)$/i, "")
      .trim()
      .replace(/[^a-zA-Z0-9._\- ]+/g, "-")
      .replace(/\s+/g, "-") || "canvas-note"
  );
}

function parseMarkdownToSections(title: string, md: string) {
  const lines = md.split(/\r?\n/);
  const sections: { heading: string; body: string; bullets: string[] }[] = [];
  let current = { heading: title, bodyLines: [] as string[], bullets: [] as string[] };

  for (const line of lines) {
    const hMatch = line.match(/^#{1,6}\s+(.+)$/);
    if (hMatch) {
      if (current.bodyLines.length > 0 || current.bullets.length > 0) {
        sections.push({
          heading: current.heading,
          body: current.bodyLines.join("\n"),
          bullets: current.bullets,
        });
      }
      current = { heading: hMatch[1].trim(), bodyLines: [], bullets: [] };
      continue;
    }
    const bMatch = line.match(/^\s*[-*+]\s+(.+)$/);
    if (bMatch) {
      current.bullets.push(bMatch[1].trim());
      continue;
    }
    if (line.trim()) {
      current.bodyLines.push(line);
    }
  }
  if (current.bodyLines.length > 0 || current.bullets.length > 0 || sections.length === 0) {
    sections.push({
      heading: current.heading,
      body: current.bodyLines.join("\n") || " ",
      bullets: current.bullets,
    });
  }
  return sections;
}

function markdownToSimpleHtml(md: string): string {
  const esc = (s: string) =>
    s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  return md
    .split(/\r?\n/)
    .map((line) => {
      if (/^###\s+/.test(line)) return `<h3>${esc(line.replace(/^###\s+/, ""))}</h3>`;
      if (/^##\s+/.test(line)) return `<h2>${esc(line.replace(/^##\s+/, ""))}</h2>`;
      if (/^#\s+/.test(line)) return `<h1>${esc(line.replace(/^#\s+/, ""))}</h1>`;
      if (/^\s*[-*+]\s+/.test(line)) return `<li>${esc(line.replace(/^\s*[-*+]\s+/, ""))}</li>`;
      if (!line.trim()) return "<br/>";
      return `<p>${esc(line).replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")}</p>`;
    })
    .join("\n");
}

export function ChatMarkdownCanvas({
  doc,
  onChange,
  onClose,
}: {
  readonly doc: ChatCanvasDoc;
  readonly onChange: (next: ChatCanvasDoc) => void;
  readonly onClose: () => void;
}) {
  const [mode, setMode] = useState<"edit" | "preview">("edit");
  const [copied, setCopied] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [exporting, setExporting] = useState<string | null>(null);
  const exportRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!exportOpen) return;
    function onDown(e: MouseEvent) {
      if (exportRef.current && !exportRef.current.contains(e.target as Node)) {
        setExportOpen(false);
      }
    }
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") setExportOpen(false);
    }
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [exportOpen]);

  function handleCopy() {
    void navigator.clipboard?.writeText(doc.content).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    });
  }

  async function handleExport(format: "docx" | "doc" | "txt" | "md") {
    setExportOpen(false);
    const base = safeBaseName(doc.title);

    if (format === "md") {
      triggerBlobDownload(new Blob([doc.content], { type: "text/markdown;charset=utf-8" }), `${base}.md`);
      return;
    }
    if (format === "txt") {
      const plain = doc.content
        .replace(/^#{1,6}\s+/gm, "")
        .replace(/\*\*([^*]+)\*\*/g, "$1")
        .replace(/`([^`]+)`/g, "$1");
      triggerBlobDownload(new Blob([plain], { type: "text/plain;charset=utf-8" }), `${base}.txt`);
      return;
    }
    if (format === "doc") {
      const htmlDoc = `<!DOCTYPE html><html xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:w="urn:schemas-microsoft-com:office:word"><head><meta charset="utf-8"><title>${base}</title></head><body style="font-family:Segoe UI,sans-serif;line-height:1.55;">${markdownToSimpleHtml(doc.content)}</body></html>`;
      triggerBlobDownload(new Blob(["\ufeff", htmlDoc], { type: "application/msword;charset=utf-8" }), `${base}.doc`);
      return;
    }

    // Real OOXML Word (.docx) via local backend generator
    setExporting("docx");
    try {
      const res = await api.docs.create({
        format: "docx",
        title: doc.title.replace(/\.md$/i, "").trim() || "Canvas Document",
        sections: parseMarkdownToSections(doc.title, doc.content),
      });
      const downloadUrl = String(res.artifact?.downloadUrl || "");
      if (downloadUrl) {
        const a = document.createElement("a");
        a.href = api.uploads.resolveUrl(downloadUrl);
        a.download = `${base}.docx`;
        document.body.appendChild(a);
        a.click();
        document.body.removeChild(a);
      }
    } catch {
      // ignore export errors silently in inline button
    } finally {
      setExporting(null);
    }
  }

  return (
    <section className="zbInlineCanvas" aria-label="Chat Markdown Canvas">
      <header className="zbInlineCanvasBar">
        <div className="zbInlineCanvasLeft">
          <PenLine size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
          <input
            type="text"
            className="zbInlineCanvasTitleInput"
            value={doc.title}
            aria-label="Canvas filename"
            onChange={(e) => onChange({ ...doc, title: e.target.value })}
          />
          <span className="zbInlineCanvasTag">.md</span>
        </div>

        <div className="zbInlineCanvasActions">
          <button
            type="button"
            className="zbCodeBoxBtn"
            onClick={() => setMode((m) => (m === "edit" ? "preview" : "edit"))}
          >
            {mode === "edit" ? <Eye size={12.5} /> : <PenLine size={12.5} />}
            <span>{mode === "edit" ? "Preview" : "Edit"}</span>
          </button>

          <button
            type="button"
            className={`zbCodeBoxBtn${copied ? " zbCodeBoxBtn--ok" : ""}`}
            title="Copy Markdown"
            onClick={handleCopy}
          >
            {copied ? <Check size={12.5} /> : <Copy size={12.5} />}
            <span>{copied ? "Copied" : "Copy"}</span>
          </button>

          <div ref={exportRef} style={{ position: "relative" }}>
            <button
              type="button"
              className="zbCodeBoxBtn zbCodeBoxBtn--accent"
              aria-haspopup="menu"
              aria-expanded={exportOpen}
              disabled={exporting !== null}
              onClick={() => setExportOpen((v) => !v)}
            >
              <Download size={12.5} />
              <span>{exporting ? "Exporting…" : "Export"}</span>
              <ChevronDown size={12} />
            </button>

            {exportOpen ? (
              <div className="zbCanvasExportMenu" role="menu" aria-label="Export canvas">
                <button
                  type="button"
                  role="menuitem"
                  className="zbWindowMenuItem"
                  onClick={() => void handleExport("docx")}
                >
                  <span>Word (.docx)</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className="zbWindowMenuItem"
                  onClick={() => void handleExport("doc")}
                >
                  <span>DOC (.doc)</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className="zbWindowMenuItem"
                  onClick={() => void handleExport("txt")}
                >
                  <span>Text (.txt)</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className="zbWindowMenuItem"
                  onClick={() => void handleExport("md")}
                >
                  <span>Markdown (.md)</span>
                </button>
              </div>
            ) : null}
          </div>

          <button
            type="button"
            className="zbQueueIconBtn"
            title="Close Canvas"
            aria-label="Close Canvas"
            onClick={onClose}
          >
            <X size={14} />
          </button>
        </div>
      </header>

      {mode === "edit" ? (
        <textarea
          className="zbInlineCanvasTextarea"
          value={doc.content}
          onChange={(e) => onChange({ ...doc, content: e.target.value })}
          placeholder="# Start writing in Markdown…"
          spellCheck
          aria-label="Canvas markdown editor"
        />
      ) : (
        <div
          className="zbInlineCanvasPreview"
          dangerouslySetInnerHTML={{ __html: markdownToSimpleHtml(doc.content) }}
        />
      )}
    </section>
  );
}
