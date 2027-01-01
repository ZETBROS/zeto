import { useCallback, useEffect, useMemo, useState } from "react";
import { AlertCircle, Check, Globe, Search } from "lucide-react";
import { billingApi, type ZetBrosModelItem } from "../../lib/api/apiBilling";
import type { ApiProviderItem, ModelCapabilityItem } from "../../types";
import { ApiKeysTab } from "./ApiKeysTab";
import type { ProviderAndOAuthState } from "./OAuthTabAndState";
import "../../styles/usage.css";

type ModelsSubTab = "zetbros" | "api-local";

export function ModelsTab({
  backendOnline,
  signedIn,
  apiProviders,
  state,
  onAddApiProvider,
  onUpdateApiProvider,
  onDeleteApiProvider,
  onGoToAccount,
  onModelCapabilitiesChange,
}: {
  readonly backendOnline: boolean;
  readonly signedIn: boolean;
  readonly apiProviders: readonly ApiProviderItem[];
  readonly state: ProviderAndOAuthState;
  readonly onAddApiProvider: (payload: {
    readonly name: string;
    readonly provider: ApiProviderItem["provider"];
    readonly endpoint: string;
    readonly apiKey: string;
  }) => Promise<{
    readonly providerId?: string;
    readonly fetchOk?: boolean | null;
    readonly fetchDetail?: string | null;
    readonly addedModelsCount?: number;
  } | void>;
  readonly onUpdateApiProvider: (
    id: string,
    patch: {
      readonly endpoint?: string;
      readonly apiKey?: string;
      readonly models?: readonly string[];
    },
  ) => Promise<void>;
  readonly onDeleteApiProvider: (id: string) => Promise<void>;
  readonly onGoToAccount: () => void;
  readonly onModelCapabilitiesChange?: (caps: readonly ModelCapabilityItem[]) => void;
  readonly onNotify?: (msg: string) => void;
}) {
  const [subTab, setSubTab] = useState<ModelsSubTab>("zetbros");
  const [cloudModels, setCloudModels] = useState<readonly ZetBrosModelItem[]>([]);
  const [selectedIds, setSelectedIds] = useState<readonly string[]>([]);
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [isLinked, setIsLinked] = useState(signedIn);

  const loadModels = useCallback(async () => {
    if (!backendOnline) return;
    setLoading(true);
    try {
      const res = await billingApi.getZetBrosModels();
      setIsLinked(Boolean(res.signedIn));
      setCloudModels(Array.isArray(res.models) ? res.models : []);
      setSelectedIds(Array.isArray(res.selectedModelIds) ? res.selectedModelIds : []);
      setErrorMsg(null);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "Could not load ZetBros models.");
    } finally {
      setLoading(false);
    }
  }, [backendOnline]);

  useEffect(() => {
    void loadModels();
  }, [loadModels, signedIn]);

  useEffect(() => {
    function onAuthEvent() {
      void loadModels();
    }
    window.addEventListener("zeto-account-auth-changed", onAuthEvent);
    return () => window.removeEventListener("zeto-account-auth-changed", onAuthEvent);
  }, [loadModels]);

  async function persistSelection(nextIds: readonly string[]) {
    setSelectedIds(nextIds);
    if (!backendOnline) return;
    setSaving(true);
    setErrorMsg(null);
    try {
      const res = await billingApi.saveSelectedZetBrosModels(nextIds);
      setSelectedIds(res.selectedModelIds);
      if (Array.isArray(res.modelCapabilities)) {
        onModelCapabilitiesChange?.(res.modelCapabilities);
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "Failed to save selected models.");
    } finally {
      setSaving(false);
    }
  }

  function toggleModel(id: string) {
    const lower = id.toLowerCase();
    const exists = selectedIds.some((s) => s.toLowerCase() === lower);
    const next = exists
      ? selectedIds.filter((s) => s.toLowerCase() !== lower)
      : [...selectedIds, id];
    void persistSelection(next);
  }

  const selectedSet = useMemo(
    () => new Set(selectedIds.map((s) => s.toLowerCase())),
    [selectedIds],
  );

  const filteredModels = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return cloudModels;
    return cloudModels.filter((m) =>
      `${m.id} ${m.displayName || ""}`.toLowerCase().includes(q),
    );
  }, [cloudModels, query]);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      <div className="zbUsageToolbar">
        <div className="zbUsageTabs" role="tablist" aria-label="Model sources">
          <button
            type="button"
            role="tab"
            aria-selected={subTab === "zetbros"}
            className={`zbUsageTabBtn${subTab === "zetbros" ? " zbUsageTabBtn--active" : ""}`}
            onClick={() => setSubTab("zetbros")}
          >
            ZetBros Models
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={subTab === "api-local"}
            className={`zbUsageTabBtn${subTab === "api-local" ? " zbUsageTabBtn--active" : ""}`}
            onClick={() => setSubTab("api-local")}
          >
            API &amp; Local Models
          </button>
        </div>
        {subTab === "zetbros" && isLinked ? (
          <span className="zbMuted" style={{ fontSize: 12 }}>
            {saving ? "Saving…" : `${selectedIds.length} selected`}
          </span>
        ) : null}
      </div>

      {subTab === "zetbros" ? (
        <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          {!isLinked ? (
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
              <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                <Globe size={18} style={{ color: "var(--accent)", flexShrink: 0 }} />
                <div>
                  <strong style={{ fontSize: 14, color: "var(--ink)" }}>Sign in to load ZetBros Models</strong>
                  <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
                    Link your zeto.zetbros.com account to pick cloud models for your chats.
                  </div>
                </div>
              </div>
              <button type="button" className="zbBtn zbBtn--primary" onClick={onGoToAccount}>
                Link Account
              </button>
            </div>
          ) : (
            <>
              <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                <div style={{ position: "relative", flex: "1 1 200px", minWidth: 160 }}>
                  <Search
                    size={13}
                    style={{
                      position: "absolute",
                      left: 10,
                      top: "50%",
                      transform: "translateY(-50%)",
                      color: "var(--ink-muted)",
                      pointerEvents: "none",
                    }}
                  />
                  <input
                    type="text"
                    className="zbInput"
                    style={{ width: "100%", paddingLeft: 30, fontSize: 12.5 }}
                    placeholder="Search ZetBros models…"
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                  />
                </div>
                <button
                  type="button"
                  className="zbBtn"
                  style={{ padding: "5px 10px", fontSize: 12 }}
                  disabled={filteredModels.length === 0 || saving}
                  onClick={() => {
                    const next = new Set(selectedIds);
                    for (const m of filteredModels) next.add(m.id);
                    void persistSelection([...next]);
                  }}
                >
                  Select all
                </button>
                <button
                  type="button"
                  className="zbBtn"
                  style={{ padding: "5px 10px", fontSize: 12 }}
                  disabled={selectedIds.length === 0 || saving}
                  onClick={() => void persistSelection([])}
                >
                  Clear
                </button>
              </div>

              {errorMsg ? (
                <div style={{ fontSize: 12, color: "var(--err)", display: "flex", alignItems: "center", gap: 6 }}>
                  <AlertCircle size={13} />
                  <span>{errorMsg}</span>
                </div>
              ) : null}

              {loading && cloudModels.length === 0 ? (
                <div className="zbMuted" style={{ fontSize: 12.5, padding: "12px 0" }}>
                  Loading ZetBros models…
                </div>
              ) : filteredModels.length === 0 ? (
                <div className="zbMuted" style={{ fontSize: 12.5, padding: "12px 0" }}>
                  {cloudModels.length === 0
                    ? "No ZetBros models synced yet. They will populate automatically."
                    : "No models match your search."}
                </div>
              ) : (
                <div style={{ display: "flex", flexDirection: "column", gap: 5, maxHeight: 360, overflowY: "auto" }}>
                  {filteredModels.map((m) => {
                    const checked = selectedSet.has(m.id.toLowerCase());
                    return (
                      <button
                        key={m.id}
                        type="button"
                        role="checkbox"
                        aria-checked={checked}
                        onClick={() => toggleModel(m.id)}
                        style={{
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "space-between",
                          gap: 10,
                          width: "100%",
                          padding: "8px 11px",
                          borderRadius: 9,
                          border: `1px solid ${checked ? "var(--border-accent)" : "var(--border)"}`,
                          background: checked ? "var(--accent-soft)" : "var(--bg-surface-2)",
                          color: "var(--ink)",
                          textAlign: "left",
                          cursor: "pointer",
                        }}
                      >
                        <span style={{ display: "inline-flex", alignItems: "center", gap: 9, minWidth: 0 }}>
                          <span
                            style={{
                              width: 16,
                              height: 16,
                              borderRadius: 4,
                              display: "inline-flex",
                              alignItems: "center",
                              justifyContent: "center",
                              flexShrink: 0,
                              border: `1px solid ${checked ? "var(--accent)" : "var(--border-strong)"}`,
                              background: checked ? "var(--accent)" : "transparent",
                              color: "var(--ink-on-accent)",
                            }}
                          >
                            {checked ? <Check size={11} strokeWidth={3} /> : null}
                          </span>
                          <span style={{ fontSize: 13, fontWeight: checked ? 600 : 400, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                            {m.displayName || m.id}
                          </span>
                        </span>
                        <span className="zbMuted" style={{ fontSize: 11.5, flexShrink: 0 }}>
                          ZetBros
                        </span>
                      </button>
                    );
                  })}
                </div>
              )}
            </>
          )}
        </div>
      ) : (
        <ApiKeysTab
          apiProviders={apiProviders}
          state={state}
          onAddApiProvider={onAddApiProvider}
          onUpdateApiProvider={onUpdateApiProvider}
          onDeleteApiProvider={onDeleteApiProvider}
        />
      )}
    </div>
  );
}
