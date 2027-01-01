import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Award, Blocks, Check, MessageSquare, Plug, Plus, Trash2, X } from "lucide-react";
import type { OrgAvailablePluginMcpItem } from "../../lib/api/apiOrg";
import type { ModelCapabilityItem, PermissionLevel } from "../../types";
import { CustomSelect, type CustomSelectOption } from "../CustomSelect";
import {
  getDefaultResponsibilitiesForTier,
  getNodeDepth,
  getParentAllowedPluginMcp,
  isDefaultResponsibility,
  ORG_MAX_DEPTH,
  ORG_MAX_NODES,
  PERMISSION_LEVEL_OPTIONS,
  pickBestReasoning,
  recommendModels,
  TIER_LABELS,
  TIER_ORDER,
  type OrgNode,
  type OrgTier,
} from "./orgModel";
import type { OrgNodeAnchor } from "./OrgTree";

const POPUP_WIDTH = 356;
const VIEWPORT_PAD = 12;

export function OrgNodeEditor({
  node,
  nodes,
  anchor,
  modelCapabilities,
  availableItems = [],
  includedPluginMcpIds = [],
  onChange,
  onToggleNodeItem,
  onAddChild,
  onDelete,
  onClose,
  onChatWithCeo,
}: {
  readonly node: OrgNode | undefined;
  readonly nodes: readonly OrgNode[];
  readonly anchor: OrgNodeAnchor | null;
  readonly modelCapabilities: readonly ModelCapabilityItem[];
  readonly availableItems?: readonly OrgAvailablePluginMcpItem[];
  readonly includedPluginMcpIds?: readonly string[];
  readonly onChange: (nodeId: string, patch: Partial<OrgNode>) => void;
  readonly onToggleNodeItem?: (nodeId: string, itemId: string) => void;
  readonly onAddChild: (parentId: string) => void;
  readonly onDelete: (nodeId: string) => void;
  readonly onClose: () => void;
  readonly onChatWithCeo: () => void;
}) {
  const popupRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<{ top: number; left: number }>({ top: 80, left: 80 });

  const tierOptions: readonly CustomSelectOption[] = useMemo(
    () => TIER_ORDER.map((t) => ({ value: t, label: TIER_LABELS[t] })),
    [],
  );

  const recommended = useMemo(
    () => (node ? recommendModels(node.tier, modelCapabilities) : []),
    [node, modelCapabilities],
  );

  const topPicks = useMemo(() => recommended.slice(0, 3), [recommended]);

  const modelOptions: readonly CustomSelectOption[] = useMemo(() => {
    const base: CustomSelectOption[] = [
      { value: "", label: "Default / Unassigned", hint: "inherit" },
    ];
    for (const m of modelCapabilities) {
      base.push({
        value: m.id,
        label: m.label,
        hint: m.source === "zetbros-cloud" || m.provider === "zetbros" ? "ZetBros" : "API",
      });
    }
    if (node && node.modelId && !modelCapabilities.some((m) => m.id === node.modelId)) {
      base.push({
        value: node.modelId,
        label: node.modelId,
        hint: "custom",
      });
    }
    return base;
  }, [modelCapabilities, node]);

  const selectedModel = useMemo(
    () => (node ? modelCapabilities.find((m) => m.id === node.modelId) : undefined),
    [modelCapabilities, node],
  );

  const reasoningOptions: readonly CustomSelectOption[] = useMemo(() => {
    if (!selectedModel || selectedModel.reasoningLevels.length === 0) {
      return [];
    }
    return selectedModel.reasoningLevels.map((lvl) => ({
      value: lvl.id,
      label: lvl.label,
    }));
  }, [selectedModel]);

  useLayoutEffect(() => {
    if (!node) return;
    function updatePosition() {
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const popupEl = popupRef.current;
      const measuredH = popupEl ? popupEl.offsetHeight : 540;
      const effectiveW = Math.min(POPUP_WIDTH, vw - VIEWPORT_PAD * 2);

      let left: number;
      let top: number;
      if (anchor) {
        left = anchor.rectRight + 12;
        if (left + effectiveW > vw - VIEWPORT_PAD) {
          left = anchor.rectLeft - effectiveW - 12;
        }
        top = anchor.rectTop - 8;
      } else {
        left = Math.round((vw - effectiveW) / 2);
        top = Math.round((vh - measuredH) / 2);
      }

      left = Math.max(VIEWPORT_PAD, Math.min(left, vw - effectiveW - VIEWPORT_PAD));
      top = Math.max(VIEWPORT_PAD, Math.min(top, Math.max(VIEWPORT_PAD, vh - measuredH - VIEWPORT_PAD)));
      setPos({ top, left });
    }
    updatePosition();
    window.addEventListener("resize", updatePosition);
    const el = popupRef.current;
    const ro = typeof ResizeObserver !== "undefined" && el
      ? new ResizeObserver(() => updatePosition())
      : null;
    if (ro && el) ro.observe(el);
    return () => {
      window.removeEventListener("resize", updatePosition);
      ro?.disconnect();
    };
  }, [node?.id, anchor, modelCapabilities.length]);

  useEffect(() => {
    if (!node) return;
    function handleMouseDown(e: MouseEvent) {
      const target = e.target as HTMLElement | null;
      if (!target) return;
      if (popupRef.current?.contains(target)) return;
      if (target.closest(".zbOrgCard")) return;
      onClose();
    }
    function handleKeyDown(e: KeyboardEvent) {
      if (e.key !== "Escape") return;
      if (document.querySelector('[role="listbox"]')) return;
      onClose();
    }
    window.addEventListener("mousedown", handleMouseDown);
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("mousedown", handleMouseDown);
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [node, onClose]);

  if (!node) {
    return null;
  }

  const isRoot = node.parentId === null;
  const parent = isRoot ? undefined : nodes.find((n) => n.id === node.parentId);
  const depth = getNodeDepth(nodes, node.id);
  const canAddChild = depth < ORG_MAX_DEPTH && nodes.length < ORG_MAX_NODES;

  function handleModelSelect(modelId: string) {
    if (!node) return;
    const found = modelCapabilities.find((m) => m.id === modelId);
    const nextReasoning = found ? pickBestReasoning(node.tier, found) : "";
    onChange(node.id, { modelId, reasoning: nextReasoning });
  }

  const popupEl = (
    <div
      ref={popupRef}
      className="zbOrgPopup"
      role="dialog"
      aria-modal="false"
      aria-label={`Edit ${node.title || "role"}`}
      style={{
        top: pos.top,
        left: pos.left,
        width: `min(${POPUP_WIDTH}px, calc(100vw - 24px))`,
      }}
    >
      <div className="zbOrgEditorHead">
        <div style={{ minWidth: 0 }}>
          <h3 className="zbCardTitle zbOrgPopupTitle">{node.title || "Untitled role"}</h3>
          <div className="zbOrgEditorSubtitle">
            {isRoot ? "Reports to: You (Operator)" : `Reports to: ${parent?.title ?? "Unknown"}`}
          </div>
        </div>
        <div className="zbOrgPopupHeadRight">
          <span className={`zbOrgTierBadge zbOrgTierBadge--${node.tier}`}>
            {TIER_LABELS[node.tier]}
          </span>
          <button
            type="button"
            className="zbMiniIconBtn"
            onClick={onClose}
            aria-label="Close popup"
            title="Close (Esc)"
          >
            <X size={14} />
          </button>
        </div>
      </div>

      <div className="zbOrgPopupBody">
        <div className="zbOrgPopupChatRow">
          {isRoot ? (
            <button
              type="button"
              className="zbBtn zbBtn--primary zbOrgPopupCeoBtn"
              onClick={onChatWithCeo}
            >
              <MessageSquare size={13} />
              <span>Chat with CEO</span>
            </button>
          ) : (
            <div className="zbOrgPopupDirectNote">
              Reports through CEO (no direct chat)
            </div>
          )}
        </div>

        <div className="zbField">
          <label className="zbLabel" htmlFor="org-node-employee-name">
            Employee Name
          </label>
          <input
            id="org-node-employee-name"
            className="zbInput"
            value={node.employeeName ?? ""}
            maxLength={200}
            onChange={(e) => onChange(node.id, { employeeName: e.target.value })}
            placeholder="e.g. Alex Rivera"
          />
        </div>

        <div className="zbOrgEditorRow2">
          <div className="zbField">
            <label className="zbLabel" htmlFor="org-node-title">
              Title
            </label>
            <input
              id="org-node-title"
              className="zbInput"
              value={node.title}
              maxLength={200}
              onChange={(e) => onChange(node.id, { title: e.target.value })}
              placeholder="e.g. Engineering Manager"
            />
          </div>

          <div className="zbField">
            <label className="zbLabel" htmlFor="org-node-role">
              Role
            </label>
            <input
              id="org-node-role"
              className="zbInput"
              value={node.role}
              maxLength={200}
              onChange={(e) => onChange(node.id, { role: e.target.value })}
              placeholder="e.g. Tech Lead"
            />
          </div>
        </div>

        <div className="zbOrgEditorRow2">
          <div className="zbField">
            <span className="zbLabel">Tier</span>
            <CustomSelect
              block
              ariaLabel="Role tier"
              value={node.tier}
              options={tierOptions}
              onChange={(val) => {
                const nextTier = val as OrgTier;
                onChange(
                  node.id,
                  isDefaultResponsibility(node.responsibilities)
                    ? { tier: nextTier, responsibilities: getDefaultResponsibilitiesForTier(nextTier) }
                    : { tier: nextTier },
                );
              }}
            />
          </div>

          <div className="zbField">
            <span className="zbLabel">Permission</span>
            <CustomSelect
              block
              alignRight
              ariaLabel="Permission level"
              value={node.permissionLevel}
              options={PERMISSION_LEVEL_OPTIONS}
              onChange={(val) =>
                onChange(node.id, { permissionLevel: val as PermissionLevel })
              }
            />
          </div>
        </div>

        <div className="zbOrgPicksWrap">
          <span className="zbLabel" style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
            <Award size={12} style={{ color: "var(--accent)" }} />
            Best picks
          </span>
          {modelCapabilities.length === 0 ? (
            <div className="zbOrgEmptyHint">
              Add a provider in Settings to get recommendations
            </div>
          ) : (
            <div className="zbOrgPicksList">
              {topPicks.map((model) => {
                const bestReasoning = pickBestReasoning(node.tier, model);
                const isActive = node.modelId === model.id;
                return (
                  <button
                    key={model.id}
                    type="button"
                    className={`zbOrgPickChip${isActive ? " zbOrgPickChip--active" : ""}`}
                    onClick={() =>
                      onChange(node.id, {
                        modelId: model.id,
                        reasoning: bestReasoning,
                      })
                    }
                  >
                    <span className="zbOrgPickLabel">{model.label}</span>
                    <span className="zbOrgPickMeta">
                      {bestReasoning ? bestReasoning : model.provider}
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        <div className="zbOrgEditorRow2">
          <div className="zbField">
            <span className="zbLabel">Model</span>
            <CustomSelect
              block
              openUp
              ariaLabel="Assigned model"
              value={node.modelId}
              options={modelOptions}
              onChange={handleModelSelect}
            />
          </div>

          {reasoningOptions.length > 0 ? (
            <div className="zbField">
              <span className="zbLabel">Reasoning effort</span>
              <CustomSelect
                block
                openUp
                alignRight
                ariaLabel="Reasoning effort"
                value={node.reasoning}
                options={reasoningOptions}
                onChange={(val) => onChange(node.id, { reasoning: val })}
              />
            </div>
          ) : null}
        </div>

        <div className="zbField">
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
            <label className="zbLabel" htmlFor="org-node-resp" style={{ display: "inline-flex", alignItems: "center", gap: 6, margin: 0 }}>
              <span>Responsibilities</span>
              <span className={`zbOrgTierBadge zbOrgTierBadge--${node.tier}`}>
                {TIER_LABELS[node.tier]}
              </span>
            </label>
            {node.responsibilities.trim() !== getDefaultResponsibilitiesForTier(node.tier).trim() ? (
              <button
                type="button"
                className="zbOrgConnPill"
                style={{ padding: "2px 7px", fontSize: 10.5 }}
                onClick={() =>
                  onChange(node.id, {
                    responsibilities: getDefaultResponsibilitiesForTier(node.tier),
                  })
                }
              >
                Use {TIER_LABELS[node.tier]} default
              </button>
            ) : null}
          </div>
          <textarea
            id="org-node-resp"
            className="zbTextarea"
            value={node.responsibilities}
            maxLength={2000}
            rows={3}
            onChange={(e) => onChange(node.id, { responsibilities: e.target.value })}
            placeholder={getDefaultResponsibilitiesForTier(node.tier)}
          />
        </div>

        <div className="zbOrgEditorConnsWrap">
          {(() => {
            const itemById = new Map(availableItems.map((c) => [c.id, c]));
            const allowedIds = getParentAllowedPluginMcp(nodes, node.id, includedPluginMcpIds);
            const curSet = new Set(node.pluginMcpIds ?? []);
            const countLabel = isRoot
              ? `${includedPluginMcpIds.length} / ${includedPluginMcpIds.length}`
              : `${(node.pluginMcpIds ?? []).length} / ${allowedIds.length}`;
            return (
              <>
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 6 }}>
                  <span className="zbLabel" style={{ display: "inline-flex", alignItems: "center", gap: 5, margin: 0 }}>
                    <Plug size={12} style={{ color: "var(--accent)" }} />
                    Plugins / MCP access
                  </span>
                  {includedPluginMcpIds.length > 0 ? (
                    <span className="zbOrgAccessCount">{countLabel}</span>
                  ) : null}
                </div>
                {includedPluginMcpIds.length === 0 ? (
                  <div className="zbOrgEmptyHint">
                    Include Plugins or MCP servers in the Plugins / MCP tab to delegate access.
                  </div>
                ) : isRoot ? (
                  <div className="zbOrgConnPills">
                    {includedPluginMcpIds.map((id) => {
                      const item = itemById.get(id);
                      if (!item) return null;
                      return (
                        <span key={id} className="zbOrgConnPill zbOrgConnPill--granted zbOrgConnPill--readonly">
                          {item.itemKind === "mcp" ? (
                            <Plug size={11} style={{ color: "var(--accent)" }} />
                          ) : (
                            <Blocks size={11} style={{ color: "var(--accent)" }} />
                          )}
                          <span>{item.name}</span>
                        </span>
                      );
                    })}
                  </div>
                ) : allowedIds.length === 0 ? (
                  <div className="zbOrgEmptyHint">
                    Direct parent holds no Plugin / MCP access yet.
                  </div>
                ) : (
                  <div className="zbOrgConnPills">
                    {allowedIds.map((id) => {
                      const item = itemById.get(id);
                      if (!item) return null;
                      const granted = curSet.has(id);
                      return (
                        <button
                          key={id}
                          type="button"
                          className={`zbOrgConnPill${granted ? " zbOrgConnPill--granted" : ""}`}
                          aria-pressed={granted}
                          onClick={() => onToggleNodeItem?.(node.id, id)}
                        >
                          {item.itemKind === "mcp" ? (
                            <Plug size={11} style={{ color: "var(--accent)" }} />
                          ) : (
                            <Blocks size={11} style={{ color: "var(--accent)" }} />
                          )}
                          <span>{item.name}</span>
                          {granted ? <Check size={11} style={{ color: "var(--accent)" }} /> : null}
                        </button>
                      );
                    })}
                  </div>
                )}
              </>
            );
          })()}
        </div>
      </div>

      <div className="zbOrgEditorActions">
        <button
          type="button"
          className="zbBtn"
          disabled={!canAddChild}
          onClick={() => onAddChild(node.id)}
          title={
            canAddChild
              ? "Add a direct report under this role"
              : depth >= ORG_MAX_DEPTH
                ? `Max depth (${ORG_MAX_DEPTH}) reached`
                : `Max nodes (${ORG_MAX_NODES}) reached`
          }
        >
          <Plus size={14} />
          Add report
        </button>

        <button
          type="button"
          className="zbBtn zbBtn--danger"
          disabled={isRoot}
          onClick={() => onDelete(node.id)}
          title={isRoot ? "Root CEO role cannot be deleted" : "Delete this role and its reports"}
        >
          <Trash2 size={14} />
          Delete
        </button>
      </div>
    </div>
  );

  return typeof document !== "undefined" ? createPortal(popupEl, document.body) : popupEl;
}
