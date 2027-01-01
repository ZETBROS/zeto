import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent } from "react";
import { ChevronDown, ChevronRight, Maximize2, Minimize2, Minus, Plus, RotateCcw, User } from "lucide-react";
import type { ModelCapabilityItem } from "../../types";
import {
  formatModelLabel,
  TIER_LABELS,
  type OrgNode,
} from "./orgModel";

export interface OrgNodeAnchor {
  readonly rectLeft: number;
  readonly rectTop: number;
  readonly rectRight: number;
  readonly rectBottom: number;
  readonly clientX: number;
  readonly clientY: number;
}

const ZOOM_MIN = 0.4;
const ZOOM_MAX = 1.8;
const ZOOM_STEP = 0.1;

function clampZoom(z: number): number {
  return Math.round(Math.max(ZOOM_MIN, Math.min(ZOOM_MAX, z)) * 100) / 100;
}

interface OrgTreeBranchProps {
  readonly node: OrgNode;
  readonly childrenByParent: ReadonlyMap<string, readonly OrgNode[]>;
  readonly selectedId: string | null;
  readonly collapsedIds: ReadonlySet<string>;
  readonly modelCapabilities: readonly ModelCapabilityItem[];
  readonly onSelect: (id: string, anchor: OrgNodeAnchor) => void;
  readonly onToggleCollapse: (id: string) => void;
}

function OrgTreeBranch({
  node,
  childrenByParent,
  selectedId,
  collapsedIds,
  modelCapabilities,
  onSelect,
  onToggleCollapse,
}: OrgTreeBranchProps) {
  const children = childrenByParent.get(node.id) ?? [];
  const hasChildren = children.length > 0;
  const isCollapsed = collapsedIds.has(node.id);
  const isSelected = node.id === selectedId;
  const isRoot = node.parentId === null;
  const modelLabel = formatModelLabel(node.modelId, modelCapabilities);
  const empName = node.employeeName?.trim() ?? "";

  return (
    <li className="zbOrgBranch">
      <div className="zbOrgNodeWrap">
        <button
          type="button"
          className={`zbOrgCard${isRoot ? " zbOrgCard--executive" : ""}${
            isSelected ? " zbOrgCard--selected" : ""
          }`}
          onClick={(e) => {
            const rect = e.currentTarget.getBoundingClientRect();
            onSelect(node.id, {
              rectLeft: rect.left,
              rectTop: rect.top,
              rectRight: rect.right,
              rectBottom: rect.bottom,
              clientX: e.clientX,
              clientY: e.clientY,
            });
          }}
          aria-pressed={isSelected}
        >
          <div className="zbOrgCardTop">
            <span className={`zbOrgTierBadge zbOrgTierBadge--${node.tier}`}>
              {TIER_LABELS[node.tier]}
            </span>
            {node.permissionLevel !== "standard" ? (
              <span
                className="zbOrgPermDot"
                title={`Permission: ${node.permissionLevel}`}
              >
                {node.permissionLevel}
              </span>
            ) : null}
          </div>
          <div className="zbOrgCardTitle" title={node.title}>
            {node.title || "Untitled role"}
          </div>
          {empName ? (
            <div className="zbOrgCardEmployee" title={`Employee: ${empName}`}>
              {empName}
            </div>
          ) : null}
          {isRoot ? <div className="zbOrgReportsTo">Reports to: You</div> : null}
          {node.role ? (
            <div className="zbOrgCardRole" title={node.role}>
              {node.role}
            </div>
          ) : null}
          <div className="zbOrgCardMeta">
            <span
              className={`zbOrgModelChip${
                node.modelId ? "" : " zbOrgModelChip--unassigned"
              }`}
              title={node.modelId || "No model assigned"}
            >
              {modelLabel}
              {node.modelId && node.reasoning ? ` · ${node.reasoning}` : ""}
            </span>
          </div>
        </button>

        {hasChildren ? (
          <button
            type="button"
            className="zbOrgCollapseBtn"
            onClick={(e) => {
              e.stopPropagation();
              onToggleCollapse(node.id);
            }}
            aria-expanded={!isCollapsed}
            aria-label={`${isCollapsed ? "Expand" : "Collapse"} reports for ${node.title}`}
            title={`${isCollapsed ? "Expand" : "Collapse"} (${children.length})`}
          >
            {isCollapsed ? <ChevronRight size={12} /> : <ChevronDown size={12} />}
          </button>
        ) : null}
      </div>

      {hasChildren && isCollapsed ? (
        <div className="zbOrgCollapsedCount">
          {children.length} direct {children.length === 1 ? "report" : "reports"}
        </div>
      ) : null}

      {hasChildren && !isCollapsed ? (
        <ul className="zbOrgList">
          {children.map((child) => (
            <OrgTreeBranch
              key={child.id}
              node={child}
              childrenByParent={childrenByParent}
              selectedId={selectedId}
              collapsedIds={collapsedIds}
              modelCapabilities={modelCapabilities}
              onSelect={onSelect}
              onToggleCollapse={onToggleCollapse}
            />
          ))}
        </ul>
      ) : null}
    </li>
  );
}

export function OrgTree({
  nodes,
  selectedId,
  modelCapabilities,
  onSelect,
  onViewportInteract,
  isFullscreen = false,
  onToggleFullscreen,
}: {
  readonly nodes: readonly OrgNode[];
  readonly selectedId: string | null;
  readonly modelCapabilities: readonly ModelCapabilityItem[];
  readonly onSelect: (id: string, anchor: OrgNodeAnchor) => void;
  readonly onViewportInteract?: () => void;
  readonly isFullscreen?: boolean;
  readonly onToggleFullscreen?: () => void;
}) {
  const [collapsedIds, setCollapsedIds] = useState<Set<string>>(() => new Set());
  const [zoom, setZoom] = useState<number>(1);
  const [pan, setPan] = useState<{ x: number; y: number }>({ x: 0, y: 0 });
  const [isDragging, setIsDragging] = useState<boolean>(false);

  const viewportRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLDivElement | null>(null);
  const didAutoFitRef = useRef<boolean>(false);
  const dragRef = useRef<{
    pointerId: number;
    startX: number;
    startY: number;
    origX: number;
    origY: number;
  } | null>(null);

  const { root, childrenByParent } = useMemo(() => {
    const map = new Map<string, OrgNode[]>();
    let foundRoot: OrgNode | undefined;
    for (const node of nodes) {
      if (node.parentId === null) {
        foundRoot = node;
      } else {
        const list = map.get(node.parentId) ?? [];
        list.push(node);
        map.set(node.parentId, list);
      }
    }
    return { root: foundRoot, childrenByParent: map };
  }, [nodes]);

  const handleFit = useCallback(() => {
    const vp = viewportRef.current;
    const cv = canvasRef.current;
    if (!vp || !cv) return;
    const vw = vp.clientWidth;
    const vh = vp.clientHeight;
    const cw = cv.offsetWidth;
    const ch = cv.offsetHeight;
    if (cw <= 0 || ch <= 0 || vw <= 0 || vh <= 0) return;
    // Account for .zbOrgTreeStage padding (56px top + 40px bottom = 96px, 24px*2 sides = 48px).
    const fitScale = Math.min((vw - 48) / cw, (vh - 96) / ch, 1.0);
    setZoom(clampZoom(fitScale));
    setPan({ x: 0, y: 0 });
  }, []);

  useEffect(() => {
    if (!root || didAutoFitRef.current) return;
    const raf = window.requestAnimationFrame(() => {
      didAutoFitRef.current = true;
      handleFit();
    });
    return () => window.cancelAnimationFrame(raf);
  }, [root, handleFit]);

  const handleReset = useCallback(() => {
    onViewportInteract?.();
    setZoom(1);
    setPan({ x: 0, y: 0 });
  }, [onViewportInteract]);

  useEffect(() => {
    const vp = viewportRef.current;
    if (!vp) return;
    function onWheel(e: WheelEvent) {
      if (e.deltaY === 0) return;
      e.preventDefault();
      onViewportInteract?.();
      const delta = e.deltaY < 0 ? ZOOM_STEP : -ZOOM_STEP;
      setZoom((prev) => clampZoom(prev + delta));
    }
    vp.addEventListener("wheel", onWheel, { passive: false });
    return () => vp.removeEventListener("wheel", onWheel);
  }, [onViewportInteract]);

  function handlePointerDown(e: PointerEvent<HTMLDivElement>) {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest(".zbOrgCard, .zbOrgCollapseBtn, .zbOrgZoomBar, button, input, textarea, select")) {
      return;
    }
    onViewportInteract?.();
    dragRef.current = {
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      origX: pan.x,
      origY: pan.y,
    };
    setIsDragging(true);
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      // ignore if capture unavailable
    }
  }

  function handlePointerMove(e: PointerEvent<HTMLDivElement>) {
    const d = dragRef.current;
    if (!d || d.pointerId !== e.pointerId) return;
    const vp = viewportRef.current;
    const cv = canvasRef.current;
    const maxPanX = vp && cv ? Math.max(400, (cv.offsetWidth * zoom + vp.clientWidth) * 0.5) : 1200;
    const maxPanY = vp && cv ? Math.max(300, (cv.offsetHeight * zoom + vp.clientHeight) * 0.5) : 900;
    const nx = d.origX + (e.clientX - d.startX);
    const ny = d.origY + (e.clientY - d.startY);
    setPan({
      x: Math.max(-maxPanX, Math.min(maxPanX, nx)),
      y: Math.max(-maxPanY, Math.min(maxPanY, ny)),
    });
  }

  function handlePointerUp(e: PointerEvent<HTMLDivElement>) {
    const d = dragRef.current;
    if (!d || d.pointerId !== e.pointerId) return;
    dragRef.current = null;
    setIsDragging(false);
    try {
      e.currentTarget.releasePointerCapture(e.pointerId);
    } catch {
      // ignore
    }
  }

  function handleToggleCollapse(id: string) {
    setCollapsedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  }

  if (!root) {
    return (
      <div className="zbOrgEmptyState">
        <div>No root executive node found. Reset to template to restore the chart.</div>
      </div>
    );
  }

  return (
    <div
      ref={viewportRef}
      className={`zbOrgTreeViewport${isDragging ? " zbOrgTreeViewport--dragging" : ""}`}
      role="region"
      aria-label="Organization chart"
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={handlePointerUp}
    >
      <div className="zbOrgZoomBar" role="toolbar" aria-label="Org chart zoom controls">
        <button
          type="button"
          className="zbOrgZoomBtn"
          onClick={() => setZoom((z) => clampZoom(z - ZOOM_STEP))}
          disabled={zoom <= ZOOM_MIN}
          aria-label="Zoom out chart"
          title="Zoom out (Ctrl + Scroll)"
        >
          <Minus size={13} />
        </button>
        <button
          type="button"
          className="zbOrgZoomReadout"
          onClick={() => setZoom(1)}
          title="Reset zoom to 100%"
        >
          {Math.round(zoom * 100)}%
        </button>
        <button
          type="button"
          className="zbOrgZoomBtn"
          onClick={() => setZoom((z) => clampZoom(z + ZOOM_STEP))}
          disabled={zoom >= ZOOM_MAX}
          aria-label="Zoom in chart"
          title="Zoom in (Ctrl + Scroll)"
        >
          <Plus size={13} />
        </button>
        <span className="zbOrgZoomDivider" aria-hidden="true" />
        {onToggleFullscreen ? (
          <button
            type="button"
            className="zbOrgZoomBtn zbOrgZoomBtn--text"
            onClick={() => {
              onViewportInteract?.();
              onToggleFullscreen();
            }}
            aria-label={isFullscreen ? "Exit full screen" : "Open full screen"}
            title={isFullscreen ? "Exit full screen (Esc)" : "Open chart in full screen popup"}
          >
            {isFullscreen ? <Minimize2 size={12} /> : <Maximize2 size={12} />}
            <span>{isFullscreen ? "Exit" : "Full screen"}</span>
          </button>
        ) : null}
        <button
          type="button"
          className="zbOrgZoomBtn zbOrgZoomBtn--text"
          onClick={handleReset}
          title="Reset zoom and pan"
        >
          <RotateCcw size={12} />
          <span>Reset</span>
        </button>
      </div>

      <div className="zbOrgTreeStage">
        <div
          ref={canvasRef}
          className="zbOrgTreeCanvas"
          style={{
            transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
            transformOrigin: "top center",
          }}
        >
          <div className="zbOrgYouCard" aria-label="Operator (You)">
            <User size={14} style={{ color: "var(--accent)" }} />
            <span>You</span>
            <span className="zbOrgYouBadge">Operator</span>
          </div>
          <div className="zbOrgYouConnector" aria-hidden="true" />

          <ul className="zbOrgList zbOrgList--root">
            <OrgTreeBranch
              node={root}
              childrenByParent={childrenByParent}
              selectedId={selectedId}
              collapsedIds={collapsedIds}
              modelCapabilities={modelCapabilities}
              onSelect={onSelect}
              onToggleCollapse={handleToggleCollapse}
            />
          </ul>
        </div>
      </div>

      <div className="zbOrgZoomHint" aria-hidden="true">
        Drag background to pan · Scroll to zoom · Click any role to edit
      </div>
    </div>
  );
}
