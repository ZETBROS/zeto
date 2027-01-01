import type { Dispatch, MutableRefObject, PointerEvent, RefObject, SetStateAction } from "react";
import {
  CheckCircle2,
  LayoutGrid,
  Loader2,
  Maximize2,
  Minus,
  Plus,
  Redo2,
  Undo2,
  X,
  XCircle,
} from "lucide-react";
import type { WorkflowNodeRun, WorkflowRecord } from "../../lib/api";
import {
  NODE_H,
  NODE_SPECS,
  NODE_W,
  SPEC_MAP,
  bezierPath,
  portCoords,
  summarizeNode,
  type DragState,
  type LiveNodeStateMap,
  type NodeSpec,
  type WirePreviewState,
} from "./workflowSpecs";

export function WorkflowCanvas({
  draft,
  canvasRef,
  dragRef,
  undoStackRef,
  redoStackRef,
  handleUndo,
  handleRedo,
  handleAutoLayout,
  handleCanvasPointerMove,
  handleCanvasPointerUp,
  toCanvasCoords,
  finishWireTo,
  fitCanvas,
  zoom,
  setZoom,
  pan,
  paletteOpen,
  setPaletteOpen,
  paletteQuery,
  setPaletteQuery,
  filteredPaletteSpecs,
  addNodeFromPalette,
  selectedNodeId,
  setSelectedNodeId,
  wirePreview,
  setWirePreview,
  deleteEdge,
  running,
  liveRunningIds,
  liveNodeStates,
  lastRunByNode,
}: {
  readonly draft: WorkflowRecord;
  readonly canvasRef: RefObject<HTMLDivElement | null>;
  readonly dragRef: MutableRefObject<DragState>;
  readonly undoStackRef: MutableRefObject<WorkflowRecord[]>;
  readonly redoStackRef: MutableRefObject<WorkflowRecord[]>;
  readonly handleUndo: () => void;
  readonly handleRedo: () => void;
  readonly handleAutoLayout: () => void;
  readonly handleCanvasPointerMove: (e: PointerEvent) => void;
  readonly handleCanvasPointerUp: () => void;
  readonly toCanvasCoords: (clientX: number, clientY: number) => { readonly x: number; readonly y: number };
  readonly finishWireTo: (targetId: string) => void;
  readonly fitCanvas: () => void;
  readonly zoom: number;
  readonly setZoom: Dispatch<SetStateAction<number>>;
  readonly pan: { readonly x: number; readonly y: number };
  readonly paletteOpen: boolean;
  readonly setPaletteOpen: Dispatch<SetStateAction<boolean>>;
  readonly paletteQuery: string;
  readonly setPaletteQuery: Dispatch<SetStateAction<string>>;
  readonly filteredPaletteSpecs: readonly NodeSpec[];
  readonly addNodeFromPalette: (spec: NodeSpec) => void;
  readonly selectedNodeId: string | null;
  readonly setSelectedNodeId: Dispatch<SetStateAction<string | null>>;
  readonly wirePreview: WirePreviewState | null;
  readonly setWirePreview: Dispatch<SetStateAction<WirePreviewState | null>>;
  readonly deleteEdge: (edgeId: string) => void;
  readonly running: boolean;
  readonly liveRunningIds: ReadonlySet<string>;
  readonly liveNodeStates: LiveNodeStateMap;
  readonly lastRunByNode: ReadonlyMap<string, WorkflowNodeRun>;
}) {
  return (
    <>
                {/* DOT-GRID CANVAS */}
                <div
                  ref={canvasRef}
                  className="zbFlowCanvas"
                  onPointerDown={(e) => {
                    if (e.target === e.currentTarget || (e.target as HTMLElement).dataset.canvasBg === "true") {
                      setSelectedNodeId(null);
                      setPaletteOpen(false);
                      dragRef.current = {
                        kind: "pan",
                        startX: e.clientX,
                        startY: e.clientY,
                        origPanX: pan.x,
                        origPanY: pan.y,
                      };
                    }
                  }}
                  onPointerMove={handleCanvasPointerMove}
                  onPointerUp={handleCanvasPointerUp}
                  onPointerLeave={handleCanvasPointerUp}
                  onWheel={(e) => {
                    if (e.ctrlKey || e.metaKey) {
                      e.preventDefault();
                      setZoom((z) =>
                        Number(Math.min(1.5, Math.max(0.5, z + (e.deltaY < 0 ? 0.08 : -0.08))).toFixed(2)),
                      );
                    }
                  }}
                >
                  {/* Floating Node Palette */}
                  {paletteOpen ? (
                    <div className="zbFlowPalette" role="dialog" aria-label="Add workflow node">
                      <div className="zbFlowPaletteHead">
                        <span>Add a node</span>
                        <button
                          type="button"
                          className="zbFlowMiniIcon"
                          onClick={() => setPaletteOpen(false)}
                        >
                          <X size={13} />
                        </button>
                      </div>
                      <input
                        type="text"
                        className="zbFlowPaletteSearch"
                        placeholder="Search triggers, AI, HTTP, IF…"
                        autoFocus
                        value={paletteQuery}
                        onChange={(e) => setPaletteQuery(e.target.value)}
                      />
                      <div className="zbFlowPaletteList">
                        {(["trigger", "ai", "action", "logic"] as const).map((cat) => {
                          const group = filteredPaletteSpecs.filter((s) => s.category === cat);
                          if (group.length === 0) return null;
                          const label =
                            cat === "trigger"
                              ? "Triggers"
                              : cat === "ai"
                                ? "AI"
                                : cat === "action"
                                  ? "Actions"
                                  : "Logic & Flow";
                          return (
                            <div key={cat} className="zbFlowPalGroup">
                              <div className="zbFlowPalCat">{label}</div>
                              {group.map((spec) => {
                                const Icon = spec.icon;
                                return (
                                  <button
                                    key={spec.type}
                                    type="button"
                                    className="zbFlowPalItem"
                                    onClick={() => addNodeFromPalette(spec)}
                                  >
                                    <span
                                      className="zbFlowPalIcon"
                                      style={{ color: spec.accent, background: `${spec.accent}1f` }}
                                    >
                                      <Icon size={14} />
                                    </span>
                                    <span className="zbFlowPalText">
                                      <strong>{spec.label}</strong>
                                      <span>{spec.short}</span>
                                    </span>
                                  </button>
                                );
                              })}
                            </div>
                          );
                        })}
                      </div>
                    </div>
                  ) : null}

                  {/* Zoom & Layout Controls */}
                  <div className="zbFlowZoomBar">
                    <button
                      type="button"
                      className="zbFlowMiniIcon"
                      title="Undo (Ctrl+Z)"
                      disabled={undoStackRef.current.length === 0}
                      onClick={handleUndo}
                    >
                      <Undo2 size={12.5} />
                    </button>
                    <button
                      type="button"
                      className="zbFlowMiniIcon"
                      title="Redo (Ctrl+Shift+Z)"
                      disabled={redoStackRef.current.length === 0}
                      onClick={handleRedo}
                    >
                      <Redo2 size={12.5} />
                    </button>
                    <button
                      type="button"
                      className="zbFlowMiniIcon"
                      title="Auto-layout nodes"
                      onClick={handleAutoLayout}
                    >
                      <LayoutGrid size={12.5} />
                    </button>
                    <button
                      type="button"
                      className="zbFlowMiniIcon"
                      title="Zoom out"
                      onClick={() => setZoom((z) => Number(Math.max(0.5, z - 0.1).toFixed(2)))}
                    >
                      <Minus size={13} />
                    </button>
                    <span>{Math.round(zoom * 100)}%</span>
                    <button
                      type="button"
                      className="zbFlowMiniIcon"
                      title="Zoom in"
                      onClick={() => setZoom((z) => Number(Math.min(1.5, z + 0.1).toFixed(2)))}
                    >
                      <Plus size={13} />
                    </button>
                    <button
                      type="button"
                      className="zbFlowMiniIcon"
                      title="Fit to screen"
                      onClick={fitCanvas}
                    >
                      <Maximize2 size={12.5} />
                    </button>
                  </div>

                  {/* Transformed Graph Plane */}
                  <div
                    className="zbFlowPlane"
                    data-canvas-bg="true"
                    style={{
                      transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
                      transformOrigin: "0 0",
                    }}
                  >
                    <svg className="zbFlowEdgesSvg" width="4000" height="3000">
                      <defs>
                        <marker
                          id="zbFlowArrow"
                          viewBox="0 0 10 10"
                          refX="8"
                          refY="5"
                          markerWidth="6"
                          markerHeight="6"
                          orient="auto-start-reverse"
                        >
                          <path d="M 0 1 L 9 5 L 0 9 z" fill="var(--ink-muted)" />
                        </marker>
                      </defs>
                      {draft.edges.map((edge) => {
                        const src = draft.nodes.find((n) => n.id === edge.source);
                        const dst = draft.nodes.find((n) => n.id === edge.target);
                        if (!src || !dst) return null;
                        const p1 = portCoords(src, "out", edge.sourcePort);
                        const p2 = portCoords(dst, "in");
                        const mx = (p1.x + p2.x) / 2;
                        const my = (p1.y + p2.y) / 2;
                        const stroke =
                          edge.sourcePort === "true"
                            ? "#10b981"
                            : edge.sourcePort === "false" || edge.sourcePort === "error"
                              ? "#f43f5e"
                              : edge.sourcePort === "case1" ||
                                  edge.sourcePort === "case2" ||
                                  edge.sourcePort === "case3"
                                ? "#8b5cf6"
                                : "var(--border-strong)";
                        return (
                          <g key={edge.id} className="zbFlowEdgeGroup">
                            <path
                              d={bezierPath(p1.x, p1.y, p2.x, p2.y)}
                              fill="none"
                              stroke="transparent"
                              strokeWidth={14}
                              style={{ pointerEvents: "stroke", cursor: "pointer" }}
                              onClick={() => deleteEdge(edge.id)}
                            />
                            <path
                              d={bezierPath(p1.x, p1.y, p2.x, p2.y)}
                              fill="none"
                              stroke={stroke}
                              strokeWidth={2.2}
                              strokeDasharray={edge.sourcePort === "error" ? "5 4" : undefined}
                              markerEnd="url(#zbFlowArrow)"
                              className="zbFlowEdgePath"
                            />
                            <g
                              className="zbFlowEdgeDel"
                              transform={`translate(${mx}, ${my})`}
                              onClick={(e) => {
                                e.stopPropagation();
                                deleteEdge(edge.id);
                              }}
                            >
                              <circle r="9" fill="var(--bg-surface)" stroke="var(--border-strong)" />
                              <text
                                textAnchor="middle"
                                dominantBaseline="central"
                                fontSize="11"
                                fill="var(--ink-secondary)"
                              >
                                ×
                              </text>
                            </g>
                          </g>
                        );
                      })}
                      {wirePreview ? (() => {
                        const src = draft.nodes.find((n) => n.id === wirePreview.sourceId);
                        if (!src) return null;
                        const p1 = portCoords(src, "out", wirePreview.sourcePort);
                        return (
                          <path
                            d={bezierPath(p1.x, p1.y, wirePreview.curX, wirePreview.curY)}
                            fill="none"
                            stroke="var(--accent)"
                            strokeWidth={2}
                            strokeDasharray="5 4"
                          />
                        );
                      })() : null}
                    </svg>

                    {draft.nodes.map((node) => {
                      const spec = SPEC_MAP.get(node.type) ?? NODE_SPECS[0];
                      const Icon = spec.icon;
                      const isSel = selectedNodeId === node.id;
                      const run = lastRunByNode.get(node.id);
                      const live = draft ? liveNodeStates[draft.id]?.[node.id] : undefined;
                      const liveActive = running || (draft ? liveRunningIds.has(draft.id) : false);
                      const dispStatus = liveActive ? live?.status ?? run?.status : run?.status;
                      const dispDuration = liveActive ? live?.durationMs ?? run?.durationMs : run?.durationMs;
                      const dispError = liveActive ? live?.error ?? run?.error : run?.error;
                      const isTrig = node.type.startsWith("trigger_");
                      return (
                        <div
                          key={node.id}
                          className={`zbFlowNode${isSel ? " zbFlowNode--selected" : ""}${dispStatus ? ` zbFlowNode--${dispStatus}` : ""}`}
                          style={{
                            left: node.x,
                            top: node.y,
                            width: NODE_W,
                            height: NODE_H,
                          }}
                          onPointerDown={(e) => {
                            if ((e.target as HTMLElement).dataset.port) return;
                            e.stopPropagation();
                            setSelectedNodeId(node.id);
                            dragRef.current = {
                              kind: "node",
                              nodeId: node.id,
                              startX: e.clientX,
                              startY: e.clientY,
                              origX: node.x,
                              origY: node.y,
                            };
                          }}
                        >
                          <div
                            className="zbFlowNodeAccent"
                            style={{ background: spec.accent }}
                          />

                          {/* Left input port */}
                          {!isTrig ? (
                            <span
                              data-port="in"
                              className="zbFlowPort zbFlowPort--in"
                              title="Drop connection here"
                              onPointerUp={(e) => {
                                e.stopPropagation();
                                finishWireTo(node.id);
                              }}
                            />
                          ) : null}

                          <div className="zbFlowNodeBody">
                            <span
                              className="zbFlowNodeIcon"
                              style={{ color: spec.accent, background: `${spec.accent}1e` }}
                            >
                              <Icon size={15} />
                            </span>
                            <div className="zbFlowNodeText">
                              <div className="zbFlowNodeTitle">{node.label}</div>
                              <div className="zbFlowNodeSub">{summarizeNode(node)}</div>
                            </div>
                          </div>

                          {/* Status pill from live or last execution */}
                          {dispStatus ? (
                            <span
                              className={`zbFlowNodeStatus zbFlowNodeStatus--${dispStatus}`}
                              title={`${dispStatus}${typeof dispDuration === "number" ? ` · ${dispDuration}ms` : ""}${dispError ? `\n${dispError}` : ""}`}
                            >
                              {dispStatus === "running" ? (
                                <Loader2 size={11} className="zbSpin" />
                              ) : dispStatus === "success" ? (
                                <CheckCircle2 size={12} />
                              ) : (
                                <XCircle size={12} />
                              )}
                            </span>
                          ) : null}

                          {/* Right output port(s) */}
                          {node.type === "switch" ? (
                            <>
                              {(
                                [
                                  { port: "case1" as const, tag: "1", top: "20%", title: "Case 1 branch" },
                                  { port: "case2" as const, tag: "2", top: "40%", title: "Case 2 branch" },
                                  { port: "case3" as const, tag: "3", top: "60%", title: "Case 3 branch" },
                                  { port: "default" as const, tag: "D", top: "80%", title: "Default branch" },
                                ] as const
                              ).map((sp) => (
                                <span
                                  key={sp.port}
                                  data-port={sp.port}
                                  className="zbFlowPort zbFlowPort--out"
                                  style={{
                                    top: sp.top,
                                    borderColor: sp.port === "default" ? "var(--ink-muted)" : "#8b5cf6",
                                  }}
                                  title={`${sp.title} (drag to connect)`}
                                  onPointerDown={(e) => {
                                    e.stopPropagation();
                                    const pt = toCanvasCoords(e.clientX, e.clientY);
                                    dragRef.current = {
                                      kind: "wire",
                                      sourceId: node.id,
                                      sourcePort: sp.port,
                                      curX: pt.x,
                                      curY: pt.y,
                                    };
                                    setWirePreview({
                                      sourceId: node.id,
                                      sourcePort: sp.port,
                                      curX: pt.x,
                                      curY: pt.y,
                                    });
                                  }}
                                >
                                  <em className="zbFlowPortTag">{sp.tag}</em>
                                </span>
                              ))}
                            </>
                          ) : node.type === "if_condition" ? (
                            <>
                              <span
                                data-port="true"
                                className="zbFlowPort zbFlowPort--out zbFlowPort--true"
                                title="True branch (drag to connect)"
                                onPointerDown={(e) => {
                                  e.stopPropagation();
                                  const pt = toCanvasCoords(e.clientX, e.clientY);
                                  dragRef.current = {
                                    kind: "wire",
                                    sourceId: node.id,
                                    sourcePort: "true",
                                    curX: pt.x,
                                    curY: pt.y,
                                  };
                                  setWirePreview({
                                    sourceId: node.id,
                                    sourcePort: "true",
                                    curX: pt.x,
                                    curY: pt.y,
                                  });
                                }}
                              >
                                <em className="zbFlowPortTag">T</em>
                              </span>
                              <span
                                data-port="false"
                                className="zbFlowPort zbFlowPort--out zbFlowPort--false"
                                title="False branch (drag to connect)"
                                onPointerDown={(e) => {
                                  e.stopPropagation();
                                  const pt = toCanvasCoords(e.clientX, e.clientY);
                                  dragRef.current = {
                                    kind: "wire",
                                    sourceId: node.id,
                                    sourcePort: "false",
                                    curX: pt.x,
                                    curY: pt.y,
                                  };
                                  setWirePreview({
                                    sourceId: node.id,
                                    sourcePort: "false",
                                    curX: pt.x,
                                    curY: pt.y,
                                  });
                                }}
                              >
                                <em className="zbFlowPortTag">F</em>
                              </span>
                            </>
                          ) : (
                            <>
                              <span
                                data-port="out"
                                className="zbFlowPort zbFlowPort--out"
                                style={
                                  !isTrig && node.config?.onError === "branch"
                                    ? { top: "38%" }
                                    : undefined
                                }
                                title="Drag to connect to another node"
                                onPointerDown={(e) => {
                                  e.stopPropagation();
                                  const pt = toCanvasCoords(e.clientX, e.clientY);
                                  dragRef.current = {
                                    kind: "wire",
                                    sourceId: node.id,
                                    sourcePort: "out",
                                    curX: pt.x,
                                    curY: pt.y,
                                  };
                                  setWirePreview({
                                    sourceId: node.id,
                                    sourcePort: "out",
                                    curX: pt.x,
                                    curY: pt.y,
                                  });
                                }}
                              />
                              {!isTrig && node.config?.onError === "branch" ? (
                                <span
                                  data-port="error"
                                  className="zbFlowPort zbFlowPort--out zbFlowPort--error"
                                  title="Error branch (runs when node fails after retries)"
                                  onPointerDown={(e) => {
                                    e.stopPropagation();
                                    const pt = toCanvasCoords(e.clientX, e.clientY);
                                    dragRef.current = {
                                      kind: "wire",
                                      sourceId: node.id,
                                      sourcePort: "error",
                                      curX: pt.x,
                                      curY: pt.y,
                                    };
                                    setWirePreview({
                                      sourceId: node.id,
                                      sourcePort: "error",
                                      curX: pt.x,
                                      curY: pt.y,
                                    });
                                  }}
                                >
                                  <em className="zbFlowPortTag">E</em>
                                </span>
                              ) : null}
                            </>
                          )}
                        </div>
                      );
                    })}
                  </div>
                </div>
    </>
  );
}
