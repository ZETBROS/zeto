import { useCallback, useEffect, useState } from "react";
import {
  AlertCircle,
  Check,
  Copy,
  ExternalLink,
  Info,
  Loader2,
  Pencil,
  Play,
  Plus,
  RefreshCw,
  Shield,
  Square,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import {
  api,
  resolveApiUrl,
  type MessagingConnectorKind,
  type MessagingConnectorRecord,
} from "../../lib/api";
import { CustomSelect } from "../CustomSelect";
import { ConnectorLogo } from "./ConnectorLogo";
import {
  CONNECTOR_CATALOG,
  CONNECTOR_DOCS_BASE_URL,
  getCatalogItem,
} from "./messengerCatalog";

function buildDefaultFields(kind: MessagingConnectorKind): Record<string, string> {
  const item = getCatalogItem(kind);
  const next: Record<string, string> = {};
  for (const field of item.fields) {
    next[field.key] = field.secret ? "" : (field.defaultValue ?? "");
  }
  return next;
}

function buildEditFields(c: MessagingConnectorRecord): Record<string, string> {
  const item = getCatalogItem(c.kind);
  const next: Record<string, string> = {};
  for (const field of item.fields) {
    if (field.secret) {
      next[field.key] = "";
    } else {
      const raw = c.config[field.key];
      next[field.key] =
        raw !== undefined && raw !== null ? String(raw) : (field.defaultValue ?? "");
    }
  }
  return next;
}

function openDocsLink(url: string) {
  const bridge = (
    window as unknown as {
      zetbrosWindow?: { openExternal?: (u: string) => Promise<boolean> };
    }
  ).zetbrosWindow;
  if (bridge?.openExternal) {
    void bridge.openExternal(url);
  } else {
    window.open(url, "_blank", "noopener,noreferrer");
  }
}

export function ConnectorsPanel() {
  const [connectors, setConnectors] = useState<readonly MessagingConnectorRecord[]>([]);
  const [loading, setLoading] = useState(true);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<{
    readonly ok: boolean;
    readonly text: string;
  } | null>(null);
  const [pairingJson, setPairingJson] = useState<string | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);

  // Popup modal state
  const [formOpen, setFormOpen] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [kind, setKind] = useState<MessagingConnectorKind>("telegram");
  const [name, setName] = useState("");
  const [enabled, setEnabled] = useState(true);
  const [allowedUsersText, setAllowedUsersText] = useState("");
  const [fieldValues, setFieldValues] = useState<Record<string, string>>(() =>
    buildDefaultFields("telegram"),
  );
  const [saving, setSaving] = useState(false);

  const loadConnectors = useCallback(async () => {
    setLoading(true);
    try {
      const res = await api.connectors.list();
      if (res.ok && Array.isArray(res.connectors)) {
        setConnectors(res.connectors);
      }
    } catch (err) {
      setFeedback({
        ok: false,
        text: err instanceof Error ? err.message : "Failed to load connectors.",
      });
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadConnectors();
  }, [loadConnectors]);

  const closeModal = useCallback(() => {
    setFormOpen(false);
    setEditingId(null);
  }, []);

  useEffect(() => {
    if (!formOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") closeModal();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [formOpen, closeModal]);

  function openCreate(nextKind: MessagingConnectorKind) {
    const meta = getCatalogItem(nextKind);
    setEditingId(null);
    setKind(nextKind);
    setName(meta.label);
    setEnabled(true);
    setAllowedUsersText("");
    setFieldValues(buildDefaultFields(nextKind));
    setPairingJson(null);
    setFeedback(null);
    setFormOpen(true);
  }

  function openEdit(c: MessagingConnectorRecord) {
    setEditingId(c.id);
    setKind(c.kind);
    setName(c.name);
    setEnabled(c.enabled);
    setAllowedUsersText(c.allowedUsers.join(", "));
    setFieldValues(buildEditFields(c));
    setPairingJson(null);
    setFeedback(null);
    setFormOpen(true);
  }

  async function handleSave(rotateToken = false) {
    setSaving(true);
    setFeedback(null);
    try {
      const meta = getCatalogItem(kind);
      const allowedUsers = allowedUsersText
        .split(/[,\n]/)
        .map((s) => s.trim())
        .filter(Boolean);
      const config: Record<string, unknown> = {};
      for (const field of meta.fields) {
        const val = (fieldValues[field.key] ?? "").trim();
        if (field.secret) {
          if (val) config[field.key] = val;
        } else {
          config[field.key] = val;
        }
      }

      const payload = {
        kind,
        name: name.trim() || meta.label,
        enabled,
        targetChatId: "head-assistant",
        allowedUsers,
        rotateToken,
        config,
      };
      const res = editingId
        ? await api.connectors.update(editingId, payload)
        : await api.connectors.create(payload);

      if (res.ok) {
        setConnectors(res.connectors);
        if (res.pairingPayload) {
          setPairingJson(JSON.stringify(res.pairingPayload, null, 2));
        }
        setFeedback({
          ok: true,
          text: editingId
            ? `Updated "${res.connector.name}" (secrets encrypted at rest).`
            : `Created "${res.connector.name}" (secrets encrypted at rest).`,
        });
        closeModal();
      }
    } catch (err) {
      setFeedback({
        ok: false,
        text: err instanceof Error ? err.message : "Failed to save connector.",
      });
    } finally {
      setSaving(false);
    }
  }

  async function handleToggleRun(c: MessagingConnectorRecord) {
    setBusyId(c.id);
    setFeedback(null);
    try {
      const res = c.running
        ? await api.connectors.stop(c.id)
        : await api.connectors.start(c.id);
      if (res.ok) {
        setConnectors(res.connectors);
        setFeedback({
          ok: true,
          text: c.running ? `Stopped ${c.name}.` : `Started ${c.name}.`,
        });
      }
    } catch (err) {
      setFeedback({
        ok: false,
        text: err instanceof Error ? err.message : "Action failed.",
      });
    } finally {
      setBusyId(null);
    }
  }

  async function handleTest(c: MessagingConnectorRecord) {
    setBusyId(c.id);
    setFeedback(null);
    try {
      const res = await api.connectors.test(c.id);
      setFeedback({
        ok: Boolean(res.ok),
        text: res.detail || res.error || "Connection verified.",
      });
    } catch (err) {
      setFeedback({
        ok: false,
        text: err instanceof Error ? err.message : "Connection test failed.",
      });
    } finally {
      setBusyId(null);
    }
  }

  async function handleDelete(c: MessagingConnectorRecord) {
    setBusyId(c.id);
    setFeedback(null);
    try {
      const res = await api.connectors.delete(c.id);
      if (res.ok) {
        setConnectors(res.connectors);
        setFeedback({ ok: true, text: `Removed "${c.name}".` });
      }
    } catch (err) {
      setFeedback({
        ok: false,
        text: err instanceof Error ? err.message : "Delete failed.",
      });
    } finally {
      setBusyId(null);
    }
  }

  function copyText(key: string, text: string) {
    void navigator.clipboard?.writeText(text).catch(() => undefined);
    setCopiedId(key);
    window.setTimeout(() => setCopiedId((cur) => (cur === key ? null : cur)), 1800);
  }

  function webhookUrlFor(c: MessagingConnectorRecord): string | null {
    const meta = getCatalogItem(c.kind);
    if (meta.transport !== "webhook") return null;
    return resolveApiUrl(`/api/connectors/${c.kind}/${c.id}/webhook`);
  }

  const activeMeta = getCatalogItem(kind);
  const editingRecord = editingId
    ? connectors.find((c) => c.id === editingId) ?? null
    : null;
  const activeDocsUrl = `${CONNECTOR_DOCS_BASE_URL}#${activeMeta.docsAnchor}`;

  return (
    <div className="zbMessengerPanel">
      {/* Free Platform Catalog Grid */}
      <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div className="zbMessengerHeader">
          <strong style={{ fontSize: 14, color: "var(--ink)" }}>
            Connectors
          </strong>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <button
              type="button"
              className="zbBtn"
              style={{ padding: "5px 10px", fontSize: 12 }}
              onClick={() => openDocsLink(CONNECTOR_DOCS_BASE_URL)}
            >
              <ExternalLink size={12.5} />
              <span>Setup Docs</span>
            </button>
            <button
              type="button"
              className="zbBtn"
              style={{ padding: "5px 10px", fontSize: 12 }}
              onClick={() => void loadConnectors()}
            >
              <RefreshCw size={12.5} />
              <span>Refresh</span>
            </button>
          </div>
        </div>

        <div className="zbMessengerCatalogGrid">
          {CONNECTOR_CATALOG.map((item) => {
            const isActive = formOpen && !editingId && kind === item.kind;
            return (
              <button
                key={item.kind}
                type="button"
                className={`zbMessengerPlatformCard${isActive ? " zbMessengerPlatformCard--active" : ""}`}
                aria-label={`Configure ${item.label}`}
                onClick={() => openCreate(item.kind)}
              >
                <ConnectorLogo kind={item.kind} size={38} />
                <span className="zbMessengerPlatformCardLabel">{item.label}</span>
              </button>
            );
          })}
        </div>
      </div>

      {feedback && !formOpen ? (
        <div
          className={`zbCard zbMessengerFeedback ${
            feedback.ok ? "zbMessengerFeedback--ok" : "zbMessengerFeedback--err"
          }`}
        >
          {feedback.ok ? <Check size={14} /> : <AlertCircle size={14} />}
          <span>{feedback.text}</span>
        </div>
      ) : null}

      {pairingJson ? (
        <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
            <strong style={{ fontSize: 13, color: "var(--accent)" }}>
              One-Time Mobile Pairing Payload (copy now — token won&apos;t be shown again)
            </strong>
            <button
              type="button"
              className="zbBtn zbBtn--primary"
              style={{ padding: "4px 10px", fontSize: 12 }}
              onClick={() => copyText("pair", pairingJson)}
            >
              {copiedId === "pair" ? <Check size={12} /> : <Copy size={12} />}
              <span>{copiedId === "pair" ? "Copied" : "Copy JSON"}</span>
            </button>
          </div>
          <pre className="zbMessengerPairingPre">{pairingJson}</pre>
        </div>
      ) : null}

      {/* Configured Connectors List */}
      <div className="zbMessengerSectionLabel">
        Configured Connectors ({connectors.length})
      </div>

      {loading ? (
        <div className="zbCard" style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13 }}>
          <Loader2 size={14} className="zbSpin" />
          <span>Loading connectors…</span>
        </div>
      ) : connectors.length === 0 ? (
        <div className="zbCard zbMuted" style={{ fontSize: 13, lineHeight: 1.5 }}>
          No connectors configured yet. Click any connector above to view setup steps and connect it.
        </div>
      ) : (
        <div className="zbCard zbProviderList">
          {connectors.map((c, idx) => {
            const whUrl = webhookUrlFor(c);
            const busy = busyId === c.id;
            return (
              <div
                key={c.id}
                className={`zbProviderRow${idx > 0 ? " zbProviderRow--sep" : ""}`}
                style={{ display: "flex", flexDirection: "column", gap: 8 }}
              >
                <div className="zbProviderRowHead">
                  <div className="zbProviderRowInfo">
                    <div className="zbProviderRowTitleLine">
                      <ConnectorLogo kind={c.kind} size={20} />
                      <strong style={{ fontSize: 14, color: "var(--ink)" }}>{c.name}</strong>
                      <span className="zbBadge">{c.kind.replace("_", " ")}</span>
                      <span
                        className={`zbProviderStatus${c.running ? " zbProviderStatus--ok" : ""}`}
                      >
                        <span className="zbProviderDot" />
                        {c.running ? "Running" : "Stopped"}
                      </span>
                    </div>
                    <div className="zbMuted" style={{ fontSize: 12, marginTop: 2 }}>
                      In: {c.messagesIn} · Out: {c.messagesOut}
                      {c.allowedUsers.length > 0
                        ? ` · Allowlist: ${c.allowedUsers.join(", ")}`
                        : c.kind === "mobile_companion"
                          ? " · Token-authenticated device"
                          : " · Open DM (add Allowed Senders to lock down)"}
                    </div>
                  </div>

                  <div className="zbProviderRowActions">
                    <button
                      type="button"
                      className="zbBtn"
                      style={{ padding: "5px 9px", fontSize: 12 }}
                      disabled={busy}
                      onClick={() => void handleToggleRun(c)}
                    >
                      {busy ? (
                        <Loader2 size={12} className="zbSpin" />
                      ) : c.running ? (
                        <Square size={11.5} />
                      ) : (
                        <Play size={11.5} />
                      )}
                      <span>{c.running ? "Stop" : "Start"}</span>
                    </button>
                    <button
                      type="button"
                      className="zbBtn"
                      style={{ padding: "5px 9px", fontSize: 12 }}
                      disabled={busy}
                      onClick={() => void handleTest(c)}
                    >
                      <Zap size={11.5} />
                      <span>Test</span>
                    </button>
                    <button
                      type="button"
                      className="zbIconBtn"
                      title="Edit connector"
                      onClick={() => openEdit(c)}
                    >
                      <Pencil size={13} />
                    </button>
                    <button
                      type="button"
                      className="zbIconBtn"
                      title="Delete connector"
                      disabled={busy}
                      onClick={() => void handleDelete(c)}
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                </div>

                {whUrl ? (
                  <div className="zbMessengerWebhookRow">
                    <span className="zbMessengerWebhookText">Webhook: {whUrl}</span>
                    <button
                      type="button"
                      className="zbBtn"
                      style={{ padding: "2px 7px", fontSize: 11 }}
                      onClick={() => copyText(c.id, whUrl)}
                    >
                      {copiedId === c.id ? <Check size={11} /> : <Copy size={11} />}
                    </button>
                  </div>
                ) : null}

                {c.lastError ? (
                  <div style={{ fontSize: 12, color: "var(--err)", display: "flex", alignItems: "center", gap: 6 }}>
                    <AlertCircle size={12.5} />
                    <span>{c.lastError}</span>
                  </div>
                ) : null}

                {c.recentLog.length > 0 ? (
                  <div className="zbMessengerLogBox">
                    {c.recentLog.slice(0, 4).map((entry, i) => (
                      <div
                        key={i}
                        className={`zbMessengerLogRow${entry.ok ? "" : " zbMessengerLogRow--err"}`}
                      >
                        <span className="zbMessengerLogTime">{entry.time}</span>
                        <span className="zbMessengerLogDir">{entry.direction}</span>
                        <span className="zbMessengerLogSender">{entry.sender}:</span>
                        <span className="zbMessengerLogPreview">{entry.preview}</span>
                      </div>
                    ))}
                  </div>
                ) : null}
              </div>
            );
          })}
        </div>
      )}

      {/* Popup Modal for Adding / Editing a Connector */}
      {formOpen ? (
        <div
          className="zbModalBackdrop zbModalBackdrop--blur"
          role="dialog"
          aria-modal="true"
          aria-label={editingId ? `Edit ${activeMeta.label}` : `Connect ${activeMeta.label}`}
          onClick={(e) => {
            if (e.target === e.currentTarget) closeModal();
          }}
        >
          <div className="zbConnectorModal">
            <div className="zbConnectorModalHeader">
              <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
                <ConnectorLogo kind={kind} size={22} />
                <h3 className="zbCardTitle" style={{ fontSize: 15.5, margin: 0 }}>
                  {editingId ? `Edit ${activeMeta.label}` : `Connect ${activeMeta.label}`}
                </h3>
                <span className={`zbMessengerTransport zbMessengerTransport--${activeMeta.transport}`}>
                  {activeMeta.transport}
                </span>
                <span className="zbBadge">{activeMeta.badge}</span>
              </div>
              <button
                type="button"
                className="zbIconBtn"
                style={{ width: 32, padding: 0 }}
                aria-label="Close connector setup"
                onClick={closeModal}
              >
                <X size={16} />
              </button>
            </div>

            <form
              className="zbConnectorModalForm"
              onSubmit={(e) => {
                e.preventDefault();
                void handleSave(false);
              }}
            >
              <div className="zbConnectorModalBody">
                <div className="zbMuted" style={{ fontSize: 12.5, lineHeight: 1.45 }}>
                  {activeMeta.summary}
                </div>
                <div className="zbMessengerCardFree">{activeMeta.freeNote}</div>

                {activeMeta.setupSteps.length > 0 ? (
                  <div className="zbMessengerSetupBox">
                    <div className="zbMessengerSetupTitle" style={{ justifyContent: "space-between", width: "100%" }}>
                      <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                        <Info size={13} style={{ color: "var(--accent)" }} />
                        <span>Quick setup</span>
                      </span>
                      <button
                        type="button"
                        className="zbBtn"
                        style={{ padding: "2px 8px", fontSize: 11 }}
                        onClick={() => openDocsLink(activeDocsUrl)}
                      >
                        <ExternalLink size={11} />
                        <span>Full guide</span>
                      </button>
                    </div>
                    <ol className="zbMessengerSetupList">
                      {activeMeta.setupSteps.map((step, idx) => (
                        <li key={idx}>{step}</li>
                      ))}
                    </ol>
                  </div>
                ) : null}

                {editingRecord && webhookUrlFor(editingRecord) ? (
                  <div className="zbMessengerWebhookRow">
                    <span className="zbMessengerWebhookText">
                      Webhook: {webhookUrlFor(editingRecord)}
                    </span>
                    <button
                      type="button"
                      className="zbBtn"
                      style={{ padding: "2px 7px", fontSize: 11 }}
                      onClick={() => copyText(`modal-${editingRecord.id}`, webhookUrlFor(editingRecord) || "")}
                    >
                      {copiedId === `modal-${editingRecord.id}` ? <Check size={11} /> : <Copy size={11} />}
                    </button>
                  </div>
                ) : null}

                {feedback ? (
                  <div
                    className={`zbCard zbMessengerFeedback ${
                      feedback.ok ? "zbMessengerFeedback--ok" : "zbMessengerFeedback--err"
                    }`}
                  >
                    {feedback.ok ? <Check size={14} /> : <AlertCircle size={14} />}
                    <span>{feedback.text}</span>
                  </div>
                ) : null}

                <div className="zbField">
                  <label className="zbLabel">Connector Name</label>
                  <input
                    className="zbInput"
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                    placeholder={`e.g., Personal ${activeMeta.label}`}
                  />
                </div>

                <div className={activeMeta.fields.length > 1 ? "zbGrid2" : undefined}>
                  {activeMeta.fields.map((field) => {
                    const secretMeta = field.secret ? editingRecord?.secrets[field.key] : undefined;
                    const value = fieldValues[field.key] ?? "";
                    return (
                      <div key={field.key} className="zbField">
                        <label className="zbLabel">
                          {field.label}
                          {field.secret && editingId ? " — leave blank to keep existing" : ""}
                        </label>
                        {field.options ? (
                          <CustomSelect
                            ariaLabel={field.label}
                            block
                            value={value || field.defaultValue || field.options[0]?.value || ""}
                            options={field.options.map((opt) => ({
                              value: opt.value,
                              label: opt.label,
                            }))}
                            onChange={(next) =>
                              setFieldValues((prev) => ({ ...prev, [field.key]: next }))
                            }
                          />
                        ) : (
                          <input
                            type={field.secret ? "password" : "text"}
                            className="zbInput"
                            value={value}
                            required={Boolean(field.required && !(field.secret && editingId))}
                            onChange={(e) =>
                              setFieldValues((prev) => ({ ...prev, [field.key]: e.target.value }))
                            }
                            placeholder={
                              secretMeta?.configured
                                ? `Saved (${secretMeta.masked})`
                                : field.placeholder
                            }
                          />
                        )}
                      </div>
                    );
                  })}
                </div>

                {activeMeta.transport !== "mobile" ? (
                  <div className="zbField">
                    <label className="zbLabel" style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      <Shield size={12} style={{ color: "var(--accent)" }} />
                      <span>Allowed Senders (comma-separated user IDs, phone numbers, or @usernames)</span>
                    </label>
                    <input
                      className="zbInput"
                      value={allowedUsersText}
                      onChange={(e) => setAllowedUsersText(e.target.value)}
                      placeholder="e.g., 123456789, @yourhandle, +15551234567"
                    />
                  </div>
                ) : null}

                <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12.5 }}>
                  <input
                    type="checkbox"
                    checked={enabled}
                    onChange={(e) => setEnabled(e.target.checked)}
                  />
                  <span>Auto-start connector on launch</span>
                </label>
              </div>

              <div className="zbConnectorModalFooter">
                {editingId && kind === "mobile_companion" ? (
                  <button
                    type="button"
                    className="zbBtn"
                    disabled={saving}
                    onClick={() => void handleSave(true)}
                  >
                    <RefreshCw size={12.5} />
                    <span>Rotate Pair Token</span>
                  </button>
                ) : null}
                <div style={{ marginLeft: "auto", display: "flex", gap: 8 }}>
                  <button type="button" className="zbBtn" onClick={closeModal}>
                    Cancel
                  </button>
                  <button type="submit" className="zbBtn zbBtn--primary" disabled={saving}>
                    {saving ? <Loader2 size={13} className="zbSpin" /> : <Plus size={13} />}
                    <span>{editingId ? "Save Changes" : "Create Connector"}</span>
                  </button>
                </div>
              </div>
            </form>
          </div>
        </div>
      ) : null}
    </div>
  );
}
