import {
  AlertCircle,
  Check,
  Loader2,
  Pencil,
  Plus,
  RefreshCw,
  Trash2,
} from "lucide-react";
import type { ApiProviderItem } from "../../types";
import { CustomSelect } from "../CustomSelect";
import { DEFAULT_ENDPOINTS, type ProviderAndOAuthState } from "./OAuthTabAndState";

const PROVIDER_KIND_OPTIONS = [
  { value: "anthropic", label: "Anthropic Claude", hint: "Claude API" },
  { value: "openai", label: "OpenAI", hint: "OpenAI API" },
  { value: "gemini", label: "Google Gemini", hint: "Gemini API" },
  { value: "grok", label: "xAI Grok", hint: "Grok API" },
  { value: "deepseek", label: "DeepSeek", hint: "DeepSeek API" },
  { value: "ollama", label: "Local", hint: "OpenAI-compatible / Ollama" },
] as const;

export function ApiKeysTab({
  apiProviders,
  state,
  onAddApiProvider,
  onUpdateApiProvider,
  onDeleteApiProvider,
}: {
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
}) {
  const {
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
    handleTestProvider,
    handleFetchModels,
    handleSaveProviderEdit,
  } = state;

  return (
              <>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10 }}>
                  <p className="zbMuted" style={{ margin: 0, fontSize: 12.5 }}>
                    Direct official commercial API keys (Anthropic, OpenAI, Gemini, DeepSeek) and
                    local endpoints. Saved locally and tested live.
                  </p>
                  <button
                    type="button"
                    className="zbBtn zbBtn--primary"
                    style={{ flexShrink: 0 }}
                    onClick={() => setAddingApi((v) => !v)}
                  >
                    <Plus size={14} /> Add Provider
                  </button>
                </div>

                {addingApi ? (
                  <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                    <div className="zbGrid2">
                      <div className="zbField">
                        <label className="zbLabel">Provider Type</label>
                        <CustomSelect
                          ariaLabel="Provider type"
                          block
                          value={provKind}
                          options={PROVIDER_KIND_OPTIONS}
                          onChange={(next) => {
                            const kind = next as ApiProviderItem["provider"];
                            setProvKind(kind);
                            setProvEndpoint(DEFAULT_ENDPOINTS[kind]);
                          }}
                        />
                      </div>
                      <div className="zbField">
                        <label className="zbLabel">Display Name</label>
                        <input
                          className="zbInput"
                          placeholder="e.g., DeepSeek Official API"
                          value={provName}
                          onChange={(e) => setProvName(e.target.value)}
                        />
                      </div>
                    </div>
                    <div className="zbGrid2">
                      <div className="zbField">
                        <label className="zbLabel">Base URL</label>
                        <input
                          className="zbInput"
                          value={provEndpoint}
                          onChange={(e) => setProvEndpoint(e.target.value)}
                        />
                      </div>
                      <div className="zbField">
                        <label className="zbLabel">
                          {provKind === "ollama"
                            ? "API Key (optional — leave blank if not required)"
                            : "API Key (stored locally, redacted in UI)"}
                        </label>
                        <input
                          type="password"
                          className="zbInput"
                          placeholder={provKind === "ollama" ? "Leave blank if no API key required" : "sk-…"}
                          value={provKey}
                          onChange={(e) => setProvKey(e.target.value)}
                        />
                      </div>
                    </div>
                    <div style={{ display: "flex", gap: 8 }}>
                      <button
                        type="button"
                        className="zbBtn zbBtn--primary"
                        disabled={savingNewProv || !provName.trim() || !provEndpoint.trim()}
                        onClick={async () => {
                          setSavingNewProv(true);
                          try {
                            const addRes = await onAddApiProvider({
                              name: provName.trim(),
                              provider: provKind,
                              endpoint: provEndpoint.trim(),
                              apiKey: provKey.trim(),
                            });
                            if (addRes?.providerId && addRes.fetchDetail) {
                              setTestFeedback((prev) => ({
                                ...prev,
                                [addRes.providerId!]: {
                                  ok: Boolean(addRes.fetchOk && (addRes.addedModelsCount ?? 0) > 0),
                                  detail: addRes.fetchDetail!,
                                },
                              }));
                            }
                            setProvName("");
                            setProvKey("");
                            setAddingApi(false);
                          } finally {
                            setSavingNewProv(false);
                          }
                        }}
                      >
                        {savingNewProv ? <Loader2 size={13} className="zbSpinIcon" /> : <Check size={13} />}
                        Save Provider
                      </button>
                      <button type="button" className="zbBtn" onClick={() => setAddingApi(false)}>
                        Cancel
                      </button>
                    </div>
                  </div>
                ) : null}

                <div className="zbCard zbProviderList">
                  {apiProviders.map((prov, idx) => {
                    const isEditing = editingProvId === prov.id;
                    const isTesting = testingProvId === prov.id;
                    const isSaving = savingProvId === prov.id;
                    const fb = testFeedback[prov.id];
                    const isConfigured = prov.status === "verified" || prov.status === "local";
                    const isCustom = !prov.id.startsWith("prov-") || ![
                      "prov-anthropic",
                      "prov-openai",
                      "prov-gemini",
                      "prov-grok",
                      "prov-deepseek",
                      "prov-ollama",
                    ].includes(prov.id);

                    const cleanProviderName = prov.name.replace(/\s+API$/i, "").trim();
                    const fetchedList = fetchedModelsByProv[prov.id] ?? [];
                    const selectableMap = new Map<string, { readonly id: string; readonly label: string }>();
                    for (const m of fetchedList) {
                      selectableMap.set(m.id.toLowerCase(), m);
                    }
                    for (const m of prov.models) {
                      if (!selectableMap.has(m.toLowerCase())) {
                        selectableMap.set(m.toLowerCase(), { id: m, label: m });
                      }
                    }
                    if (isEditing) {
                      for (const m of editProvSelectedModels) {
                        if (!selectableMap.has(m.toLowerCase())) {
                          selectableMap.set(m.toLowerCase(), { id: m, label: m });
                        }
                      }
                    }
                    const selectableModels = Array.from(selectableMap.values());
                    const filteredSelectableModels = modelFilterQuery.trim()
                      ? selectableModels.filter(
                          (m) =>
                            m.id.toLowerCase().includes(modelFilterQuery.trim().toLowerCase()) ||
                            m.label.toLowerCase().includes(modelFilterQuery.trim().toLowerCase()),
                        )
                      : selectableModels;

                    return (
                      <div key={prov.id} className={`zbProviderRow${idx > 0 ? " zbProviderRow--sep" : ""}`}>
                        <div className="zbProviderRowHead">
                          <div className="zbProviderRowInfo">
                            <div className="zbProviderRowTitleLine">
                              <strong style={{ fontSize: 14, color: "var(--ink)" }}>
                                {cleanProviderName}
                              </strong>
                              <span
                                className={`zbProviderStatus${isConfigured ? " zbProviderStatus--ok" : ""}`}
                              >
                                <span className="zbProviderDot" />
                                {prov.status === "local"
                                  ? "Local"
                                  : prov.status === "verified"
                                    ? prov.maskedKey
                                    : "Not configured"}
                              </span>
                              {isConfigured ? (
                                <span
                                  className="zbBadge"
                                  style={{
                                    fontSize: 11,
                                    color: prov.models.length > 0 ? "var(--ink-2)" : "var(--warn, #e5a93c)",
                                  }}
                                >
                                  {prov.models.length > 0
                                    ? `${prov.models.length} ${prov.models.length === 1 ? "model" : "models"}`
                                    : "No models"}
                                </span>
                              ) : null}
                            </div>
                          </div>

                          <div className="zbProviderRowActions">
                            {!isEditing ? (
                              <>
                                <button
                                  type="button"
                                  className="zbBtn"
                                  style={{ padding: "5px 11px", fontSize: 12.5 }}
                                  onClick={() => {
                                    setEditingProvId(prov.id);
                                    setEditProvEndpoint(prov.endpoint);
                                    setEditProvKey("");
                                    setEditProvSelectedModels(prov.models);
                                    setModelFilterQuery("");
                                  }}
                                >
                                  <Pencil size={12} />
                                  <span>{isConfigured ? "Edit" : "Add key"}</span>
                                </button>
                                {isConfigured ? (
                                  <button
                                    type="button"
                                    className="zbBtn"
                                    style={{ padding: "5px 11px", fontSize: 12.5 }}
                                    disabled={isTesting}
                                    onClick={() => {
                                      void handleTestProvider(prov.id);
                                    }}
                                  >
                                    {isTesting ? <Loader2 size={12} className="zbSpinIcon" /> : null}
                                    <span>Test</span>
                                  </button>
                                ) : null}
                              </>
                            ) : null}
                            {isCustom ? (
                              <button
                                type="button"
                                className="zbQueueIconBtn zbQueueIconBtn--danger"
                                title="Delete provider"
                                aria-label={`Delete ${cleanProviderName}`}
                                onClick={() => {
                                  void onDeleteApiProvider(prov.id);
                                }}
                              >
                                <Trash2 size={13} />
                              </button>
                            ) : null}
                          </div>
                        </div>

                        {isEditing ? (
                          <div className="zbProviderEditBox">
                            <div className="zbGrid2">
                              <div className="zbField">
                                <label className="zbLabel" style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                                  <span>{prov.provider === "ollama" ? "API Key (optional)" : "API Key"}</span>
                                  {prov.provider === "ollama" && prov.maskedKey && prov.maskedKey !== "Local" && prov.maskedKey !== "Not configured" ? (
                                    <button
                                      type="button"
                                      className="zbCodeBoxBtn"
                                      style={{ fontSize: 11, padding: "1px 6px" }}
                                      onClick={() => {
                                        void onUpdateApiProvider(prov.id, { apiKey: "" }).then(() => {
                                          setEditProvKey("");
                                        });
                                      }}
                                    >
                                      Clear key
                                    </button>
                                  ) : null}
                                </label>
                                <input
                                  type="password"
                                  className="zbInput"
                                  placeholder={
                                    prov.provider === "ollama"
                                      ? prov.maskedKey && prov.maskedKey !== "Local" && prov.maskedKey !== "Not configured"
                                        ? "Saved — enter a new key to replace"
                                        : "Leave blank if no API key required"
                                      : "Paste API key…"
                                  }
                                  autoFocus={prov.provider !== "ollama"}
                                  value={editProvKey}
                                  onChange={(e) => setEditProvKey(e.target.value)}
                                />
                              </div>
                              <div className="zbField">
                                <label className="zbLabel">Base URL</label>
                                <input
                                  className="zbInput"
                                  placeholder="Base URL"
                                  value={editProvEndpoint}
                                  onChange={(e) => setEditProvEndpoint(e.target.value)}
                                />
                              </div>
                            </div>

                            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                              <button
                                type="button"
                                className="zbBtn zbBtn--primary"
                                style={{ padding: "5px 12px", fontSize: 12.5 }}
                                disabled={isSaving}
                                onClick={() => {
                                  void handleSaveProviderEdit(prov.id);
                                }}
                              >
                                {isSaving ? <Loader2 size={12} className="zbSpinIcon" /> : <Check size={12} />}
                                <span>Save</span>
                              </button>
                              <button
                                type="button"
                                className="zbBtn"
                                style={{ padding: "5px 12px", fontSize: 12.5 }}
                                disabled={fetchingModelsProvId === prov.id}
                                onClick={() => {
                                  void handleFetchModels(prov.id);
                                }}
                              >
                                {fetchingModelsProvId === prov.id ? (
                                  <Loader2 size={12} className="zbSpinIcon" />
                                ) : (
                                  <RefreshCw size={12} />
                                )}
                                <span>Fetch models</span>
                              </button>
                              <button
                                type="button"
                                className="zbBtn"
                                style={{ padding: "5px 11px", fontSize: 12.5 }}
                                onClick={() => {
                                  setEditingProvId(null);
                                  setEditProvKey("");
                                  setModelFilterQuery("");
                                  setManualModelInput("");
                                }}
                              >
                                Cancel
                              </button>
                            </div>

                            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                              <input
                                type="text"
                                className="zbInput"
                                style={{ flex: 1, fontSize: 12.5 }}
                                placeholder="Add model ID manually (exact provider model ID)…"
                                value={manualModelInput}
                                onChange={(e) => setManualModelInput(e.target.value)}
                                onKeyDown={(e) => {
                                  if (e.key === "Enter") {
                                    e.preventDefault();
                                    const mid = manualModelInput.trim();
                                    if (!mid) return;
                                    setEditProvSelectedModels((prev) =>
                                      prev.some((x) => x.toLowerCase() === mid.toLowerCase())
                                        ? prev
                                        : [...prev, mid],
                                    );
                                    setManualModelInput("");
                                  }
                                }}
                              />
                              <button
                                type="button"
                                className="zbBtn"
                                style={{ padding: "5px 11px", fontSize: 12.5 }}
                                disabled={!manualModelInput.trim()}
                                onClick={() => {
                                  const mid = manualModelInput.trim();
                                  if (!mid) return;
                                  setEditProvSelectedModels((prev) =>
                                    prev.some((x) => x.toLowerCase() === mid.toLowerCase())
                                      ? prev
                                      : [...prev, mid],
                                  );
                                  setManualModelInput("");
                                }}
                              >
                                <Plus size={12} />
                                <span>Add model</span>
                              </button>
                            </div>

                            {selectableModels.length > 0 ? (
                              <div className="zbModelPicker">
                                <div className="zbModelPickerHeader">
                                  <span className="zbLabel" style={{ margin: 0 }}>
                                    Models shown in chatbox ({editProvSelectedModels.length} selected)
                                  </span>
                                  <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                                    {selectableModels.length > 6 ? (
                                      <input
                                        type="text"
                                        className="zbModelPickerSearch"
                                        placeholder="Filter models…"
                                        value={modelFilterQuery}
                                        onChange={(e) => setModelFilterQuery(e.target.value)}
                                      />
                                    ) : null}
                                    <button
                                      type="button"
                                      className="zbCodeBoxBtn"
                                      onClick={() =>
                                        setEditProvSelectedModels(selectableModels.map((m) => m.id))
                                      }
                                    >
                                      All
                                    </button>
                                    <button
                                      type="button"
                                      className="zbCodeBoxBtn"
                                      onClick={() => setEditProvSelectedModels([])}
                                    >
                                      Clear
                                    </button>
                                  </div>
                                </div>
                                <div className="zbModelPickerGrid">
                                  {filteredSelectableModels.map((m) => {
                                    const checked = editProvSelectedModels.includes(m.id);
                                    return (
                                      <button
                                        key={m.id}
                                        type="button"
                                        className={`zbModelPickerChip${checked ? " zbModelPickerChip--on" : ""}`}
                                        onClick={() => {
                                          setEditProvSelectedModels((prev) =>
                                            prev.includes(m.id)
                                              ? prev.filter((x) => x !== m.id)
                                              : [...prev, m.id],
                                          );
                                        }}
                                      >
                                        <span className="zbModelPickerCheck">
                                          {checked ? <Check size={11} /> : null}
                                        </span>
                                        <span className="zbModelPickerLabel" title={m.id}>
                                          {m.label}
                                        </span>
                                      </button>
                                    );
                                  })}
                                </div>
                              </div>
                            ) : null}
                          </div>
                        ) : null}

                        {fb ? (
                          <div
                            className="zbProviderFeedback"
                            style={{ color: fb.ok ? "var(--ok)" : "var(--err)" }}
                          >
                            {fb.ok ? <Check size={13} /> : <AlertCircle size={13} />}
                            <span>{fb.detail}</span>
                          </div>
                        ) : null}
                      </div>
                    );
                  })}
                </div>
              </>
  );
}
