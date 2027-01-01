import type { Dispatch, RefObject, SetStateAction } from "react";
import {
  ArrowLeft,
  ArrowRight,
  Bot,
  Check,
  Clapperboard,
  Code2,
  Copy,
  Download,
  Eye,
  FileSpreadsheet,
  FileText,
  Globe,
  LayoutTemplate,
  Loader2,
  Presentation,
  RefreshCw,
} from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { api } from "../../lib/api";
import type { BrowserState, CanvasArtifact, SubAgentRecord } from "../../types";
import { ChatContentRenderer, renderInlineSpans } from "../ChatContentRenderer";
import type { WorkbenchTab } from "./useBrowserTabController";

export function WorkbenchBrowserAndCanvasTabs({
  activeTab,
  isTauriDesktop,
  activeBrowserTabId,
  activeLoadedUrl,
  agentBrowserControlling,
  browserBusy,
  browserErr,
  browserState,
  browserImgRef,
  nativeViewportRef,
  urlInput,
  setUrlInput,
  webviewTabKey,
  handleBrowserNavigate,
  handleBrowserAction,
  onTakeBrowserControl,
  canvasArtifact,
  canvasViewMode,
  setCanvasViewMode,
  canvasDraftCode,
  setCanvasDraftCode,
  canvasCopied,
  setCanvasCopied,
  canvasSlideIdx,
  setCanvasSlideIdx,
  canvasCreatingDoc,
  setCanvasCreatingDoc,
  onUpdateCanvasArtifact,
  onSyncCanvasContent,
  subAgents,
  openFileInTab,
}: {
  readonly activeTab: WorkbenchTab | undefined;
  readonly isTauriDesktop: boolean;
  readonly activeBrowserTabId: string | undefined;
  readonly activeLoadedUrl: string;
  readonly agentBrowserControlling: boolean;
  readonly browserBusy: boolean;
  readonly browserErr: string | null;
  readonly browserState: BrowserState | null;
  readonly browserImgRef: RefObject<HTMLImageElement | null>;
  readonly nativeViewportRef: RefObject<HTMLDivElement | null>;
  readonly urlInput: string;
  readonly setUrlInput: (next: string) => void;
  readonly webviewTabKey: (tid: string) => string;
  readonly handleBrowserNavigate: (targetUrl?: string, explicitTabId?: string) => Promise<void>;
  readonly handleBrowserAction: (payload: Parameters<typeof api.browser.action>[0], silent?: boolean) => Promise<void>;
  readonly onTakeBrowserControl?: () => void;
  readonly canvasArtifact: CanvasArtifact | null;
  readonly canvasViewMode: "preview" | "code";
  readonly setCanvasViewMode: Dispatch<SetStateAction<"preview" | "code">>;
  readonly canvasDraftCode: string;
  readonly setCanvasDraftCode: Dispatch<SetStateAction<string>>;
  readonly canvasCopied: boolean;
  readonly setCanvasCopied: Dispatch<SetStateAction<boolean>>;
  readonly canvasSlideIdx: number;
  readonly setCanvasSlideIdx: Dispatch<SetStateAction<number>>;
  readonly canvasCreatingDoc: string | null;
  readonly setCanvasCreatingDoc: Dispatch<SetStateAction<string | null>>;
  readonly onUpdateCanvasArtifact: (artifact: CanvasArtifact) => void;
  readonly onSyncCanvasContent?: (content: string) => void;
  readonly subAgents: readonly SubAgentRecord[];
  readonly openFileInTab: (filePath: string, fileName: string, replaceTabId?: string) => void;
}) {
  return (
    <>
        {/* 5. REAL IN-APP BROWSER TAB (CLEAN EMBEDDED WEBVIEW2) */}
        {activeTab?.kind === "browser" ? (
          <section className="zbBrowserFullPane" aria-label="In-app browser tab">
            <div className="zbBrowserBar">
              <button
                type="button"
                className="zbMiniIconBtn"
                title="Back"
                disabled={agentBrowserControlling || (!isTauriDesktop && (browserBusy || !browserState?.canGoBack))}
                onClick={() =>
                  isTauriDesktop && activeBrowserTabId
                    ? void invoke("inapp_browser_nav", { tabId: webviewTabKey(activeBrowserTabId), action: "back" }).catch(() => undefined)
                    : void handleBrowserAction({ action: "back" })
                }
              >
                <ArrowLeft size={12} />
              </button>
              <button
                type="button"
                className="zbMiniIconBtn"
                title="Forward"
                disabled={agentBrowserControlling || (!isTauriDesktop && (browserBusy || !browserState?.canGoForward))}
                onClick={() =>
                  isTauriDesktop && activeBrowserTabId
                    ? void invoke("inapp_browser_nav", { tabId: webviewTabKey(activeBrowserTabId), action: "forward" }).catch(() => undefined)
                    : void handleBrowserAction({ action: "forward" })
                }
              >
                <ArrowRight size={12} />
              </button>
              <button
                type="button"
                className="zbMiniIconBtn"
                title="Reload"
                disabled={agentBrowserControlling || (!isTauriDesktop && browserBusy)}
                onClick={() =>
                  isTauriDesktop && activeBrowserTabId
                    ? void invoke("inapp_browser_nav", { tabId: webviewTabKey(activeBrowserTabId), action: "reload" }).catch(() => undefined)
                    : browserState?.running
                      ? void handleBrowserAction({ action: "reload" })
                      : void handleBrowserNavigate()
                }
              >
                <RefreshCw size={12} className={browserBusy ? "zbSpinIcon" : undefined} />
              </button>
              <form
                className="zbUrlForm"
                onSubmit={(e) => {
                  e.preventDefault();
                  if (agentBrowserControlling) return;
                  void handleBrowserNavigate();
                }}
              >
                <input
                  className="zbUrlInput"
                  aria-label="Browser URL"
                  placeholder="Search or enter a URL…"
                  disabled={agentBrowserControlling}
                  value={urlInput}
                  onChange={(e) => setUrlInput(e.target.value)}
                />
              </form>
              {onTakeBrowserControl ? (
                <button
                  type="button"
                  className={`zbBtn${agentBrowserControlling ? " zbBtn--primary" : ""}`}
                  style={{ padding: "4px 10px", fontSize: 12, whiteSpace: "nowrap", flexShrink: 0 }}
                  title="Take control of the browser and notify the model"
                  onClick={() => {
                    if (isTauriDesktop && activeBrowserTabId) {
                      void invoke("inapp_browser_set_agent_lock", {
                        tabId: webviewTabKey(activeBrowserTabId),
                        locked: false,
                      }).catch(() => undefined);
                    }
                    onTakeBrowserControl();
                  }}
                >
                  Take control
                </button>
              ) : null}
            </div>

            <div
              className="zbBrowserViewport"
              style={{
                padding: 0,
                overflow: "hidden",
                display: "flex",
                flexDirection: "column",
                position: "relative",
                ...(agentBrowserControlling
                  ? {
                      boxShadow: "inset 0 0 0 3px #3b82f6, inset 0 0 22px rgba(59,130,246,0.45)",
                    }
                  : {}),
              }}
            >
              {agentBrowserControlling && !isTauriDesktop ? (
                <div
                  style={{
                    position: "absolute",
                    top: 10,
                    left: "50%",
                    transform: "translateX(-50%)",
                    zIndex: 8,
                    pointerEvents: "none",
                    display: "inline-flex",
                    alignItems: "center",
                    gap: 7,
                    padding: "5px 12px",
                    borderRadius: 999,
                    background: "rgba(11,18,32,0.92)",
                    border: "1px solid rgba(59,130,246,0.8)",
                    color: "#f1f5f9",
                    fontSize: 12,
                    fontWeight: 600,
                    whiteSpace: "nowrap",
                    boxShadow: "0 6px 20px rgba(0,0,0,0.35)",
                  }}
                >
                  <span
                    style={{
                      width: 8,
                      height: 8,
                      borderRadius: 999,
                      background: "#3b82f6",
                      boxShadow: "0 0 10px #3b82f6",
                    }}
                  />
                  <span>Zeto is controlling your browser</span>
                </div>
              ) : null}
              {browserErr ? (
                <div className="zbInlineNotice zbInlineNotice--err" style={{ margin: 10 }}>
                  <span>{browserErr}</span>
                </div>
              ) : null}

              {isTauriDesktop ? (
                <div
                  ref={nativeViewportRef}
                  style={{
                    width: "100%",
                    height: "100%",
                    flex: 1,
                    minHeight: 200,
                    background: "var(--bg-canvas)",
                    position: "relative",
                    display: "flex",
                    flexDirection: "column",
                    alignItems: "center",
                    justifyContent: "center",
                    gap: 8,
                  }}
                >
                  {!activeLoadedUrl ? (
                    <>
                      <Globe size={26} style={{ color: "var(--ink-muted)" }} />
                      <span className="zbMuted" style={{ fontSize: 13 }}>
                        Search or enter a URL above and press Enter.
                      </span>
                    </>
                  ) : null}
                </div>
              ) : browserState?.screenshotDataUrl ? (
                <img
                  ref={browserImgRef}
                  src={browserState.screenshotDataUrl}
                  alt="Browser viewport"
                  className="zbLivePreviewImg"
                  style={{ width: "100%", height: "100%", objectFit: "contain" }}
                />
              ) : (
                <div className="zbEmptyCenter">
                  <Globe size={24} style={{ color: "var(--ink-muted)", marginBottom: 8 }} />
                  <span className="zbMuted" style={{ fontSize: 13 }}>
                    Search or enter a URL above and press Enter.
                  </span>
                </div>
              )}
            </div>
          </section>
        ) : null}

        {/* 6. LIVE CANVAS TAB (CODE, VISUALS, DOCS & ORKAS MOTIONS) */}
        {activeTab?.kind === "canvas" ? (
          <section className="zbCanvasPane" aria-label="Canvas workspace">
            <div className="zbCanvasToolbar">
              <div className="zbCanvasToolbarLeft">
                <FileText size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
                <strong className="zbCanvasTitle">
                  {canvasArtifact?.title || "Canvas"}
                </strong>
                {canvasArtifact &&
                (canvasArtifact.kind === "orkas_motion" ||
                  canvasArtifact.kind === "svg" ||
                  canvasArtifact.kind === "html" ||
                  canvasArtifact.kind === "pdf" ||
                  canvasArtifact.kind === "docx" ||
                  canvasArtifact.kind === "xlsx" ||
                  canvasArtifact.kind === "csv" ||
                  canvasArtifact.kind === "pptx") ? (
                  <span className="zbBadge" style={{ fontSize: 11 }}>
                    {canvasArtifact.kind === "orkas_motion"
                      ? "Orkas Motions"
                      : canvasArtifact.kind.toUpperCase()}
                  </span>
                ) : null}
              </div>

              <div className="zbCanvasToolbarRight">
                {canvasArtifact &&
                (canvasArtifact.kind === "svg" || canvasArtifact.kind === "html") ? (
                  <button
                    type="button"
                    className="zbCodeBoxBtn zbCodeBoxBtn--icon"
                    title={canvasViewMode === "preview" ? "Code" : "Preview"}
                    aria-label={canvasViewMode === "preview" ? "Code" : "Preview"}
                    onClick={() =>
                      setCanvasViewMode((m) => (m === "preview" ? "code" : "preview"))
                    }
                  >
                    {canvasViewMode === "preview" ? <Code2 size={14} /> : <Eye size={14} />}
                  </button>
                ) : null}

                {canvasArtifact?.content ? (
                  <button
                    type="button"
                    className={`zbCodeBoxBtn zbCodeBoxBtn--icon${canvasCopied ? " zbCodeBoxBtn--ok" : ""}`}
                    title={canvasCopied ? "Copied" : "Copy"}
                    aria-label={canvasCopied ? "Copied" : "Copy"}
                    onClick={() => {
                      const txt = canvasDraftCode || canvasArtifact.content || "";
                      void navigator.clipboard?.writeText(txt).then(() => {
                        setCanvasCopied(true);
                        window.setTimeout(() => setCanvasCopied(false), 1500);
                      });
                    }}
                  >
                    {canvasCopied ? <Check size={14} /> : <Copy size={14} />}
                  </button>
                ) : null}

                {canvasArtifact?.downloadUrl ? (
                  <a
                    href={canvasArtifact.downloadUrl}
                    download={canvasArtifact.filename || true}
                    className="zbCodeBoxBtn zbCodeBoxBtn--icon zbCodeBoxBtn--accent"
                    style={{ textDecoration: "none" }}
                    title="Download"
                    aria-label="Download"
                  >
                    <Download size={14} />
                  </a>
                ) : null}
              </div>
            </div>

            <div className="zbCanvasBody">
              {!canvasArtifact ? (
                <div className="zbCanvasEmpty">
                  <LayoutTemplate size={26} style={{ color: "var(--accent)" }} />
                  <div style={{ fontSize: 15, fontWeight: 500, color: "var(--ink)" }}>
                    Canvas &amp; Document Studio
                  </div>
                  <div className="zbMuted" style={{ fontSize: 13, maxWidth: 340, textAlign: "center" }}>
                    Open any code block, visual, or document from chat — or generate a live sample right here:
                  </div>
                  <div className="zbCanvasQuickGrid">
                    {(
                      [
                        { fmt: "pdf", label: "PDF Doc", icon: FileText },
                        { fmt: "docx", label: "Word (.docx)", icon: FileText },
                        { fmt: "xlsx", label: "Excel (.xlsx)", icon: FileSpreadsheet },
                        { fmt: "csv", label: "CSV Sheet", icon: FileSpreadsheet },
                        { fmt: "pptx", label: "Slides (.pptx)", icon: Presentation },
                        { fmt: "orkas_motion", label: "Orkas Motions", icon: Clapperboard },
                      ] as const
                    ).map(({ fmt, label, icon: Icon }) => (
                      <button
                        key={fmt}
                        type="button"
                        className="zbOpenTile"
                        disabled={canvasCreatingDoc !== null}
                        onClick={async () => {
                          setCanvasCreatingDoc(fmt);
                          try {
                            const payload: Record<string, unknown> =
                              fmt === "xlsx" || fmt === "csv"
                                ? {
                                    format: fmt,
                                    title: `ZetBros ${label}`,
                                    headers: ["Metric", "Q1", "Q2", "Q3", "Status"],
                                    rows: [
                                      ["Active Workspaces", 128, 245, 410, "Growing"],
                                      ["Verified Builds", 940, 1820, 3290, "Verified"],
                                      ["Click Latency (ms)", 105, 54, 28, "Optimal"],
                                    ],
                                  }
                                : fmt === "pptx"
                                  ? {
                                      format: "pptx",
                                      title: "ZetBros Operator Deck",
                                      subtitle: "Canvas, Visuals, Docs & Orkas Motions",
                                      slides: [
                                        {
                                          title: "ZetBros Operator Harness",
                                          subtitle: "Unified AI Engineering Workspace",
                                          bullets: [
                                            "10-line collapsible copiable code boxes with Extend & Copy",
                                            "Live SVG, HTML Canvas, and Orkas Motions animations",
                                            "Native PDF, Word, Excel, CSV, and Slides generation",
                                          ],
                                        },
                                        {
                                          title: "Local-First Architecture",
                                          subtitle: "Node.js 24 LTS + SQLite",
                                          bullets: [
                                            "Zero external database dependencies",
                                            "Injected component instructions for every AI provider",
                                            "One-click Canvas preview and binary downloads",
                                          ],
                                        },
                                      ],
                                    }
                                  : fmt === "orkas_motion"
                                    ? {
                                        format: "orkas_motion",
                                        title: "Orkas Motions Studio",
                                        durationSec: 8,
                                        theme: "dark",
                                      }
                                    : {
                                        format: fmt,
                                        title: `ZetBros ${label}`,
                                        subtitle: "Generated live in ZetBros Canvas",
                                        sections: [
                                          {
                                            heading: "Overview",
                                            body: "Real downloadable document compiled locally by ZetBros Operator Harness.",
                                            bullets: [
                                              "Standards-compliant binary export",
                                              "Previewable directly in the right-hand Canvas",
                                            ],
                                          },
                                        ],
                                      };
                            const res = await api.docs.create(payload);
                            if (res.ok && res.artifact) {
                              onUpdateCanvasArtifact(res.artifact as unknown as CanvasArtifact);
                            }
                          } catch {
                            // keep canvas open without unhandled rejection
                          } finally {
                            setCanvasCreatingDoc(null);
                          }
                        }}
                      >
                        {canvasCreatingDoc === fmt ? (
                          <Loader2 size={16} className="zbSpinIcon" />
                        ) : (
                          <Icon size={16} />
                        )}
                        <span>{label}</span>
                      </button>
                    ))}
                  </div>
                </div>
              ) : canvasArtifact.kind === "pdf" && canvasArtifact.url ? (
                <iframe
                  title={canvasArtifact.title}
                  src={canvasArtifact.url}
                  className="zbCanvasIframe"
                />
              ) : canvasArtifact.kind === "orkas_motion" ? (
                <iframe
                  title={canvasArtifact.title}
                  sandbox="allow-scripts"
                  src={canvasArtifact.url || undefined}
                  srcDoc={!canvasArtifact.url ? canvasDraftCode || canvasArtifact.content : undefined}
                  className="zbCanvasIframe"
                />
              ) : (canvasArtifact.kind === "svg" || canvasArtifact.kind === "html") &&
                canvasViewMode === "preview" ? (
                <iframe
                  title={canvasArtifact.title}
                  sandbox="allow-scripts"
                  srcDoc={
                    canvasArtifact.kind === "svg"
                      ? `<!doctype html><html><head><meta charset="utf-8"/><style>html,body{margin:0;height:100%;display:grid;place-items:center;background:transparent}svg{max-width:96%;max-height:96%}</style></head><body>${canvasDraftCode || canvasArtifact.content || ""}</body></html>`
                      : canvasDraftCode || canvasArtifact.content || ""
                  }
                  className="zbCanvasIframe"
                />
              ) : canvasArtifact.kind === "csv" || canvasArtifact.kind === "xlsx" ? (
                (() => {
                  const preview = canvasArtifact.preview as
                    | {
                        readonly headers?: readonly string[];
                        readonly rows?: readonly (readonly unknown[])[];
                        readonly sheets?: readonly {
                          readonly name?: string;
                          readonly headers?: readonly string[];
                          readonly rows?: readonly (readonly unknown[])[];
                        }[];
                      }
                    | undefined;
                  const sheet = preview?.sheets?.[0] ?? preview;
                  const headers = sheet?.headers ?? [];
                  const rows = sheet?.rows ?? [];
                  return (
                    <div className="zbCanvasDocSheet">
                      <div className="zbMdTableWrap">
                        <table className="zbMdTable">
                          {headers.length > 0 ? (
                            <thead>
                              <tr>
                                {headers.map((h, i) => (
                                  <th key={i}>{String(h)}</th>
                                ))}
                              </tr>
                            </thead>
                          ) : null}
                          <tbody>
                            {rows.map((r, rIdx) => (
                              <tr key={rIdx}>
                                {(Array.isArray(r) ? r : [r]).map((c, cIdx) => (
                                  <td key={cIdx}>{String(c ?? "")}</td>
                                ))}
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      </div>
                    </div>
                  );
                })()
              ) : canvasArtifact.kind === "pptx" ? (
                (() => {
                  const preview = canvasArtifact.preview as
                    | {
                        readonly slides?: readonly {
                          readonly title?: string;
                          readonly subtitle?: string;
                          readonly bullets?: readonly string[];
                        }[];
                      }
                    | undefined;
                  const slides = preview?.slides ?? [];
                  const curSlide = slides[Math.min(canvasSlideIdx, Math.max(0, slides.length - 1))];
                  return (
                    <div className="zbCanvasSlidesWrap">
                      {curSlide ? (
                        <div className="zbSlideCard">
                          <div className="zbSlideAccentBar" />
                          <div className="zbSlideNum">
                            Slide {canvasSlideIdx + 1} / {slides.length}
                          </div>
                          <h3 className="zbSlideTitle">{curSlide.title}</h3>
                          {curSlide.subtitle ? (
                            <p className="zbSlideSub">{curSlide.subtitle}</p>
                          ) : null}
                          {Array.isArray(curSlide.bullets) && curSlide.bullets.length > 0 ? (
                            <ul className="zbSlideBullets">
                              {curSlide.bullets.map((b, i) => (
                                <li key={i}>{b}</li>
                              ))}
                            </ul>
                          ) : null}
                        </div>
                      ) : (
                        <div className="zbMuted">Slide deck ready to download (.pptx).</div>
                      )}
                      {slides.length > 1 ? (
                        <div className="zbSlideNav">
                          <button
                            type="button"
                            className="zbBtn"
                            disabled={canvasSlideIdx <= 0}
                            onClick={() => setCanvasSlideIdx((i) => Math.max(0, i - 1))}
                          >
                            <ArrowLeft size={13} /> Prev
                          </button>
                          <span className="zbMuted" style={{ fontSize: 12.5 }}>
                            {canvasSlideIdx + 1} / {slides.length}
                          </span>
                          <button
                            type="button"
                            className="zbBtn"
                            disabled={canvasSlideIdx >= slides.length - 1}
                            onClick={() => setCanvasSlideIdx((i) => Math.min(slides.length - 1, i + 1))}
                          >
                            Next <ArrowRight size={13} />
                          </button>
                        </div>
                      ) : null}
                    </div>
                  );
                })()
              ) : canvasArtifact.kind === "docx" ? (
                (() => {
                  const preview = canvasArtifact.preview as
                    | {
                        readonly sections?: readonly {
                          readonly heading?: string;
                          readonly body?: string;
                          readonly bullets?: readonly string[];
                        }[];
                      }
                    | undefined;
                  const sections = preview?.sections ?? [];
                  return (
                    <div className="zbCanvasDocPage">
                      <h2 className="zbDocPageTitle">{canvasArtifact.title}</h2>
                      {canvasArtifact.subtitle ? (
                        <p className="zbDocPageSub">{canvasArtifact.subtitle}</p>
                      ) : null}
                      {sections.map((sec, idx) => (
                        <div key={idx} className="zbDocPageSec">
                          {sec.heading ? <h4>{sec.heading}</h4> : null}
                          {sec.body ? <p>{sec.body}</p> : null}
                          {Array.isArray(sec.bullets) && sec.bullets.length > 0 ? (
                            <ul>
                              {sec.bullets.map((b, i) => (
                                <li key={i}>{b}</li>
                              ))}
                            </ul>
                          ) : null}
                        </div>
                      ))}
                    </div>
                  );
                })()
              ) : (
                <textarea
                  className="zbCanvasEditor"
                  value={canvasDraftCode}
                  onChange={(e) => {
                    const next = e.target.value;
                    setCanvasDraftCode(next);
                    onSyncCanvasContent?.(next);
                  }}
                  spellCheck={false}
                  aria-label="Canvas editor"
                />
              )}
            </div>
          </section>
        ) : null}

        {activeTab?.kind === "subagent" ? (() => {
          const sa = subAgents.find((s) => s.id === activeTab.subAgentId);
          if (!sa) {
            return (
              <section className="zbSubAgentPane">
                <div className="zbSubAgentEmpty">Sub-agent transcript is no longer loaded in this chat.</div>
              </section>
            );
          }
          const timelineMsgs = sa.messages.filter(
            (m) => m.role === "assistant" || m.role === "ask_agent",
          );
          const hasAssistantMsg = timelineMsgs.some((m) => m.role === "assistant");
          const durLabel =
            sa.durationMs !== undefined && sa.durationMs !== null
              ? sa.durationMs >= 1000
                ? `${(sa.durationMs / 1000).toFixed(1)}s`
                : `${sa.durationMs}ms`
              : null;
          return (
            <section className="zbSubAgentPane" aria-label={`Sub-agent ${sa.name}`}>
              <div className="zbSubAgentHeader">
                <div className="zbSubAgentHeaderTop">
                  <div className="zbSubAgentTitleGroup">
                    {sa.emoji ? (
                      <>
                        <span className="zbAgentEmoji zbAgentEmoji--md" aria-hidden="true">
                          {sa.emoji}
                        </span>
                        {sa.status === "running" ? (
                          <Loader2 size={12} className="zbSpin" style={{ color: "#a855f7", flexShrink: 0 }} />
                        ) : null}
                      </>
                    ) : sa.status === "running" ? (
                      <Loader2 size={14} className="zbSpin" style={{ color: "#a855f7", flexShrink: 0 }} />
                    ) : (
                      <Bot
                        size={14}
                        style={{
                          color:
                            sa.status === "error"
                              ? "var(--danger, #ef4444)"
                              : sa.status === "stopped"
                                ? "var(--ink-muted)"
                                : "#a855f7",
                          flexShrink: 0,
                        }}
                      />
                    )}
                    <h3 className="zbSubAgentTitle">{sa.name}</h3>
                    <span className={`zbSubAgentChipState zbSubAgentChipState--${sa.status}`}>
                      {sa.status === "running"
                        ? "Running"
                        : sa.status === "stopped"
                          ? "Stopped"
                          : sa.status === "error"
                            ? "Error"
                            : "Done"}
                    </span>
                  </div>
                  {sa.name.toLowerCase() !== sa.id.toLowerCase() ? (
                    <code className="zbSubAgentId" title="Exact agent ID used by ask_agent">
                      {sa.id}
                    </code>
                  ) : null}
                </div>
                <div className="zbSubAgentMetaLine">
                  <span>{sa.modelId}</span>
                  {sa.reasoningEffort ? (
                    <>
                      <span>·</span>
                      <span>Reasoning: {sa.reasoningEffort}</span>
                    </>
                  ) : null}
                  {sa.permissionLevel ? (
                    <>
                      <span>·</span>
                      <span>Permission: {sa.permissionLevel}</span>
                    </>
                  ) : null}
                  {durLabel ? (
                    <>
                      <span>·</span>
                      <span>{durLabel}</span>
                    </>
                  ) : null}
                </div>
              </div>

              <div className="zbSubAgentStream">
                <div className="zbSubAgentBlock">
                  <div className="zbSubAgentBlockLabel">
                    <span>Main Agent → {sa.name}</span>
                    {sa.startedAt ? <span className="zbSubAgentTime">{sa.startedAt}</span> : null}
                  </div>
                  <div className="zbSubAgentPromptBubble">{sa.question}</div>
                </div>

                {sa.steps.length > 0 ? (
                  <details className="zbSubAgentSysDetails" open={sa.status === "running"}>
                    <summary className="zbSubAgentSysSummary">
                      {sa.steps.length} {sa.steps.length === 1 ? "tool call" : "tool calls"}
                    </summary>
                    <div className="zbSubAgentStepList">
                      {sa.steps.map((st) => (
                        <div key={st.id} className="zbSubAgentStepRow">
                          <span className="zbSubAgentStepLabel">{st.label}</span>
                          {st.detail ? <span className="zbSubAgentStepDetail">{st.detail}</span> : null}
                        </div>
                      ))}
                    </div>
                  </details>
                ) : null}

                {timelineMsgs.map((tm) =>
                  tm.role === "ask_agent" ? (
                    <div key={tm.id} className="zbSubAgentAskCard">
                      <div className="zbSubAgentAskHead">
                        <span className="zbSubAgentAskRoute">
                          <span className="zbSubAgentAskBadge">Agent msg</span>
                          <span>
                            {tm.author}
                            {tm.fromId && tm.fromId.toLowerCase() !== tm.author.toLowerCase() ? ` (${tm.fromId})` : ""} →{" "}
                            {tm.to || "Agent"}
                            {tm.toId && tm.toId.toLowerCase() !== (tm.to || "").toLowerCase() ? ` (${tm.toId})` : ""}
                          </span>
                        </span>
                        <span style={{ display: "inline-flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
                          {tm.modelId ? (
                            <span className="zbBtwMeta">{tm.modelId.replace(/^models\//i, "").slice(0, 26)}</span>
                          ) : null}
                          {tm.timestamp ? <span className="zbSubAgentTime">{tm.timestamp}</span> : null}
                        </span>
                      </div>
                      <div className="zbSubAgentAskMsg">{renderInlineSpans(tm.text)}</div>
                      {tm.reply ? (
                        <div className="zbSubAgentAskReply">{renderInlineSpans(tm.reply)}</div>
                      ) : null}
                    </div>
                  ) : (
                    <div key={tm.id} className="zbSubAgentBlock">
                      <div className="zbSubAgentBlockLabel">
                        <span>{tm.author || sa.name}</span>
                        {tm.timestamp ? <span className="zbSubAgentTime">{tm.timestamp}</span> : null}
                      </div>
                      <ChatContentRenderer
                        text={tm.text}
                        onOpenCanvas={onUpdateCanvasArtifact}
                        onOpenFile={(fp) => {
                          const fileName = fp.split(/[\\/]/).filter(Boolean).pop() || fp;
                          openFileInTab(fp, fileName);
                        }}
                      />
                    </div>
                  ),
                )}

                {!hasAssistantMsg && sa.reply ? (
                  <div className="zbSubAgentBlock">
                    <div className="zbSubAgentBlockLabel">
                      <span>{sa.name}</span>
                      {sa.finishedAt ? <span className="zbSubAgentTime">{sa.finishedAt}</span> : null}
                    </div>
                    <ChatContentRenderer
                      text={sa.reply}
                      onOpenCanvas={onUpdateCanvasArtifact}
                      onOpenFile={(fp) => {
                        const fileName = fp.split(/[\\/]/).filter(Boolean).pop() || fp;
                        openFileInTab(fp, fileName);
                      }}
                    />
                  </div>
                ) : !hasAssistantMsg && sa.status === "running" ? (
                  <div className="zbSubAgentWorking">
                    <Loader2 size={13} className="zbSpin" style={{ color: "#a855f7" }} />
                    <span>{sa.name} is working…</span>
                  </div>
                ) : !hasAssistantMsg && sa.status === "stopped" ? (
                  <div className="zbSubAgentWorking">
                    {sa.emoji ? (
                      <span className="zbAgentEmoji zbAgentEmoji--sm" aria-hidden="true">
                        {sa.emoji}
                      </span>
                    ) : (
                      <Bot size={13} style={{ color: "var(--ink-muted)" }} />
                    )}
                    <span>{sa.name} was stopped by Main Agent.</span>
                  </div>
                ) : null}

                {sa.error ? <div className="zbSubAgentError">{sa.error}</div> : null}
              </div>
            </section>
          );
        })() : null}
    </>
  );
}
