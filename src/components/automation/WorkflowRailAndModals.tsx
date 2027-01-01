import { useState, type Dispatch, type SetStateAction } from "react";
import {
  ChevronDown,
  ChevronRight,
  Copy,
  Globe,
  KeyRound,
  Loader2,
  Lock,
  Pencil,
  Plus,
  Search,
  ShieldCheck,
  Terminal,
  Trash2,
  Webhook,
  Workflow,
  X,
} from "lucide-react";
import {
  api,
  type CredentialKind,
  type CredentialPublicRecord,
  type WorkflowExecutionRecord,
  type WorkflowRecord,
} from "../../lib/api";
import { CustomSelect } from "../CustomSelect";

export function WorkflowLeftRail({
  filteredWorkflows,
  draft,
  loading,
  liveRunningIds,
  searchQuery,
  setSearchQuery,
  credentials,
  selectWorkflow,
  handleCreateWorkflow,
  handleDuplicateWorkflow,
  handleDeleteWorkflow,
  resetCredForm,
  setCredModalOpen,
}: {
  readonly filteredWorkflows: readonly WorkflowRecord[];
  readonly draft: WorkflowRecord | null;
  readonly loading: boolean;
  readonly liveRunningIds: ReadonlySet<string>;
  readonly searchQuery: string;
  readonly setSearchQuery: Dispatch<SetStateAction<string>>;
  readonly credentials: readonly CredentialPublicRecord[];
  readonly selectWorkflow: (wf: WorkflowRecord) => void;
  readonly handleCreateWorkflow: (kind: "blank" | "web_check" | "webhook_ai" | "sys_health") => Promise<void>;
  readonly handleDuplicateWorkflow: (wf: WorkflowRecord) => Promise<void>;
  readonly handleDeleteWorkflow: (wf: WorkflowRecord) => Promise<void>;
  readonly resetCredForm: () => void;
  readonly setCredModalOpen: Dispatch<SetStateAction<boolean>>;
}) {
  return (
    <>
      {/* LEFT RAIL: WORKFLOWS */}
      <aside className="zbFlowRail" aria-label="Workflows">
        <div className="zbFlowRailHead">
          <div className="zbFlowRailTitle">
            <Workflow size={15} style={{ color: "var(--accent)" }} />
            <span>Workflows</span>
          </div>
          <button
            type="button"
            className="zbBtn zbBtn--primary zbFlowNewBtn"
            onClick={() => void handleCreateWorkflow("blank")}
            title="Create blank workflow"
          >
            <Plus size={13} /> New
          </button>
        </div>

        <div className="zbFlowSearchWrap">
          <Search size={13} className="zbFlowSearchIcon" />
          <input
            type="text"
            className="zbFlowSearchInput"
            placeholder="Filter workflows…"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
          />
        </div>

        <div className="zbFlowRailList">
          {loading ? (
            <div className="zbFlowRailEmpty">
              <Loader2 size={15} className="zbSpin" /> Loading…
            </div>
          ) : filteredWorkflows.length === 0 ? (
            <div className="zbFlowRailEmpty">No workflows yet. Pick a template or ask your agent to build one.</div>
          ) : (
            filteredWorkflows.map((wf) => {
              const isSelected = wf.id === draft?.id;
              return (
                <div
                  key={wf.id}
                  className={`zbFlowWfItem${isSelected ? " zbFlowWfItem--active" : ""}`}
                  onClick={() => selectWorkflow(wf)}
                  role="button"
                  tabIndex={0}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      selectWorkflow(wf);
                    }
                  }}
                >
                  <div className="zbFlowWfTop">
                    <span
                      className={`zbFlowActiveDot${wf.active ? " zbFlowActiveDot--on" : ""}${liveRunningIds.has(wf.id) ? " zbFlowActiveDot--running" : ""}`}
                      title={
                        liveRunningIds.has(wf.id)
                          ? "Running now"
                          : wf.active
                            ? "Active"
                            : "Inactive"
                      }
                    />
                    <span className="zbFlowWfName">{wf.name}</span>
                    <div className="zbFlowWfActions">
                      <button
                        type="button"
                        className="zbFlowMiniIcon"
                        title="Duplicate workflow"
                        onClick={(e) => {
                          e.stopPropagation();
                          void handleDuplicateWorkflow(wf);
                        }}
                      >
                        <Copy size={12} />
                      </button>
                      <button
                        type="button"
                        className="zbFlowMiniIcon zbFlowMiniIcon--danger"
                        title="Delete workflow"
                        onClick={(e) => {
                          e.stopPropagation();
                          void handleDeleteWorkflow(wf);
                        }}
                      >
                        <Trash2 size={12} />
                      </button>
                    </div>
                  </div>
                  <div className="zbFlowWfMeta">
                    <span>{wf.nodes.length} node{wf.nodes.length === 1 ? "" : "s"}</span>
                    {wf.lastStatus ? (
                      <span className={`zbFlowRunTag zbFlowRunTag--${wf.lastStatus}`}>
                        {wf.lastStatus === "success" ? "OK" : "Err"}
                      </span>
                    ) : null}
                  </div>
                </div>
              );
            })
          )}
        </div>

        <div className="zbFlowTemplates">
          <button
            type="button"
            className="zbFlowCredRailBtn"
            onClick={() => {
              resetCredForm();
              setCredModalOpen(true);
            }}
            title="Manage DPAPI-encrypted API keys & secrets"
          >
            <span className="zbFlowCredRailLeft">
              <KeyRound size={13.5} style={{ color: "var(--accent)" }} />
              <span>Credentials</span>
            </span>
            <span className="zbFlowCredCount">{credentials.length}</span>
          </button>
          <div className="zbFlowTemplatesLabel">Templates</div>
          <button
            type="button"
            className="zbFlowTplBtn"
            onClick={() => void handleCreateWorkflow("web_check")}
          >
            <Globe size={13} /> Scheduled Web Check
          </button>
          <button
            type="button"
            className="zbFlowTplBtn"
            onClick={() => void handleCreateWorkflow("webhook_ai")}
          >
            <Webhook size={13} /> Webhook → AI → Notify
          </button>
          <button
            type="button"
            className="zbFlowTplBtn"
            onClick={() => void handleCreateWorkflow("sys_health")}
          >
            <Terminal size={13} /> System Health Check
          </button>
        </div>
      </aside>
    </>
  );
}

export function WorkflowExecutionsView({
  activeExecs,
  expandedExecId,
  setExpandedExecId,
  handleClearExecutions,
}: {
  readonly activeExecs: readonly WorkflowExecutionRecord[];
  readonly expandedExecId: string | null;
  readonly setExpandedExecId: Dispatch<SetStateAction<string | null>>;
  readonly handleClearExecutions: () => Promise<void>;
}) {
  return (
              <div className="zbFlowExecView">
                <div className="zbFlowExecHead">
                  <h3>Execution History</h3>
                  {activeExecs.length > 0 ? (
                    <button
                      type="button"
                      className="zbBtn"
                      onClick={() => void handleClearExecutions()}
                    >
                      <Trash2 size={13} /> Clear history
                    </button>
                  ) : null}
                </div>
                {activeExecs.length === 0 ? (
                  <div className="zbFlowRailEmpty" style={{ padding: 32 }}>
                    No executions yet. Click <strong>Execute</strong> to run this workflow.
                  </div>
                ) : (
                  <div className="zbFlowExecList">
                    {activeExecs.map((ex) => {
                      const open = expandedExecId === ex.id;
                      return (
                        <div key={ex.id} className="zbFlowExecCard">
                          <button
                            type="button"
                            className="zbFlowExecRow"
                            onClick={() => setExpandedExecId(open ? null : ex.id)}
                          >
                            {open ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                            <span className={`zbFlowRunTag zbFlowRunTag--${ex.status}`}>
                              {ex.status === "success" ? "Success" : "Error"}
                            </span>
                            <span className="zbFlowExecTrig">{ex.trigger}</span>
                            <span className="zbFlowExecTime">{ex.startedAt}</span>
                            <span className="zbFlowExecDur">
                              {ex.nodeRuns.length} step{ex.nodeRuns.length === 1 ? "" : "s"} · {ex.durationMs}ms
                            </span>
                          </button>
                          {open ? (
                            <div className="zbFlowExecSteps">
                              {ex.nodeRuns.map((nr, i) => (
                                <div key={`${ex.id}-${nr.nodeId}-${i}`} className="zbFlowExecStep">
                                  <div className="zbFlowExecStepHead">
                                    <strong>{nr.label}</strong>
                                    <span className="zbFlowExecTrig">{nr.nodeType}</span>
                                    {nr.branch && nr.branch !== "out" ? (
                                      <span className="zbFlowChipBtn">{nr.branch}</span>
                                    ) : null}
                                    {typeof nr.attempts === "number" && nr.attempts > 1 ? (
                                      <span className="zbFlowChipBtn">×{nr.attempts} tries</span>
                                    ) : null}
                                    <span className={`zbFlowRunTag zbFlowRunTag--${nr.status}`}>
                                      {nr.status} · {nr.durationMs}ms
                                    </span>
                                  </div>
                                  {nr.error ? (
                                    <div className="zbFlowErrBox">{nr.error}</div>
                                  ) : (
                                    <pre className="zbFlowJsonBox">
                                      {JSON.stringify(nr.output, null, 2)}
                                    </pre>
                                  )}
                                </div>
                              ))}
                            </div>
                          ) : null}
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
  );
}

export function useCredentialVaultState({
  setCredentials,
  onNotify,
}: {
  readonly setCredentials: Dispatch<SetStateAction<readonly CredentialPublicRecord[]>>;
  readonly onNotify?: (msg: string) => void;
}) {
  const [credModalOpen, setCredModalOpen] = useState(false);
  const [editingCredId, setEditingCredId] = useState<string | null>(null);
  const [credName, setCredName] = useState("");
  const [credKind, setCredKind] = useState<CredentialKind>("bearer_token");
  const [credToken, setCredToken] = useState("");
  const [credHeaderName, setCredHeaderName] = useState("X-API-Key");
  const [credApiKey, setCredApiKey] = useState("");
  const [credUsername, setCredUsername] = useState("");
  const [credPassword, setCredPassword] = useState("");
  const [credHeadersJson, setCredHeadersJson] = useState('{\n  "X-Custom-Header": ""\n}');
  const [credSecretValue, setCredSecretValue] = useState("");
  const [credSaving, setCredSaving] = useState(false);
  const [credError, setCredError] = useState<string | null>(null);

  function resetCredForm() {
    setEditingCredId(null);
    setCredName("");
    setCredKind("bearer_token");
    setCredToken("");
    setCredHeaderName("X-API-Key");
    setCredApiKey("");
    setCredUsername("");
    setCredPassword("");
    setCredHeadersJson('{\n  "X-Custom-Header": ""\n}');
    setCredSecretValue("");
    setCredError(null);
  }

  function startEditCredential(cred: CredentialPublicRecord) {
    setEditingCredId(cred.id);
    setCredName(cred.name);
    setCredKind(cred.kind);
    setCredHeaderName(cred.headerName || "X-API-Key");
    setCredToken("");
    setCredApiKey("");
    setCredUsername("");
    setCredPassword("");
    setCredHeadersJson('{\n  "X-Custom-Header": ""\n}');
    setCredSecretValue("");
    setCredError(null);
  }

  async function handleSaveCredential() {
    const trimmedName = credName.trim();
    if (!trimmedName) {
      setCredError("Credential name is required.");
      return;
    }
    let data: Record<string, unknown>;
    if (credKind === "bearer_token") {
      if (!credToken.trim()) {
        setCredError("Bearer token value is required.");
        return;
      }
      data = { token: credToken.trim() };
    } else if (credKind === "api_key_header") {
      if (!credHeaderName.trim() || !credApiKey.trim()) {
        setCredError("Header name and API key are required.");
        return;
      }
      data = { headerName: credHeaderName.trim(), apiKey: credApiKey.trim() };
    } else if (credKind === "basic_auth") {
      if (!credUsername.trim() || !credPassword) {
        setCredError("Username and password are required.");
        return;
      }
      data = { username: credUsername.trim(), password: credPassword };
    } else if (credKind === "custom_headers") {
      try {
        const parsed = JSON.parse(credHeadersJson);
        if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
          setCredError("Custom headers must be a JSON object.");
          return;
        }
      } catch {
        setCredError("Custom headers must be valid JSON.");
        return;
      }
      data = { headersJson: credHeadersJson };
    } else {
      if (!credSecretValue) {
        setCredError("Secret value is required.");
        return;
      }
      data = { value: credSecretValue };
    }
    setCredSaving(true);
    setCredError(null);
    try {
      const res = editingCredId
        ? await api.credentials.update(editingCredId, { name: trimmedName, kind: credKind, data })
        : await api.credentials.create({ name: trimmedName, kind: credKind, data });
      setCredentials(res.credentials);
      resetCredForm();
      onNotify?.(
        editingCredId
          ? `Rotated encrypted credential "${trimmedName}".`
          : `Saved encrypted credential "${trimmedName}".`,
      );
    } catch (err) {
      setCredError(err instanceof Error ? err.message : "Failed to save credential.");
    } finally {
      setCredSaving(false);
    }
  }

  async function handleDeleteCredential(cred: CredentialPublicRecord) {
    try {
      const res = await api.credentials.delete(cred.id);
      setCredentials(res.credentials);
      if (editingCredId === cred.id) {
        resetCredForm();
      }
      onNotify?.(`Deleted credential "${cred.name}".`);
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to delete credential.");
    }
  }

  return {
    credModalOpen,
    setCredModalOpen,
    editingCredId,
    credName,
    setCredName,
    credKind,
    setCredKind,
    credToken,
    setCredToken,
    credHeaderName,
    setCredHeaderName,
    credApiKey,
    setCredApiKey,
    credUsername,
    setCredUsername,
    credPassword,
    setCredPassword,
    credHeadersJson,
    setCredHeadersJson,
    credSecretValue,
    setCredSecretValue,
    credSaving,
    credError,
    resetCredForm,
    startEditCredential,
    handleSaveCredential,
    handleDeleteCredential,
  };
}

export type CredentialVaultState = ReturnType<typeof useCredentialVaultState>;

export function CredentialVaultModal({
  vault,
  credentials,
  copiedId,
  copyText,
}: {
  readonly vault: CredentialVaultState;
  readonly credentials: readonly CredentialPublicRecord[];
  readonly copiedId: string | null;
  readonly copyText: (id: string, val: string) => void;
}) {
  const {
    credModalOpen, setCredModalOpen, editingCredId,
    credName, setCredName, credKind, setCredKind,
    credToken, setCredToken, credHeaderName, setCredHeaderName,
    credApiKey, setCredApiKey, credUsername, setCredUsername,
    credPassword, setCredPassword, credHeadersJson, setCredHeadersJson,
    credSecretValue, setCredSecretValue, credSaving, credError,
    resetCredForm, startEditCredential, handleSaveCredential, handleDeleteCredential,
  } = vault;
  return (
    <>
      {credModalOpen ? (
        <div
          className="zbFlowModalBackdrop"
          role="dialog"
          aria-modal="true"
          aria-label="Encrypted Credential Vault"
          onClick={(e) => {
            if (e.target === e.currentTarget) setCredModalOpen(false);
          }}
        >
          <div className="zbFlowModal">
            <div className="zbFlowModalHead">
              <div className="zbFlowModalTitle">
                <Lock size={15} style={{ color: "var(--accent)" }} />
                <span>Credential Vault</span>
                <span className="zbFlowEncBadge">
                  <ShieldCheck size={11} /> DPAPI Encrypted
                </span>
              </div>
              <button
                type="button"
                className="zbFlowMiniIcon"
                aria-label="Close credential vault"
                onClick={() => setCredModalOpen(false)}
              >
                <X size={15} />
              </button>
            </div>

            <div className="zbFlowModalBody">
              <div className="zbFlowCredListCol">
                <p className="zbFlowCredNote">
                  Secrets are encrypted at rest with OS user-bound Windows DPAPI (
                  <code>dpapi:v1</code>), decrypted only in memory during node execution, and
                  redacted from logs and AI outputs.
                </p>

                {credentials.length === 0 ? (
                  <div className="zbFlowRailEmpty" style={{ padding: "18px 8px" }}>
                    No saved credentials yet. Add an API key, bearer token, or header secret on the
                    right.
                  </div>
                ) : (
                  credentials.map((cr) => {
                    const tokenRef = `{{cred:${cr.name}}}`;
                    return (
                      <div
                        key={cr.id}
                        className={`zbFlowCredCard${editingCredId === cr.id ? " zbFlowCredCard--editing" : ""}`}
                      >
                        <div className="zbFlowCredCardTop">
                          <span className="zbFlowCredName">{cr.name}</span>
                          <div style={{ display: "inline-flex", gap: 4 }}>
                            <button
                              type="button"
                              className="zbFlowMiniIcon"
                              title="Rotate / edit secret"
                              onClick={() => startEditCredential(cr)}
                            >
                              <Pencil size={12} />
                            </button>
                            <button
                              type="button"
                              className="zbFlowMiniIcon zbFlowMiniIcon--danger"
                              title="Delete credential"
                              onClick={() => void handleDeleteCredential(cr)}
                            >
                              <Trash2 size={12} />
                            </button>
                          </div>
                        </div>
                        <div className="zbFlowCredHint">{cr.maskedHint}</div>
                        <div className="zbFlowCredCardMeta">
                          <span className="zbFlowCredKindTag">{cr.kind.replace(/_/g, " ")}</span>
                          <button
                            type="button"
                            className="zbFlowChipBtn"
                            onClick={() => copyText(`cred-ref-${cr.id}`, tokenRef)}
                            title="Copy template reference for HTTP Request or PowerShell"
                          >
                            {copiedId === `cred-ref-${cr.id}` ? "Copied!" : tokenRef}
                          </button>
                        </div>
                      </div>
                    );
                  })
                )}
              </div>

              <div className="zbFlowCredFormCol">
                <div className="zbFlowCredRowHead">
                  <strong style={{ fontSize: 12.5, color: "var(--ink)" }}>
                    {editingCredId ? "Rotate credential" : "Add credential"}
                  </strong>
                  {editingCredId ? (
                    <button type="button" className="zbFlowLinkBtn" onClick={resetCredForm}>
                      Cancel edit
                    </button>
                  ) : null}
                </div>

                <label className="zbFlowFieldLabel">Name</label>
                <input
                  type="text"
                  className="zbFlowInput"
                  placeholder="e.g. GitHub API"
                  value={credName}
                  onChange={(e) => setCredName(e.target.value)}
                />

                <label className="zbFlowFieldLabel">Type</label>
                <CustomSelect
                  ariaLabel="Credential type"
                  block
                  value={credKind}
                  options={[
                    { value: "bearer_token", label: "Bearer Token", hint: "Authorization header" },
                    { value: "api_key_header", label: "API Key Header", hint: "Custom header" },
                    { value: "basic_auth", label: "Basic Auth", hint: "User & password" },
                    { value: "custom_headers", label: "Custom Headers JSON", hint: "Multiple headers" },
                    { value: "secret_text", label: "Secret Text", hint: "{{cred:name}}" },
                  ]}
                  onChange={(v) => setCredKind(v as CredentialKind)}
                />

                {credKind === "bearer_token" ? (
                  <>
                    <label className="zbFlowFieldLabel">Bearer token</label>
                    <input
                      type="password"
                      className="zbFlowInput"
                      placeholder={editingCredId ? "Enter new token to rotate" : "sk-... or token"}
                      value={credToken}
                      onChange={(e) => setCredToken(e.target.value)}
                    />
                  </>
                ) : null}

                {credKind === "api_key_header" ? (
                  <>
                    <label className="zbFlowFieldLabel">Header name</label>
                    <input
                      type="text"
                      className="zbFlowInput"
                      placeholder="X-API-Key"
                      value={credHeaderName}
                      onChange={(e) => setCredHeaderName(e.target.value)}
                    />
                    <label className="zbFlowFieldLabel">API key value</label>
                    <input
                      type="password"
                      className="zbFlowInput"
                      placeholder={editingCredId ? "Enter new key to rotate" : "Secret value"}
                      value={credApiKey}
                      onChange={(e) => setCredApiKey(e.target.value)}
                    />
                  </>
                ) : null}

                {credKind === "basic_auth" ? (
                  <>
                    <label className="zbFlowFieldLabel">Username</label>
                    <input
                      type="text"
                      className="zbFlowInput"
                      value={credUsername}
                      onChange={(e) => setCredUsername(e.target.value)}
                    />
                    <label className="zbFlowFieldLabel">Password</label>
                    <input
                      type="password"
                      className="zbFlowInput"
                      placeholder={editingCredId ? "Enter new password" : "Password"}
                      value={credPassword}
                      onChange={(e) => setCredPassword(e.target.value)}
                    />
                  </>
                ) : null}

                {credKind === "custom_headers" ? (
                  <>
                    <label className="zbFlowFieldLabel">Headers JSON object</label>
                    <textarea
                      className="zbFlowTextarea zbFlowTextarea--mono"
                      rows={4}
                      value={credHeadersJson}
                      onChange={(e) => setCredHeadersJson(e.target.value)}
                    />
                  </>
                ) : null}

                {credKind === "secret_text" ? (
                  <>
                    <label className="zbFlowFieldLabel">Secret value</label>
                    <input
                      type="password"
                      className="zbFlowInput"
                      placeholder={editingCredId ? "Enter new secret" : "Secret text"}
                      value={credSecretValue}
                      onChange={(e) => setCredSecretValue(e.target.value)}
                    />
                  </>
                ) : null}

                {credError ? <div className="zbFlowErrBox">{credError}</div> : null}

                <button
                  type="button"
                  className="zbBtn zbBtn--primary"
                  disabled={credSaving}
                  onClick={() => void handleSaveCredential()}
                  style={{ marginTop: 4, justifyContent: "center" }}
                >
                  {credSaving ? <Loader2 size={13} className="zbSpin" /> : <ShieldCheck size={13} />}
                  {editingCredId ? "Save rotated secret" : "Encrypt & save"}
                </button>
              </div>
            </div>
          </div>
        </div>
      ) : null}
    </>
  );
}
