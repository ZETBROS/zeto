import { useEffect, useState } from "react";
import {
  AlertCircle,
  Check,
  ExternalLink,
  Loader2,
  RefreshCw,
} from "lucide-react";
import type {
  ApiProviderItem,
  OAuthConnectionItem,
  OAuthStartResult,
  ProviderTestResult,
} from "../../types";

export const DEFAULT_ENDPOINTS: Readonly<Record<ApiProviderItem["provider"], string>> = {
  anthropic: "https://api.anthropic.com/v1",
  openai: "https://api.openai.com/v1",
  gemini: "https://generativelanguage.googleapis.com/v1beta",
  grok: "https://api.x.ai/v1",
  deepseek: "https://api.deepseek.com/v1",
  ollama: "http://127.0.0.1:11434/v1",
};

export function useProviderAndOAuthState({
  onUpdateApiProvider,
  onTestApiProvider,
  onFetchProviderModels,
  onStartOAuth,
  onDisconnectOAuth,
  onRefreshOAuth,
}: {
  readonly onUpdateApiProvider: (
    id: string,
    patch: {
      readonly endpoint?: string;
      readonly apiKey?: string;
      readonly models?: readonly string[];
    },
  ) => Promise<void>;
  readonly onTestApiProvider: (id: string) => Promise<ProviderTestResult | null>;
  readonly onFetchProviderModels: (
    id: string,
    payload?: { readonly apiKey?: string; readonly endpoint?: string },
  ) => Promise<{
    readonly ok: boolean;
    readonly models: readonly { readonly id: string; readonly label: string }[];
    readonly detail: string;
  }>;
  readonly onStartOAuth: (id: string) => Promise<OAuthStartResult | null>;
  readonly onDisconnectOAuth: (id: string) => Promise<void>;
  readonly onRefreshOAuth: () => Promise<void>;
}) {
  // Add provider form
  const [addingApi, setAddingApi] = useState(false);
  const [provKind, setProvKind] = useState<ApiProviderItem["provider"]>("deepseek");
  const [provName, setProvName] = useState("");
  const [provEndpoint, setProvEndpoint] = useState(DEFAULT_ENDPOINTS.deepseek);
  const [provKey, setProvKey] = useState("");
  const [savingNewProv, setSavingNewProv] = useState(false);

  // Inline edit existing provider key/endpoint + fetched model picker
  const [editingProvId, setEditingProvId] = useState<string | null>(null);
  const [editProvEndpoint, setEditProvEndpoint] = useState("");
  const [editProvKey, setEditProvKey] = useState("");
  const [editProvSelectedModels, setEditProvSelectedModels] = useState<readonly string[]>([]);
  const [fetchedModelsByProv, setFetchedModelsByProv] = useState<
    Readonly<Record<string, readonly { readonly id: string; readonly label: string }[]>>
  >({});
  const [fetchingModelsProvId, setFetchingModelsProvId] = useState<string | null>(null);
  const [modelFilterQuery, setModelFilterQuery] = useState("");
  const [manualModelInput, setManualModelInput] = useState("");
  const [savingProvId, setSavingProvId] = useState<string | null>(null);

  // Live provider test feedback
  const [testingProvId, setTestingProvId] = useState<string | null>(null);
  const [testFeedback, setTestFeedback] = useState<
    Readonly<Record<string, { readonly ok: boolean; readonly detail: string }>>
  >({});

  // Live OAuth feedback & manual token completion
  const [oauthBusyId, setOAuthBusyId] = useState<string | null>(null);
  const [oauthFlowInfo, setOAuthFlowInfo] = useState<
    Readonly<Record<string, OAuthStartResult & { readonly error?: string }>>
  >({});
  const [manualOAuthId, setManualOAuthId] = useState<string | null>(null);
  const [manualToken, setManualToken] = useState("");
  const [manualHandle, setManualHandle] = useState("");


  useEffect(() => {
    function onWindowMessage(event: MessageEvent) {
      const data = event.data as { readonly type?: string; readonly ok?: boolean } | null;
      if (data?.type === "zetbros-oauth-complete") {
        void onRefreshOAuth();
      }
    }
    window.addEventListener("message", onWindowMessage);
    return () => window.removeEventListener("message", onWindowMessage);
  }, [onRefreshOAuth]);

  async function handleTestProvider(id: string) {
    setTestingProvId(id);
    try {
      const result = await onTestApiProvider(id);
      if (result) {
        setTestFeedback((prev) => ({
          ...prev,
          [id]: { ok: result.reachable, detail: result.detail },
        }));
      }
    } catch (err) {
      setTestFeedback((prev) => ({
        ...prev,
        [id]: {
          ok: false,
          detail: err instanceof Error ? err.message : "Connection test failed.",
        },
      }));
    } finally {
      setTestingProvId(null);
    }
  }

  async function handleFetchModels(id: string) {
    setFetchingModelsProvId(id);
    try {
      const res = await onFetchProviderModels(id, {
        apiKey: editProvKey.trim() || undefined,
        endpoint: editProvEndpoint.trim() || undefined,
      });
      if (res.ok && res.models.length > 0) {
        setFetchedModelsByProv((prev) => ({ ...prev, [id]: res.models }));
        setEditProvSelectedModels((prev) =>
          prev.length > 0 ? prev : res.models.map((m) => m.id),
        );
        setTestFeedback((prev) => ({
          ...prev,
          [id]: { ok: true, detail: res.detail },
        }));
      } else {
        setTestFeedback((prev) => ({
          ...prev,
          [id]: { ok: false, detail: res.detail || "No models returned from provider." },
        }));
      }
    } catch (err) {
      setTestFeedback((prev) => ({
        ...prev,
        [id]: {
          ok: false,
          detail: err instanceof Error ? err.message : "Failed to fetch models.",
        },
      }));
    } finally {
      setFetchingModelsProvId(null);
    }
  }

  async function handleSaveProviderEdit(id: string) {
    setSavingProvId(id);
    try {
      await onUpdateApiProvider(id, {
        endpoint: editProvEndpoint.trim(),
        ...(editProvKey.trim() ? { apiKey: editProvKey.trim() } : {}),
        models: editProvSelectedModels,
      });
      setEditingProvId(null);
      setEditProvKey("");
      setModelFilterQuery("");
      setTestFeedback((prev) => {
        const next = { ...prev };
        delete next[id];
        return next;
      });
    } catch (err) {
      setTestFeedback((prev) => ({
        ...prev,
        [id]: {
          ok: false,
          detail: err instanceof Error ? err.message : "Failed to save provider.",
        },
      }));
    } finally {
      setSavingProvId(null);
    }
  }

  async function handleStartOAuth(id: string) {
    setOAuthBusyId(id);
    try {
      const res = await onStartOAuth(id);
      if (res) {
        setOAuthFlowInfo((prev) => ({ ...prev, [id]: res }));
        if (res.authUrl) {
          const desktopBridge = (
            window as unknown as {
              zetoDesktop?: { readonly openExternal?: (url: string) => Promise<boolean> };
            }
          ).zetoDesktop;
          if (typeof desktopBridge?.openExternal === "function") {
            void desktopBridge.openExternal(res.authUrl);
          } else {
            window.open(res.authUrl, "_blank", "noopener,noreferrer");
          }
        }
      }
    } catch (err) {
      setOAuthFlowInfo((prev) => ({
        ...prev,
        [id]: {
          ok: false,
          connectionId: id,
          error: err instanceof Error ? err.message : "Failed to start OAuth flow.",
        },
      }));
    } finally {
      setOAuthBusyId(null);
    }
  }

  async function handleDisconnectOAuth(id: string) {
    setOAuthBusyId(id);
    try {
      await onDisconnectOAuth(id);
      setOAuthFlowInfo((prev) => {
        const next = { ...prev };
        delete next[id];
        return next;
      });
    } finally {
      setOAuthBusyId(null);
    }
  }

  return {
    addingApi,
    setAddingApi,
    provKind,
    setProvKind,
    provName,
    setProvName,
    provEndpoint,
    setProvEndpoint,
    provKey,
    setProvKey,
    savingNewProv,
    setSavingNewProv,
    editingProvId,
    setEditingProvId,
    editProvEndpoint,
    setEditProvEndpoint,
    editProvKey,
    setEditProvKey,
    editProvSelectedModels,
    setEditProvSelectedModels,
    fetchedModelsByProv,
    fetchingModelsProvId,
    modelFilterQuery,
    setModelFilterQuery,
    manualModelInput,
    setManualModelInput,
    savingProvId,
    testingProvId,
    testFeedback,
    setTestFeedback,
    oauthBusyId,
    oauthFlowInfo,
    manualOAuthId,
    setManualOAuthId,
    manualToken,
    setManualToken,
    manualHandle,
    setManualHandle,
    handleTestProvider,
    handleFetchModels,
    handleSaveProviderEdit,
    handleStartOAuth,
    handleDisconnectOAuth,
  };
}

export type ProviderAndOAuthState = ReturnType<typeof useProviderAndOAuthState>;

export function OAuthTab({
  oauthConnections,
  state,
  onCompleteOAuthManual,
  onRefreshOAuth,
}: {
  readonly oauthConnections: readonly OAuthConnectionItem[];
  readonly state: ProviderAndOAuthState;
  readonly onCompleteOAuthManual: (
    id: string,
    accessToken: string,
    handle?: string,
  ) => Promise<void>;
  readonly onRefreshOAuth: () => Promise<void>;
}) {
  const {
    oauthBusyId,
    oauthFlowInfo,
    manualOAuthId,
    setManualOAuthId,
    manualToken,
    setManualToken,
    manualHandle,
    setManualHandle,
    handleStartOAuth,
    handleDisconnectOAuth,
  } = state;

  return (
              <>
                {oauthConnections.some((c) => c.connected) ? (
                  <div style={{ display: "flex", justifyContent: "flex-end" }}>
                    <button
                      type="button"
                      className="zbBtn"
                      style={{ padding: "5px 11px", fontSize: 12.5 }}
                      onClick={() => {
                        void onRefreshOAuth();
                      }}
                    >
                      <RefreshCw size={12.5} />
                      <span>Refresh usage</span>
                    </button>
                  </div>
                ) : null}

                <div className="zbCard zbProviderList">
                  {oauthConnections.map((conn, idx) => {
                    const flow = oauthFlowInfo[conn.id];
                    const isBusy = oauthBusyId === conn.id;
                    const showManual = manualOAuthId === conn.id;
                    const cleanName = conn.name
                      .replace(/\s*OAuth\s*\(PKCE\)\s*/gi, "")
                      .replace(/\s*OAuth\s*/gi, "")
                      .trim();
                    const fiveHr = conn.usage?.fiveHour ?? { usedPct: null, label: "—" };
                    const weekly = conn.usage?.weekly ?? { usedPct: null, label: "—" };

                    return (
                      <div
                        key={conn.id}
                        className={`zbProviderRow${idx > 0 ? " zbProviderRow--sep" : ""}`}
                      >
                        <div className="zbProviderRowHead">
                          <div className="zbProviderRowInfo">
                            <div className="zbProviderRowTitleLine">
                              <strong style={{ fontSize: 14, color: "var(--ink)" }}>
                                {cleanName}
                              </strong>
                              {conn.connected ? (
                                <span className="zbProviderStatus zbProviderStatus--ok">
                                  <span className="zbProviderDot" />
                                  {conn.handle || "Connected"}
                                </span>
                              ) : null}
                            </div>
                          </div>

                          <div className="zbProviderRowActions">
                            {conn.comingSoon ? (
                              <span className="zbBadge">Coming soon</span>
                            ) : (
                              <button
                                type="button"
                                className={`zbBtn${conn.connected ? "" : " zbBtn--primary"}`}
                                style={{ padding: "5px 12px", fontSize: 12.5 }}
                                disabled={isBusy}
                                onClick={() => {
                                  if (conn.connected) {
                                    void handleDisconnectOAuth(conn.id);
                                  } else {
                                    void handleStartOAuth(conn.id);
                                  }
                                }}
                              >
                                {isBusy ? <Loader2 size={12} className="zbSpinIcon" /> : null}
                                <span>{conn.connected ? "Disconnect" : "Connect"}</span>
                              </button>
                            )}
                          </div>
                        </div>

                        {conn.connected ? (
                          <div className="zbOAuthUsageGrid">
                            <div className="zbOAuthUsageItem">
                              <div className="zbOAuthUsageTop">
                                <span>5h usage</span>
                                <strong>{fiveHr.label}</strong>
                              </div>
                              <div className="zbOAuthUsageTrack">
                                <div
                                  className="zbOAuthUsageFill"
                                  style={{
                                    width: `${fiveHr.usedPct !== null ? Math.max(0, Math.min(100, fiveHr.usedPct)) : 0}%`,
                                  }}
                                />
                              </div>
                            </div>

                            <div className="zbOAuthUsageItem">
                              <div className="zbOAuthUsageTop">
                                <span>Weekly usage</span>
                                <strong>{weekly.label}</strong>
                              </div>
                              <div className="zbOAuthUsageTrack">
                                <div
                                  className="zbOAuthUsageFill"
                                  style={{
                                    width: `${weekly.usedPct !== null ? Math.max(0, Math.min(100, weekly.usedPct)) : 0}%`,
                                  }}
                                />
                              </div>
                            </div>
                          </div>
                        ) : null}

                        {flow?.error ? (
                          <div className="zbProviderFeedback" style={{ color: "var(--err)" }}>
                            <AlertCircle size={13} />
                            <span>{flow.error}</span>
                          </div>
                        ) : flow?.authUrl ? (
                          <div className="zbProviderFeedback" style={{ color: "var(--ok)" }}>
                            <Check size={13} />
                            <span>{flow.message || "Sign-in page opened."}</span>
                            <a
                              href={flow.authUrl}
                              target="_blank"
                              rel="noreferrer"
                              className="zbBtn"
                              style={{ padding: "3px 9px", fontSize: 12, textDecoration: "none" }}
                            >
                              <ExternalLink size={11.5} /> Open
                            </a>
                            <button
                              type="button"
                              className="zbBtn"
                              style={{ padding: "3px 9px", fontSize: 12 }}
                              onClick={() => setManualOAuthId(showManual ? null : conn.id)}
                            >
                              {showManual ? "Hide" : "Enter token"}
                            </button>
                          </div>
                        ) : null}

                        {showManual ? (
                          <div className="zbProviderEditBox">
                            <div className="zbGrid2">
                              <div className="zbField">
                                <label className="zbLabel">Access token</label>
                                <input
                                  type="password"
                                  className="zbInput"
                                  placeholder="Paste token…"
                                  value={manualToken}
                                  onChange={(e) => setManualToken(e.target.value)}
                                />
                              </div>
                              <div className="zbField">
                                <label className="zbLabel">Account handle (optional)</label>
                                <input
                                  className="zbInput"
                                  placeholder="@handle"
                                  value={manualHandle}
                                  onChange={(e) => setManualHandle(e.target.value)}
                                />
                              </div>
                            </div>
                            <div style={{ display: "flex", gap: 8 }}>
                              <button
                                type="button"
                                className="zbBtn zbBtn--primary"
                                style={{ padding: "5px 12px", fontSize: 12.5 }}
                                disabled={!manualToken.trim()}
                                onClick={async () => {
                                  await onCompleteOAuthManual(
                                    conn.id,
                                    manualToken.trim(),
                                    manualHandle.trim() || undefined,
                                  );
                                  setManualToken("");
                                  setManualHandle("");
                                  setManualOAuthId(null);
                                }}
                              >
                                Save
                              </button>
                              <button
                                type="button"
                                className="zbBtn"
                                style={{ padding: "5px 11px", fontSize: 12.5 }}
                                onClick={() => setManualOAuthId(null)}
                              >
                                Cancel
                              </button>
                            </div>
                          </div>
                        ) : null}
                      </div>
                    );
                  })}
                </div>
              </>
  );
}
