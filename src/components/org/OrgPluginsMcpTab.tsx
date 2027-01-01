import { useMemo } from "react";
import { Blocks, Check, ExternalLink, Loader2, Plug, Shield } from "lucide-react";
import type { OrgAvailablePluginMcpItem } from "../../lib/api/apiOrg";
import type { PrimarySection } from "../../types";
import {
  enforcePluginMcpHierarchy,
  TIER_LABELS,
  type OrgNode,
} from "./orgModel";

interface FlatTreeRow {
  readonly node: OrgNode;
  readonly depth: number;
  readonly parentAllowed: readonly string[];
  readonly effectiveIds: readonly string[];
}

function buildHierarchyRows(
  nodes: readonly OrgNode[],
  includedIds: readonly string[],
): FlatTreeRow[] {
  const enforced = enforcePluginMcpHierarchy(nodes, includedIds);
  const byParent = new Map<string, OrgNode[]>();
  const roots: OrgNode[] = [];
  const byId = new Map<string, OrgNode>();

  for (const n of enforced) {
    byId.set(n.id, n);
    if (n.parentId === null) {
      roots.push(n);
    } else {
      const list = byParent.get(n.parentId) ?? [];
      list.push(n);
      byParent.set(n.parentId, list);
    }
  }

  const out: FlatTreeRow[] = [];
  function walk(node: OrgNode, depth: number) {
    const parentAllowed =
      node.parentId === null
        ? includedIds
        : (byId.get(node.parentId)?.pluginMcpIds ?? []);
    out.push({
      node,
      depth,
      parentAllowed,
      effectiveIds: node.pluginMcpIds ?? [],
    });
    for (const child of byParent.get(node.id) ?? []) {
      walk(child, depth + 1);
    }
  }
  for (const root of roots) {
    walk(root, 0);
  }
  return out;
}

function ItemGlyph({ itemKind, size }: { readonly itemKind: "mcp" | "plugin"; readonly size: number }) {
  return itemKind === "mcp" ? (
    <Plug size={size} style={{ color: "var(--accent)", flexShrink: 0 }} />
  ) : (
    <Blocks size={size} style={{ color: "var(--accent)", flexShrink: 0 }} />
  );
}

export function OrgPluginsMcpTab({
  nodes,
  availableItems,
  includedIds,
  saving,
  error,
  onToggleIncluded,
  onSetIncludedIds,
  onToggleNodeItem,
  onSelectSection,
}: {
  readonly nodes: readonly OrgNode[];
  readonly availableItems: readonly OrgAvailablePluginMcpItem[];
  readonly includedIds: readonly string[];
  readonly saving: boolean;
  readonly error: string | null;
  readonly onToggleIncluded: (itemId: string) => void;
  readonly onSetIncludedIds: (nextIds: readonly string[]) => void;
  readonly onToggleNodeItem: (nodeId: string, itemId: string) => void;
  readonly onSelectSection: (next: PrimarySection) => void;
}) {
  const itemById = useMemo(() => {
    const m = new Map<string, OrgAvailablePluginMcpItem>();
    for (const item of availableItems) m.set(item.id, item);
    return m;
  }, [availableItems]);

  const includedSet = useMemo(() => new Set(includedIds), [includedIds]);

  const rows = useMemo(
    () => buildHierarchyRows(nodes, includedIds),
    [nodes, includedIds],
  );

  const allSelected =
    availableItems.length > 0 && includedIds.length >= availableItems.length;

  return (
    <div className="zbOrgTabPane">
      <section className="zbOrgConnCard" aria-label="Include Plugins and MCP servers in My Org">
        <div className="zbOrgConnHead">
          <div>
            <h3 className="zbCardTitle" style={{ margin: 0, display: "flex", alignItems: "center", gap: 7 }}>
              <Plug size={14} style={{ color: "var(--accent)" }} />
              Include Plugins / MCP in My Org
            </h3>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            {saving ? (
              <span className="zbOrgSaveStatus zbOrgSaveStatus--saving">
                <Loader2 size={11} className="zbOrgSpin" />
                Saving…
              </span>
            ) : null}
            {availableItems.length > 0 ? (
              <button
                type="button"
                className="zbBtn"
                disabled={saving}
                style={{ padding: "5px 10px", fontSize: 12 }}
                onClick={() =>
                  onSetIncludedIds(allSelected ? [] : availableItems.map((i) => i.id))
                }
              >
                {allSelected ? "Clear all" : "Select all"}
              </button>
            ) : null}
            <button
              type="button"
              className="zbBtn"
              style={{ padding: "5px 10px", fontSize: 12 }}
              onClick={() => onSelectSection({ kind: "hub", tab: "mcp" })}
            >
              <ExternalLink size={12} />
              <span>Open MCP / Plugins</span>
            </button>
          </div>
        </div>

        {error ? <div className="zbOrgBriefError">{error}</div> : null}

        {availableItems.length === 0 ? (
          <div className="zbOrgConnEmpty">
            No Plugins or MCP servers configured.
          </div>
        ) : (
          <div className="zbOrgConnPoolGrid">
            {availableItems.map((item) => {
              const included = includedSet.has(item.id);
              const kindBadge = item.itemKind === "mcp" ? "MCP" : "Plugin";
              const statusLabel = item.enabled
                ? item.status === "connected"
                  ? "Connected"
                  : item.itemKind === "mcp"
                    ? "Enabled"
                    : "Active"
                : "Disabled";
              return (
                <button
                  key={item.id}
                  type="button"
                  disabled={saving}
                  className={`zbOrgConnPoolItem${included ? " zbOrgConnPoolItem--active" : ""}`}
                  aria-pressed={included}
                  onClick={() => onToggleIncluded(item.id)}
                >
                  <ItemGlyph itemKind={item.itemKind} size={22} />
                  <span className="zbOrgConnPoolMeta">
                    <span className="zbOrgConnPoolName">{item.name}</span>
                    <span className="zbOrgConnPoolSub">
                      {kindBadge} · {item.kind} · {statusLabel}
                    </span>
                  </span>
                  {included ? (
                    <Check size={15} style={{ color: "var(--accent)", flexShrink: 0 }} />
                  ) : null}
                </button>
              );
            })}
          </div>
        )}
      </section>

      <section className="zbOrgConnCard" aria-label="Plugin and MCP access hierarchy">
        <div className="zbOrgConnHead">
          <div>
            <h3 className="zbCardTitle" style={{ margin: 0, display: "flex", alignItems: "center", gap: 7 }}>
              <Shield size={14} style={{ color: "var(--accent)" }} />
              Top-Down Access Delegation
            </h3>
          </div>
        </div>

        {includedIds.length === 0 ? (
          <div className="zbOrgConnEmpty">
            None included yet.
          </div>
        ) : (
          <div className="zbOrgConnTreeList">
            {rows.map(({ node, depth, parentAllowed, effectiveIds }) => {
              const isRoot = node.parentId === null;
              const effSet = new Set(effectiveIds);
              const label = node.employeeName?.trim()
                ? `${node.title || "Untitled"} (${node.employeeName.trim()})`
                : node.title || "Untitled";
              const countText = isRoot
                ? `${includedIds.length} / ${includedIds.length}`
                : `${effectiveIds.length} / ${parentAllowed.length}`;
              return (
                <div
                  key={node.id}
                  className="zbOrgConnRow"
                  style={{ marginLeft: Math.min(depth, 5) * 18 }}
                >
                  <div className="zbOrgConnRowInfo">
                    <span className={`zbOrgTierBadge zbOrgTierBadge--${node.tier}`}>
                      {TIER_LABELS[node.tier]}
                    </span>
                    <strong style={{ fontSize: 13 }}>{label}</strong>
                    <span className="zbOrgAccessCount" title="Granted / available from direct manager">
                      {countText}
                    </span>
                  </div>

                  <div className="zbOrgConnPills">
                    {isRoot ? (
                      includedIds.map((id) => {
                        const item = itemById.get(id);
                        if (!item) return null;
                        return (
                          <span key={id} className="zbOrgConnPill zbOrgConnPill--granted zbOrgConnPill--readonly">
                            <ItemGlyph itemKind={item.itemKind} size={12} />
                            <span>{item.name}</span>
                            <span className="zbOrgAccessTag">{item.itemKind === "mcp" ? "MCP" : "Plugin"}</span>
                          </span>
                        );
                      })
                    ) : parentAllowed.length === 0 ? (
                      <span className="zbMuted" style={{ fontSize: 11.5 }}>
                        No access granted to parent
                      </span>
                    ) : (
                      parentAllowed.map((id) => {
                        const item = itemById.get(id);
                        if (!item) return null;
                        const granted = effSet.has(id);
                        return (
                          <button
                            key={id}
                            type="button"
                            className={`zbOrgConnPill${granted ? " zbOrgConnPill--granted" : ""}`}
                            aria-pressed={granted}
                            onClick={() => onToggleNodeItem(node.id, id)}
                          >
                            <ItemGlyph itemKind={item.itemKind} size={12} />
                            <span>{item.name}</span>
                            <span className="zbOrgAccessTag">{item.itemKind === "mcp" ? "MCP" : "Plugin"}</span>
                            {granted ? <Check size={11.5} style={{ color: "var(--accent)" }} /> : null}
                          </button>
                        );
                      })
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}
