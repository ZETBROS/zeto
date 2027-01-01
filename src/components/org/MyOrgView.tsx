import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  AlertCircle,
  Check,
  Loader2,
  Network,
  X,
} from "lucide-react";
import "../../styles/org.css";
import "../../styles/wgo.css";
import "../../styles/org-connectors.css";
import "../../styles/org-chat.css";
import type { ModelCapabilityItem, OrgTab, PrimarySection } from "../../types";
import {
  decideOrgProposal,
  getOrg,
  getOrgPluginsMcp,
  getOrgSettings,
  getOrgWgo,
  saveOrg,
  saveOrgPluginsMcp,
  saveOrgSettings,
  type OrgAvailablePluginMcpItem,
  type OrgProposalItem,
  type OrgSettings,
} from "../../lib/api/apiOrg";
import {
  clampOrgPermission,
  collectSubtreeIds,
  createDefaultOrgTemplate,
  defaultTierForChild,
  enforcePluginMcpHierarchy,
  findRootNode,
  getDefaultResponsibilitiesForTier,
  getNodeDepth,
  makeNodeId,
  ORG_MAX_DEPTH,
  ORG_MAX_NODES,
  updateNodePluginMcpWithCascade,
  type OrgNode,
} from "./orgModel";
import { OrgCeoChatTab } from "./OrgCeoChatTab";
import { OrgRulebookCard } from "./OrgRulebookCard";
import { OrgPluginsMcpTab } from "./OrgPluginsMcpTab";
import { OrgGovernanceBar } from "./OrgGovernanceBar";
import { OrgNodeEditor } from "./OrgNodeEditor";
import { OrgSettingsTab } from "./OrgSettingsTab";
import { OrgTree, type OrgNodeAnchor } from "./OrgTree";

type SaveState = "idle" | "saving" | "saved" | "error" | "offline";

const DEFAULT_ORG_SETTINGS: OrgSettings = {
  defaultPermissionLevel: "standard",
  defaultWorkspaceName: "",
  defaultWorkspacePath: "",
  compactSizeTokens: 450_000,
  autoApproveRecruit: false,
  autoApproveFire: false,
  allowSubAgents: false,
  maxSubAgents: 0,
  defaultCharacter: "balanced",
  defaultSystemPrompt: "",
  defaultMemoryProfile: false,
  defaultMemoryPreference: false,
};

export function MyOrgView({
  backendOnline,
  modelCapabilities,
  initialTab,
  onSelectSection,
}: {
  readonly backendOnline: boolean;
  readonly modelCapabilities: readonly ModelCapabilityItem[];
  readonly initialTab?: OrgTab;
  readonly initialChatId?: string;
  readonly onSelectSection: (next: PrimarySection) => void;
}) {
  const [tab, setTab] = useState<OrgTab>(initialTab ?? "chart");
  const [orgSettings, setOrgSettings] = useState<OrgSettings>(DEFAULT_ORG_SETTINGS);
  const [savingSettings, setSavingSettings] = useState<boolean>(false);
  const [settingsSavedAt, setSettingsSavedAt] = useState<number | null>(null);
  const [settingsError, setSettingsError] = useState<string | null>(null);

  const [nodes, setNodes] = useState<OrgNode[]>(() => createDefaultOrgTemplate());
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [popupAnchor, setPopupAnchor] = useState<OrgNodeAnchor | null>(null);
  const [chartFullscreen, setChartFullscreen] = useState<boolean>(false);
  const [loading, setLoading] = useState<boolean>(true);
  const [saveState, setSaveState] = useState<SaveState>("idle");
  const [showSavedBadge, setShowSavedBadge] = useState<boolean>(false);
  const [saveError, setSaveError] = useState<string | null>(null);

  const [availablePluginMcpItems, setAvailablePluginMcpItems] = useState<readonly OrgAvailablePluginMcpItem[]>([]);
  const [includedPluginMcpIds, setIncludedPluginMcpIds] = useState<readonly string[]>([]);
  const [savingPluginsMcp, setSavingPluginsMcp] = useState<boolean>(false);
  const [pluginsMcpError, setPluginsMcpError] = useState<string | null>(null);

  const [pendingApprovalCount, setPendingApprovalCount] = useState<number>(0);
  const [proposals, setProposals] = useState<readonly OrgProposalItem[]>([]);
  const [decidingProposalId, setDecidingProposalId] = useState<string | null>(null);
  const [proposalError, setProposalError] = useState<string | null>(null);

  const loadedRef = useRef<boolean>(false);
  const mountedRef = useRef<boolean>(true);
  const dirtyRef = useRef<boolean>(false);
  const editSeqRef = useRef<number>(0);
  const nodesRef = useRef<readonly OrgNode[]>(nodes);
  const saveChainRef = useRef<Promise<void>>(Promise.resolve());
  const saveTimerRef = useRef<number | null>(null);
  const settingsTimerRef = useRef<number | null>(null);

  useEffect(() => {
    if (initialTab) setTab(initialTab);
  }, [initialTab]);

  useEffect(() => {
    nodesRef.current = nodes;
  }, [nodes]);

  useEffect(() => {
    if (saveState !== "saved") {
      setShowSavedBadge(false);
      return;
    }
    setShowSavedBadge(true);
    const id = window.setTimeout(() => setShowSavedBadge(false), 10_000);
    return () => window.clearTimeout(id);
  }, [saveState]);

  useEffect(() => {
    if (!settingsSavedAt) return;
    const id = window.setTimeout(() => setSettingsSavedAt(null), 10_000);
    return () => window.clearTimeout(id);
  }, [settingsSavedAt]);

  const flushSave = useCallback(
    async (snapshot: readonly OrgNode[], seqAtStart = editSeqRef.current) => {
      if (!backendOnline) {
        if (mountedRef.current) setSaveState("offline");
        return;
      }
      if (mountedRef.current) {
        setSaveState("saving");
        setSaveError(null);
      }
      const run = saveChainRef.current.then(async () => {
        await saveOrg(snapshot);
      });
      saveChainRef.current = run.catch(() => {});
      try {
        await run;
        if (editSeqRef.current === seqAtStart) {
          dirtyRef.current = false;
          if (mountedRef.current) setSaveState("saved");
        }
      } catch (err) {
        if (mountedRef.current) {
          setSaveState("error");
          setSaveError(err instanceof Error ? err.message : "Failed to save org chart.");
        }
      }
    },
    [backendOnline],
  );

  const refreshBadges = useCallback(async () => {
    if (!backendOnline) return;
    try {
      const res = await getOrgWgo();
      if (!mountedRef.current || !res.ok) return;
      const pending = (res.proposals ?? []).filter((p) => p.status === "pending").length;
      setPendingApprovalCount(pending);
      setProposals(res.proposals ?? []);
      if (!dirtyRef.current && Array.isArray(res.nodes) && res.nodes.length > 0) {
        setNodes(res.nodes.map((n) => ({ ...n, permissionLevel: clampOrgPermission(n.permissionLevel) })));
      }
    } catch {
      // Ignore transient background badge refresh errors
    }
  }, [backendOnline]);

  useEffect(() => {
    let active = true;
    async function load() {
      if (!backendOnline) {
        setLoading(false);
        setSaveState("offline");
        return;
      }
      setLoading(true);
      try {
        const [orgRes, wgoRes, pmRes, setRes] = await Promise.all([
          getOrg(),
          getOrgWgo().catch(() => null),
          getOrgPluginsMcp().catch(() => null),
          getOrgSettings().catch(() => null),
        ]);
        if (!active) return;
        const incIds = pmRes?.ok ? pmRes.includedIds : [];
        if (pmRes?.ok) {
          setAvailablePluginMcpItems(pmRes.availableItems ?? []);
          setIncludedPluginMcpIds(incIds);
        }
        if (setRes?.ok && setRes.settings) {
          setOrgSettings(setRes.settings);
        }
        const rawInitial =
          Array.isArray(orgRes.nodes) && orgRes.nodes.length > 0
            ? orgRes.nodes.map((n) => ({ ...n, permissionLevel: clampOrgPermission(n.permissionLevel) }))
            : createDefaultOrgTemplate();
        setNodes(enforcePluginMcpHierarchy(rawInitial, incIds));
        setSaveState(Array.isArray(orgRes.nodes) && orgRes.nodes.length > 0 ? "saved" : "idle");
        setSaveError(null);
        if (wgoRes?.ok) {
          setPendingApprovalCount(
            (wgoRes.proposals ?? []).filter((p) => p.status === "pending").length,
          );
          setProposals(wgoRes.proposals ?? []);
        }
      } catch (err) {
        if (!active) return;
        setSaveState("error");
        setSaveError(err instanceof Error ? err.message : "Failed to load org chart.");
      } finally {
        if (active) {
          loadedRef.current = true;
          setLoading(false);
        }
      }
    }
    void load();
    return () => {
      active = false;
    };
  }, [backendOnline]);

  useEffect(() => {
    if (!backendOnline) return;
    const id = window.setInterval(() => {
      void refreshBadges();
    }, 10000);
    return () => window.clearInterval(id);
  }, [backendOnline, refreshBadges]);

  useEffect(() => {
    if (!loadedRef.current || !dirtyRef.current) return;
    if (saveTimerRef.current !== null) {
      window.clearTimeout(saveTimerRef.current);
    }
    if (!backendOnline) {
      setSaveState("offline");
      return;
    }
    setSaveState("saving");
    saveTimerRef.current = window.setTimeout(() => {
      saveTimerRef.current = null;
      void flushSave(nodes);
    }, 550);
    return () => {
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }
    };
  }, [nodes, backendOnline, flushSave]);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (settingsTimerRef.current !== null) {
        window.clearTimeout(settingsTimerRef.current);
      }
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }
      if (dirtyRef.current && backendOnline) {
        void saveOrg(nodesRef.current).catch(() => {});
      }
    };
  }, [backendOnline]);

  const selectedNode = useMemo(
    () => (selectedId ? nodes.find((n) => n.id === selectedId) : undefined),
    [nodes, selectedId],
  );

  const handleClosePopup = useCallback(() => {
    setSelectedId(null);
    setPopupAnchor(null);
  }, []);

  const handleSelectNode = useCallback((id: string, anchor: OrgNodeAnchor) => {
    setSelectedId(id);
    setPopupAnchor(anchor);
  }, []);

  const handleToggleChartFullscreen = useCallback(() => {
    setChartFullscreen((prev) => !prev);
  }, []);

  useEffect(() => {
    if (!chartFullscreen) return;
    function onKeyDown(e: KeyboardEvent) {
      if (e.key === "Escape" && !selectedId) {
        setChartFullscreen(false);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [chartFullscreen, selectedId]);

  function markNodes(updater: (prev: OrgNode[]) => OrgNode[]) {
    editSeqRef.current += 1;
    dirtyRef.current = true;
    setNodes(updater);
  }

  function handleNodeChange(nodeId: string, patch: Partial<OrgNode>) {
    markNodes((prev) =>
      prev.map((n) => (n.id === nodeId ? { ...n, ...patch } : n)),
    );
  }

  function handleAddChild(parentId: string) {
    const cur = nodesRef.current;
    if (cur.length >= ORG_MAX_NODES) return;
    const parent = cur.find((n) => n.id === parentId);
    if (!parent || getNodeDepth(cur, parentId) >= ORG_MAX_DEPTH) return;
    const newId = makeNodeId(cur);
    const childTier = defaultTierForChild(parent.tier);
    const child: OrgNode = {
      id: newId,
      parentId,
      employeeName: "",
      title: "New Role",
      role: "",
      tier: childTier,
      modelId: "",
      reasoning: "",
      responsibilities: getDefaultResponsibilitiesForTier(childTier),
      permissionLevel: "standard",
    };
    editSeqRef.current += 1;
    dirtyRef.current = true;
    setNodes([...cur, child]);
    setPopupAnchor(null);
    setSelectedId(newId);
  }

  function handleDeleteNode(nodeId: string) {
    const cur = nodesRef.current;
    const target = cur.find((n) => n.id === nodeId);
    if (!target || target.parentId === null) return;
    const dropIds = collectSubtreeIds(cur, nodeId);
    editSeqRef.current += 1;
    dirtyRef.current = true;
    setNodes(cur.filter((n) => !dropIds.has(n.id)));
    handleClosePopup();
  }

  async function handleDecideProposal(
    proposalId: string,
    decision: "approve" | "reject",
    note?: string,
  ): Promise<boolean> {
    setDecidingProposalId(proposalId);
    setProposalError(null);
    try {
      const res = await decideOrgProposal(proposalId, decision, note);
      if (Array.isArray(res.nodes) && res.nodes.length > 0) {
        setNodes(
          res.nodes.map((n) => ({
            ...n,
            permissionLevel: clampOrgPermission(n.permissionLevel),
          })),
        );
      }
      await refreshBadges();
      return true;
    } catch (err) {
      setProposalError(err instanceof Error ? err.message : "Failed to apply decision.");
      return false;
    } finally {
      setDecidingProposalId(null);
    }
  }

  function handleChatWithCeo() {
    handleClosePopup();
    setChartFullscreen(false);
    setTab("ceo-chat");
  }

  function handleUpdateOrgSettings(next: OrgSettings) {
    setOrgSettings(next);
    setSettingsError(null);
    if (!backendOnline) {
      setSettingsError("Backend is offline.");
      return;
    }
    if (settingsTimerRef.current !== null) {
      window.clearTimeout(settingsTimerRef.current);
    }
    setSavingSettings(true);
    settingsTimerRef.current = window.setTimeout(() => {
      settingsTimerRef.current = null;
      void saveOrgSettings(next)
        .then((res) => {
          if (mountedRef.current && res.ok) {
            setOrgSettings(res.settings);
            setSettingsSavedAt(Date.now());
          }
        })
        .catch((err) => {
          if (mountedRef.current) {
            setSettingsError(err instanceof Error ? err.message : "Failed to save org settings.");
          }
        })
        .finally(() => {
          if (mountedRef.current) setSavingSettings(false);
        });
    }, 350);
  }

  async function ensureOrgSaved() {
    if (dirtyRef.current || saveState !== "saved") {
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }
      await flushSave(nodesRef.current);
    }
  }

  async function handleSetIncludedPluginMcpIds(nextIds: readonly string[]) {
    if (!backendOnline) {
      setPluginsMcpError("Backend is offline.");
      return;
    }
    setSavingPluginsMcp(true);
    setPluginsMcpError(null);
    try {
      const res = await saveOrgPluginsMcp(nextIds);
      if (res.ok) {
        setAvailablePluginMcpItems(res.availableItems ?? availablePluginMcpItems);
        setIncludedPluginMcpIds(res.includedIds);
        if (Array.isArray(res.nodes) && res.nodes.length > 0) {
          setNodes(res.nodes.map((n) => ({ ...n })));
        } else {
          setNodes((prev) => enforcePluginMcpHierarchy(prev, res.includedIds));
        }
      }
    } catch (err) {
      setPluginsMcpError(
        err instanceof Error ? err.message : "Failed to update org Plugins / MCP.",
      );
    } finally {
      setSavingPluginsMcp(false);
    }
  }

  async function handleToggleIncludedPluginMcp(itemId: string) {
    const curSet = new Set(includedPluginMcpIds);
    const nextIds = curSet.has(itemId)
      ? includedPluginMcpIds.filter((id) => id !== itemId)
      : [...includedPluginMcpIds, itemId];
    await handleSetIncludedPluginMcpIds(nextIds);
  }

  function handleToggleNodePluginMcp(nodeId: string, itemId: string) {
    markNodes((prev) => {
      const target = prev.find((n) => n.id === nodeId);
      if (!target || target.parentId === null) return prev;
      const cur = target.pluginMcpIds ?? [];
      const next = cur.includes(itemId)
        ? cur.filter((id) => id !== itemId)
        : [...cur, itemId];
      return updateNodePluginMcpWithCascade(prev, nodeId, next, includedPluginMcpIds);
    });
  }

  const ceoNode = useMemo(() => findRootNode(nodes) ?? nodes[0], [nodes]);
  const ceoLabel = ceoNode?.employeeName?.trim()
    ? `${ceoNode.title || "CEO"} (${ceoNode.employeeName.trim()})`
    : ceoNode?.title || "CEO";

  if (loading) {
    return (
      <div className="zbOrgRoot">
        <div className="zbOrgLoading">
          <Loader2 size={16} className="zbOrgSpin" />
          <span>Loading organization…</span>
        </div>
      </div>
    );
  }

  return (
    <div className="zbOrgRoot">
      <header className="zbOrgHeader">
        <div className="zbOrgHeaderLeft">
          <div className="zbOrgTitleWrap">
            <Network size={16} className="zbOrgHeaderIcon" />
            <h2 className="zbCardTitle" style={{ fontSize: 15, margin: 0 }}>
              My Org
            </h2>
            <span className="zbBadge">
              {nodes.length} {nodes.length === 1 ? "role" : "roles"}
            </span>
          </div>

          {saveState !== "saved" || showSavedBadge ? (
            <span
              className={`zbOrgSaveStatus${
                saveState === "saving"
                  ? " zbOrgSaveStatus--saving"
                  : saveState === "saved"
                    ? " zbOrgSaveStatus--saved"
                    : saveState === "error"
                      ? " zbOrgSaveStatus--error"
                      : ""
              }`}
              title={saveError ?? undefined}
            >
              {saveState === "saving" ? (
                <>
                  <Loader2 size={11} className="zbOrgSpin" />
                  Saving…
                </>
              ) : saveState === "saved" ? (
                <>
                  <Check size={11} />
                  Saved
                </>
              ) : saveState === "error" ? (
                <>
                  <AlertCircle size={11} />
                  Save failed
                </>
              ) : saveState === "offline" ? (
                "Offline"
              ) : (
                "Default template"
              )}
            </span>
          ) : null}
        </div>
      </header>

      <div className="zbOrgTabBarWrap">
        <nav className="zbWgoTabBar zbOrgTabBar" role="tablist" aria-label="My Org sections">
          {(
            [
              ["chart", "Org Chart", nodes.length],
              ["ceo-chat", "CEO Chat", null],
              ["rules", "Rules", pendingApprovalCount > 0 ? pendingApprovalCount : null],
              ["plugins-mcp", "Plugins / MCP", includedPluginMcpIds.length],
              ["settings", "Settings", null],
            ] as const
          ).map(([id, label, count]) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={tab === id}
              className={`zbWgoTabBtn${tab === id ? " zbWgoTabBtn--active" : ""}`}
              onClick={() => {
                if (id !== "chart") handleClosePopup();
                setTab(id);
              }}
            >
              <span>{label}</span>
              {count !== null && count > 0 ? (
                <span className="zbWgoTabCount">{count}</span>
              ) : null}
            </button>
          ))}
        </nav>
      </div>

      {tab === "chart" ? (
        <div className="zbOrgBody">
          <div className="zbOrgTreePane">
            {!chartFullscreen ? (
              <OrgTree
                nodes={nodes}
                selectedId={selectedId}
                modelCapabilities={modelCapabilities}
                onSelect={handleSelectNode}
                onViewportInteract={handleClosePopup}
                isFullscreen={false}
                onToggleFullscreen={handleToggleChartFullscreen}
              />
            ) : (
              <div className="zbOrgEmptyState">
                <div>Org chart is open in full screen.</div>
                <button
                  type="button"
                  className="zbBtn"
                  onClick={handleToggleChartFullscreen}
                >
                  Return to inline view
                </button>
              </div>
            )}
          </div>
        </div>
      ) : null}

      {tab === "ceo-chat" ? (
        <OrgCeoChatTab
          backendOnline={backendOnline}
          ceoLabel={ceoLabel}
          ceoModelId={ceoNode?.modelId ?? ""}
          ceoReasoning={ceoNode?.reasoning ?? ""}
          orgSettings={orgSettings}
          nodes={nodes}
          proposals={proposals}
          decidingProposalId={decidingProposalId}
          proposalError={proposalError}
          onDecideProposal={handleDecideProposal}
          onEnsureOrgSaved={ensureOrgSaved}
          onRefreshThreads={refreshBadges}
        />
      ) : null}

      {tab === "settings" ? (
        <OrgSettingsTab
          settings={orgSettings}
          saving={savingSettings}
          savedAt={settingsSavedAt}
          error={settingsError}
          onUpdate={handleUpdateOrgSettings}
        />
      ) : null}

      {tab === "rules" ? (
        <div className="zbOrgTabPane">
          <OrgGovernanceBar
            pendingCount={pendingApprovalCount}
            orgSettings={orgSettings}
            onUpdateSettings={handleUpdateOrgSettings}
            onOpenWgo={() => onSelectSection({ kind: "wgo" })}
          />
          <OrgRulebookCard backendOnline={backendOnline} refreshKey={nodes.length} />
        </div>
      ) : null}

      {tab === "plugins-mcp" ? (
        <OrgPluginsMcpTab
          nodes={nodes}
          availableItems={availablePluginMcpItems}
          includedIds={includedPluginMcpIds}
          saving={savingPluginsMcp}
          error={pluginsMcpError}
          onToggleIncluded={(id) => void handleToggleIncludedPluginMcp(id)}
          onSetIncludedIds={(ids) => void handleSetIncludedPluginMcpIds(ids)}
          onToggleNodeItem={handleToggleNodePluginMcp}
          onSelectSection={onSelectSection}
        />
      ) : null}

      {chartFullscreen
        ? createPortal(
            <div
              className="zbOrgFullscreenOverlay"
              role="dialog"
              aria-modal="true"
              aria-label="Organization chart full screen"
            >
              <header className="zbOrgFullscreenHeader">
                <div className="zbOrgFullscreenHeaderLeft">
                  <Network size={16} className="zbOrgHeaderIcon" />
                  <h2 className="zbCardTitle" style={{ fontSize: 15, margin: 0 }}>
                    My Org
                  </h2>
                  <span className="zbBadge">{nodes.length} roles</span>
                </div>
                <button
                  type="button"
                  className="zbIconBtn"
                  style={{ width: 32, padding: 0 }}
                  aria-label="Close full screen chart"
                  title="Close (Esc)"
                  onClick={() => {
                    handleClosePopup();
                    setChartFullscreen(false);
                  }}
                >
                  <X size={16} />
                </button>
              </header>
              <div className="zbOrgFullscreenBody">
                <OrgTree
                  nodes={nodes}
                  selectedId={selectedId}
                  modelCapabilities={modelCapabilities}
                  onSelect={handleSelectNode}
                  onViewportInteract={handleClosePopup}
                  isFullscreen
                  onToggleFullscreen={() => {
                    handleClosePopup();
                    setChartFullscreen(false);
                  }}
                />
              </div>
            </div>,
            document.body,
          )
        : null}

      <OrgNodeEditor
        node={selectedNode}
        nodes={nodes}
        anchor={popupAnchor}
        modelCapabilities={modelCapabilities}
        availableItems={availablePluginMcpItems}
        includedPluginMcpIds={includedPluginMcpIds}
        onChange={handleNodeChange}
        onToggleNodeItem={handleToggleNodePluginMcp}
        onAddChild={handleAddChild}
        onDelete={handleDeleteNode}
        onClose={handleClosePopup}
        onChatWithCeo={handleChatWithCeo}
      />
    </div>
  );
}
