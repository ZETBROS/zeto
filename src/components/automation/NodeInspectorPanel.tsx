import type { Dispatch, SetStateAction } from "react";
import {
  Check,
  Copy,
  Trash2,
  X,
} from "lucide-react";
import type {
  CredentialPublicRecord,
  WorkflowNode,
  WorkflowNodeRun,
  WorkflowRecord,
} from "../../lib/api";
import type { ChatItem, McpServerItem } from "../../types";
import { CustomSelect } from "../CustomSelect";
import { IF_OPERATORS, NODE_SPECS, SCHEDULE_PRESETS, SPEC_MAP } from "./workflowSpecs";

export function NodeInspectorPanel({
  selectedNode,
  draft,
  lastRunByNode,
  setSelectedNodeId,
  deleteNode,
  updateNodeLabel,
  updateNodeConfig,
  webhookUrl,
  copiedId,
  copyText,
  schedulePreview,
  modelOptions,
  credOptions,
  credentials,
  mcpServers,
  agentChats,
  resetCredForm,
  setCredModalOpen,
}: {
  readonly selectedNode: WorkflowNode;
  readonly draft: WorkflowRecord;
  readonly lastRunByNode: ReadonlyMap<string, WorkflowNodeRun>;
  readonly setSelectedNodeId: Dispatch<SetStateAction<string | null>>;
  readonly deleteNode: (nodeId: string) => void;
  readonly updateNodeLabel: (nodeId: string, label: string) => void;
  readonly updateNodeConfig: (nodeId: string, key: string, value: unknown) => void;
  readonly webhookUrl: string;
  readonly copiedId: string | null;
  readonly copyText: (id: string, val: string) => void;
  readonly schedulePreview: { readonly expr: string; readonly timezone: string; readonly nextRuns: readonly string[] } | null;
  readonly modelOptions: readonly { readonly value: string; readonly label: string; readonly hint?: string }[];
  readonly credOptions: readonly { readonly value: string; readonly label: string; readonly hint?: string }[];
  readonly credentials: readonly CredentialPublicRecord[];
  readonly mcpServers: readonly McpServerItem[];
  readonly agentChats: readonly ChatItem[];
  readonly resetCredForm: () => void;
  readonly setCredModalOpen: Dispatch<SetStateAction<boolean>>;
}) {
  return (
    <>
                {selectedNode ? (() => {
                  const spec = SPEC_MAP.get(selectedNode.type) ?? NODE_SPECS[0];
                  const Icon = spec.icon;
                  const c = selectedNode.config ?? {};
                  const str = (k: string) => (typeof c[k] === "string" ? (c[k] as string) : "");
                  const nodeRun = lastRunByNode.get(selectedNode.id);

                  return (
                    <aside className="zbFlowInspector" aria-label="Node settings">
                      <div className="zbFlowInspHead">
                        <span
                          className="zbFlowNodeIcon"
                          style={{ color: spec.accent, background: `${spec.accent}1e` }}
                        >
                          <Icon size={15} />
                        </span>
                        <div className="zbFlowInspTitleWrap">
                          <input
                            type="text"
                            className="zbFlowInspTitleInput"
                            value={selectedNode.label}
                            onChange={(e) => updateNodeLabel(selectedNode.id, e.target.value)}
                          />
                          <span className="zbFlowInspType">{spec.label}</span>
                        </div>
                        <button
                          type="button"
                          className="zbFlowMiniIcon zbFlowMiniIcon--danger"
                          title="Delete node"
                          onClick={() => deleteNode(selectedNode.id)}
                        >
                          <Trash2 size={13.5} />
                        </button>
                        <button
                          type="button"
                          className="zbFlowMiniIcon"
                          title="Close inspector"
                          onClick={() => setSelectedNodeId(null)}
                        >
                          <X size={14} />
                        </button>
                      </div>

                      <div className="zbFlowInspBody">
                        {selectedNode.type === "trigger_manual" ? (
                          <p className="zbFlowHint">
                            Starts when you click <strong>Execute</strong> in the top toolbar.
                          </p>
                        ) : null}

                        {selectedNode.type === "trigger_schedule" ? (
                          <>
                            <label className="zbFlowFieldLabel">Schedule expression</label>
                            <input
                              type="text"
                              className="zbFlowInput"
                              value={str("schedule")}
                              placeholder="Daily at 09:00 or */15 * * * *"
                              onChange={(e) => updateNodeConfig(selectedNode.id, "schedule", e.target.value)}
                            />
                            <div className="zbFlowPresetRow">
                              {SCHEDULE_PRESETS.map((p) => (
                                <button
                                  key={p}
                                  type="button"
                                  className="zbFlowChipBtn"
                                  onClick={() => updateNodeConfig(selectedNode.id, "schedule", p)}
                                >
                                  {p}
                                </button>
                              ))}
                            </div>
                            <label className="zbFlowCheckRow">
                              <input
                                type="checkbox"
                                checked={Boolean(c.catchUp)}
                                onChange={(e) =>
                                  updateNodeConfig(selectedNode.id, "catchUp", e.target.checked)
                                }
                              />
                              <span>Catch up missed run after restart (within 24h)</span>
                            </label>
                            {schedulePreview && schedulePreview.nextRuns.length > 0 ? (
                              <div className="zbFlowVarBox" style={{ padding: 8 }}>
                                <div className="zbFlowVarLabel">
                                  Next runs · {schedulePreview.timezone}
                                </div>
                                {schedulePreview.nextRuns.map((ts) => (
                                  <div
                                    key={ts}
                                    style={{
                                      fontFamily: "var(--font-mono)",
                                      fontSize: 11,
                                      color: "var(--ink-secondary)",
                                    }}
                                  >
                                    {ts}
                                  </div>
                                ))}
                              </div>
                            ) : null}
                            <p className="zbFlowHint">
                              Turn <strong>Active</strong> on in the top bar for automatic background runs.
                            </p>
                          </>
                        ) : null}

                        {selectedNode.type === "trigger_app_event" ? (
                          <>
                            <label className="zbFlowFieldLabel">Event</label>
                            <CustomSelect
                              ariaLabel="App event trigger"
                              block
                              value={str("event") || "chat_completed"}
                              options={[
                                { value: "chat_completed", label: "Chat turn completed", hint: "Any chat/MA" },
                                { value: "memory_saved", label: "Memory saved", hint: "MA / Groupie" },
                                { value: "hook_on_stop", label: "Lifecycle hook OnStop", hint: "Hook event" },
                                { value: "workflow_finished", label: "Another workflow finished", hint: "Chained" },
                              ]}
                              onChange={(v) => updateNodeConfig(selectedNode.id, "event", v)}
                            />
                            <p className="zbFlowHint">
                              Keep <strong>Active</strong> on so Zeto automatically triggers this flow
                              whenever the selected event fires.
                            </p>
                          </>
                        ) : null}

                        {selectedNode.type === "browser_action" ? (
                          <>
                            <label className="zbFlowFieldLabel">Action</label>
                            <CustomSelect
                              ariaLabel="Browser action"
                              block
                              value={str("action") || "navigate"}
                              options={[
                                { value: "navigate", label: "Navigate URL", hint: "Open page" },
                                { value: "snapshot", label: "AXTree Snapshot", hint: "Fast refs" },
                                { value: "read_dom", label: "Read DOM text", hint: "Extract text" },
                                { value: "click", label: "Click element", hint: "CSS or ref" },
                                { value: "type", label: "Type text", hint: "Fill input" },
                                { value: "close", label: "Close browser", hint: "Cleanup" },
                              ]}
                              onChange={(v) => updateNodeConfig(selectedNode.id, "action", v)}
                            />
                            {(str("action") || "navigate") === "navigate" ? (
                              <>
                                <label className="zbFlowFieldLabel">URL</label>
                                <input
                                  type="text"
                                  className="zbFlowInput"
                                  placeholder="https://example.com"
                                  value={str("url")}
                                  onChange={(e) =>
                                    updateNodeConfig(selectedNode.id, "url", e.target.value)
                                  }
                                />
                              </>
                            ) : null}
                            {(str("action") || "") === "click" ||
                            (str("action") || "") === "type" ? (
                              <>
                                <label className="zbFlowFieldLabel">Selector or ref</label>
                                <input
                                  type="text"
                                  className="zbFlowInput"
                                  placeholder="e1 or #search"
                                  value={str("selector")}
                                  onChange={(e) =>
                                    updateNodeConfig(selectedNode.id, "selector", e.target.value)
                                  }
                                />
                              </>
                            ) : null}
                            {(str("action") || "") === "type" ? (
                              <>
                                <label className="zbFlowFieldLabel">Text</label>
                                <input
                                  type="text"
                                  className="zbFlowInput"
                                  value={str("text")}
                                  onChange={(e) =>
                                    updateNodeConfig(selectedNode.id, "text", e.target.value)
                                  }
                                />
                              </>
                            ) : null}
                          </>
                        ) : null}

                        {selectedNode.type === "run_agent" ? (
                          <>
                            <label className="zbFlowFieldLabel">Target agent / chat</label>
                            <CustomSelect
                              ariaLabel="Target agent"
                              block
                              value={str("chatId") || "head-assistant"}
                              options={[
                                { value: "head-assistant", label: "Zeto (Main Assistant)", hint: "MA" },
                                ...agentChats.map((ch) => ({
                                  value: ch.id,
                                  label: ch.title || ch.id,
                                  hint: ch.id.startsWith("agent-") ? "Agent" : "Chat",
                                })),
                              ]}
                              onChange={(v) => updateNodeConfig(selectedNode.id, "chatId", v)}
                            />
                            <label className="zbFlowFieldLabel">Permission level</label>
                            <CustomSelect
                              ariaLabel="Agent permission level"
                              block
                              value={str("permissionLevel") || "sandbox"}
                              options={[
                                { value: "sandbox", label: "Sandbox", hint: "Read-only" },
                                { value: "standard", label: "Standard", hint: "Workspace" },
                                { value: "full", label: "Full Access", hint: "Unrestricted" },
                              ]}
                              onChange={(v) =>
                                updateNodeConfig(selectedNode.id, "permissionLevel", v)
                              }
                            />
                            <label className="zbFlowFieldLabel">Prompt</label>
                            <textarea
                              className="zbFlowTextarea"
                              rows={4}
                              value={str("prompt")}
                              onChange={(e) =>
                                updateNodeConfig(selectedNode.id, "prompt", e.target.value)
                              }
                            />
                          </>
                        ) : null}

                        {selectedNode.type === "mcp_tool" ? (
                          <>
                            <label className="zbFlowFieldLabel">MCP server</label>
                            <CustomSelect
                              ariaLabel="MCP server"
                              block
                              value={str("serverId")}
                              options={[
                                { value: "", label: "Select MCP server…", hint: `${mcpServers.length} configured` },
                                ...mcpServers.map((s) => ({
                                  value: s.id,
                                  label: s.name,
                                  hint: s.transport || "mcp",
                                })),
                              ]}
                              onChange={(v) => updateNodeConfig(selectedNode.id, "serverId", v)}
                            />
                            <label className="zbFlowFieldLabel">Tool name</label>
                            <input
                              type="text"
                              className="zbFlowInput"
                              placeholder="e.g. list_issues"
                              value={str("toolName")}
                              onChange={(e) =>
                                updateNodeConfig(selectedNode.id, "toolName", e.target.value)
                              }
                            />
                            <label className="zbFlowFieldLabel">Arguments (JSON object)</label>
                            <textarea
                              className="zbFlowTextarea zbFlowTextarea--mono"
                              rows={3}
                              value={str("argsJson")}
                              onChange={(e) =>
                                updateNodeConfig(selectedNode.id, "argsJson", e.target.value)
                              }
                            />
                          </>
                        ) : null}

                        {selectedNode.type === "trigger_webhook" ? (() => {
                          const authMode = str("authMode") || "none";
                          const customHeader =
                            str("headerName") ||
                            (authMode === "hmac_sha256"
                              ? "X-Zeto-Signature-256"
                              : "X-Webhook-Token");
                          const authLine =
                            authMode === "bearer"
                              ? ` \\\n  -H "Authorization: Bearer <SECRET>"`
                              : authMode === "header"
                                ? ` \\\n  -H "${customHeader}: <SECRET>"`
                                : authMode === "hmac_sha256"
                                  ? ` \\\n  -H "${customHeader}: sha256=<HMAC_HEX>"`
                                  : "";
                          return (
                            <>
                              {!draft.active ? (
                                <div className="zbFlowErrBox">
                                  Webhook is blocked while this workflow is{" "}
                                  <strong>Inactive</strong>. Toggle <strong>Active</strong> on in
                                  the toolbar to accept calls.
                                </div>
                              ) : null}
                              <label className="zbFlowFieldLabel">Webhook Endpoint</label>
                              <div className="zbFlowCopyRow">
                                <input type="text" className="zbFlowInput" readOnly value={webhookUrl} />
                                <button
                                  type="button"
                                  className="zbBtn"
                                  onClick={() => copyText("wh", webhookUrl)}
                                >
                                  {copiedId === "wh" ? <Check size={13} /> : <Copy size={13} />}
                                </button>
                              </div>
                              <label className="zbFlowFieldLabel">Authentication</label>
                              <CustomSelect
                                ariaLabel="Webhook authentication mode"
                                block
                                value={authMode}
                                options={[
                                  { value: "none", label: "None (local only)", hint: "Open" },
                                  { value: "bearer", label: "Bearer Token", hint: "Authorization" },
                                  { value: "header", label: "Custom Header", hint: "Exact match" },
                                  {
                                    value: "hmac_sha256",
                                    label: "HMAC-SHA256",
                                    hint: "Signed body",
                                  },
                                ]}
                                onChange={(v) => updateNodeConfig(selectedNode.id, "authMode", v)}
                              />
                              {authMode !== "none" ? (
                                <>
                                  <div className="zbFlowCredRowHead">
                                    <label className="zbFlowFieldLabel" style={{ margin: 0 }}>
                                      Secret credential
                                    </label>
                                    <button
                                      type="button"
                                      className="zbFlowLinkBtn"
                                      onClick={() => {
                                        resetCredForm();
                                        setCredModalOpen(true);
                                      }}
                                    >
                                      Manage vault
                                    </button>
                                  </div>
                                  <CustomSelect
                                    ariaLabel="Webhook secret credential"
                                    block
                                    value={str("credentialId")}
                                    options={credOptions}
                                    onChange={(v) =>
                                      updateNodeConfig(selectedNode.id, "credentialId", v)
                                    }
                                  />
                                  {authMode === "header" || authMode === "hmac_sha256" ? (
                                    <>
                                      <label className="zbFlowFieldLabel">Header name</label>
                                      <input
                                        type="text"
                                        className="zbFlowInput"
                                        placeholder={
                                          authMode === "hmac_sha256"
                                            ? "X-Zeto-Signature-256"
                                            : "X-Webhook-Token"
                                        }
                                        value={str("headerName")}
                                        onChange={(e) =>
                                          updateNodeConfig(
                                            selectedNode.id,
                                            "headerName",
                                            e.target.value,
                                          )
                                        }
                                      />
                                    </>
                                  ) : null}
                                  {!str("credentialId") ? (
                                    <p className="zbFlowHint" style={{ color: "#f43f5e" }}>
                                      Requests are rejected until a secret credential is selected.
                                    </p>
                                  ) : null}
                                </>
                              ) : null}
                              <pre className="zbFlowCodeHint">{`curl -X POST "${webhookUrl}" \\\n  -H "Content-Type: application/json"${authLine} \\\n  -d '{"event":"ping","message":"hello"}'`}</pre>
                            </>
                          );
                        })() : null}

                        {selectedNode.type === "http_request" ? (
                          <>
                            <div className="zbFlowCredRowHead">
                              <label className="zbFlowFieldLabel" style={{ margin: 0 }}>
                                Credential (encrypted)
                              </label>
                              <button
                                type="button"
                                className="zbFlowLinkBtn"
                                onClick={() => {
                                  resetCredForm();
                                  setCredModalOpen(true);
                                }}
                              >
                                Manage vault
                              </button>
                            </div>
                            <CustomSelect
                              ariaLabel="Encrypted credential"
                              block
                              value={str("credentialId")}
                              options={credOptions}
                              onChange={(v) => updateNodeConfig(selectedNode.id, "credentialId", v)}
                            />
                            <label className="zbFlowFieldLabel">Method</label>
                            <CustomSelect
                              ariaLabel="HTTP method"
                              block
                              value={str("method") || "GET"}
                              options={[
                                { value: "GET", label: "GET" },
                                { value: "POST", label: "POST" },
                                { value: "PUT", label: "PUT" },
                                { value: "DELETE", label: "DELETE" },
                              ]}
                              onChange={(v) => updateNodeConfig(selectedNode.id, "method", v)}
                            />
                            <label className="zbFlowFieldLabel">URL</label>
                            <input
                              type="text"
                              className="zbFlowInput"
                              value={str("url")}
                              placeholder="https://api.example.com/data"
                              onChange={(e) => updateNodeConfig(selectedNode.id, "url", e.target.value)}
                            />
                            <label className="zbFlowFieldLabel">Headers (JSON object)</label>
                            <textarea
                              className="zbFlowTextarea"
                              rows={2}
                              placeholder='{"Authorization":"Bearer ..."}'
                              value={str("headersJson")}
                              onChange={(e) => updateNodeConfig(selectedNode.id, "headersJson", e.target.value)}
                            />
                            {(str("method") || "GET") !== "GET" ? (
                              <>
                                <label className="zbFlowFieldLabel">Body (JSON or text)</label>
                                <textarea
                                  className="zbFlowTextarea"
                                  rows={3}
                                  placeholder='{"text":"{{output}}"}'
                                  value={str("body")}
                                  onChange={(e) => updateNodeConfig(selectedNode.id, "body", e.target.value)}
                                />
                              </>
                            ) : null}
                          </>
                        ) : null}

                        {selectedNode.type === "ai_agent" ? (
                          <>
                            <label className="zbFlowFieldLabel">Model</label>
                            <CustomSelect
                              ariaLabel="AI node model"
                              block
                              value={str("modelId")}
                              options={modelOptions}
                              onChange={(v) => updateNodeConfig(selectedNode.id, "modelId", v)}
                            />
                            <label className="zbFlowFieldLabel">System prompt</label>
                            <textarea
                              className="zbFlowTextarea"
                              rows={2}
                              value={str("systemPrompt")}
                              onChange={(e) => updateNodeConfig(selectedNode.id, "systemPrompt", e.target.value)}
                            />
                            <label className="zbFlowFieldLabel">Prompt (supports {"{{output}}"}, {"{{json}}"})</label>
                            <textarea
                              className="zbFlowTextarea"
                              rows={4}
                              value={str("prompt")}
                              onChange={(e) => updateNodeConfig(selectedNode.id, "prompt", e.target.value)}
                            />
                          </>
                        ) : null}

                        {selectedNode.type === "powershell" ? (
                          <>
                            <label className="zbFlowFieldLabel">Command</label>
                            <textarea
                              className="zbFlowTextarea zbFlowTextarea--mono"
                              rows={4}
                              value={str("command")}
                              onChange={(e) => updateNodeConfig(selectedNode.id, "command", e.target.value)}
                            />
                            <label className="zbFlowFieldLabel">Working directory (optional)</label>
                            <input
                              type="text"
                              className="zbFlowInput"
                              placeholder="Workspace folder path"
                              value={str("cwd")}
                              onChange={(e) => updateNodeConfig(selectedNode.id, "cwd", e.target.value)}
                            />
                            <label className="zbFlowFieldLabel">Permission level</label>
                            <CustomSelect
                              ariaLabel="PowerShell permission"
                              block
                              value={str("permissionLevel") || "full"}
                              options={[
                                { value: "sandbox", label: "Sandbox (read-only)" },
                                { value: "standard", label: "Standard" },
                                { value: "full", label: "Full access" },
                              ]}
                              onChange={(v) => updateNodeConfig(selectedNode.id, "permissionLevel", v)}
                            />
                          </>
                        ) : null}

                        {selectedNode.type === "if_condition" ? (
                          <>
                            <label className="zbFlowFieldLabel">Field path</label>
                            <input
                              type="text"
                              className="zbFlowInput"
                              value={str("field") || "output"}
                              placeholder="output or status or body.ok"
                              onChange={(e) => updateNodeConfig(selectedNode.id, "field", e.target.value)}
                            />
                            <label className="zbFlowFieldLabel">Operator</label>
                            <CustomSelect
                              ariaLabel="IF operator"
                              block
                              value={str("operator") || "contains"}
                              options={IF_OPERATORS}
                              onChange={(v) => updateNodeConfig(selectedNode.id, "operator", v)}
                            />
                            <label className="zbFlowFieldLabel">Value</label>
                            <input
                              type="text"
                              className="zbFlowInput"
                              value={str("value")}
                              onChange={(e) => updateNodeConfig(selectedNode.id, "value", e.target.value)}
                            />
                            <p className="zbFlowHint">
                              Drag from green <strong>T</strong> (true) or red <strong>F</strong> (false) port to wire branches.
                            </p>
                          </>
                        ) : null}

                        {selectedNode.type === "set_transform" ? (
                          <>
                            <label className="zbFlowFieldLabel">Output field name</label>
                            <input
                              type="text"
                              className="zbFlowInput"
                              value={str("outputKey") || "output"}
                              onChange={(e) => updateNodeConfig(selectedNode.id, "outputKey", e.target.value)}
                            />
                            <label className="zbFlowFieldLabel">Template</label>
                            <textarea
                              className="zbFlowTextarea"
                              rows={3}
                              value={str("template")}
                              placeholder="Result: {{output}}"
                              onChange={(e) => updateNodeConfig(selectedNode.id, "template", e.target.value)}
                            />
                            <label className="zbFlowFieldLabel">Extra JSON fields (optional)</label>
                            <textarea
                              className="zbFlowTextarea zbFlowTextarea--mono"
                              rows={2}
                              placeholder='{"tag":"auto"}'
                              value={str("fieldsJson")}
                              onChange={(e) => updateNodeConfig(selectedNode.id, "fieldsJson", e.target.value)}
                            />
                          </>
                        ) : null}

                        {selectedNode.type === "notify" ? (
                          <>
                            <label className="zbFlowFieldLabel">Title</label>
                            <input
                              type="text"
                              className="zbFlowInput"
                              value={str("title")}
                              onChange={(e) => updateNodeConfig(selectedNode.id, "title", e.target.value)}
                            />
                            <label className="zbFlowFieldLabel">Message</label>
                            <textarea
                              className="zbFlowTextarea"
                              rows={3}
                              value={str("message")}
                              onChange={(e) => updateNodeConfig(selectedNode.id, "message", e.target.value)}
                            />
                            <label className="zbFlowCheckRow">
                              <input
                                type="checkbox"
                                checked={Boolean(c.wakeAssistant)}
                                onChange={(e) => updateNodeConfig(selectedNode.id, "wakeAssistant", e.target.checked)}
                              />
                              <span>Also wake Main Assistant with this message</span>
                            </label>
                          </>
                        ) : null}

                        {selectedNode.type === "delay" ? (
                          <>
                            <label className="zbFlowFieldLabel">Seconds (1–300)</label>
                            <input
                              type="number"
                              min={1}
                              max={300}
                              className="zbFlowInput"
                              value={Number(c.seconds ?? 3)}
                              onChange={(e) =>
                                updateNodeConfig(
                                  selectedNode.id,
                                  "seconds",
                                  Math.max(1, Math.min(300, Number(e.target.value) || 1)),
                                )
                              }
                            />
                          </>
                        ) : null}

                        {selectedNode.type === "file_read" || selectedNode.type === "file_write" ? (
                          <>
                            <label className="zbFlowFieldLabel">File path</label>
                            <input
                              type="text"
                              className="zbFlowInput"
                              placeholder="Path to file (e.g. notes/output.txt)"
                              value={str("path")}
                              onChange={(e) => updateNodeConfig(selectedNode.id, "path", e.target.value)}
                            />
                            {selectedNode.type === "file_write" ? (
                              <>
                                <label className="zbFlowFieldLabel">Content</label>
                                <textarea
                                  className="zbFlowTextarea"
                                  rows={3}
                                  value={str("content")}
                                  onChange={(e) => updateNodeConfig(selectedNode.id, "content", e.target.value)}
                                />
                                <label className="zbFlowCheckRow">
                                  <input
                                    type="checkbox"
                                    checked={Boolean(c.append)}
                                    onChange={(e) => updateNodeConfig(selectedNode.id, "append", e.target.checked)}
                                  />
                                  <span>Append instead of overwrite</span>
                                </label>
                              </>
                            ) : null}
                          </>
                        ) : null}

                        {selectedNode.type === "switch" ? (
                          <>
                            <label className="zbFlowFieldLabel">Field to match</label>
                            <input
                              type="text"
                              className="zbFlowInput"
                              placeholder="output"
                              value={str("field")}
                              onChange={(e) => updateNodeConfig(selectedNode.id, "field", e.target.value)}
                            />
                            {([1, 2, 3] as const).map((num) => (
                              <div key={num} className="zbFlowVarBox" style={{ padding: 8 }}>
                                <div className="zbFlowVarLabel">Case {num}</div>
                                <CustomSelect
                                  ariaLabel={`Case ${num} operator`}
                                  block
                                  value={str(`case${num}Op`) || "contains"}
                                  options={IF_OPERATORS}
                                  onChange={(v) =>
                                    updateNodeConfig(selectedNode.id, `case${num}Op`, v)
                                  }
                                />
                                <input
                                  type="text"
                                  className="zbFlowInput"
                                  placeholder={`Value for branch ${num}`}
                                  value={str(`case${num}Value`)}
                                  onChange={(e) =>
                                    updateNodeConfig(
                                      selectedNode.id,
                                      `case${num}Value`,
                                      e.target.value,
                                    )
                                  }
                                />
                              </div>
                            ))}
                            <p className="zbFlowHint">
                              Unmatched items route out the <strong>D</strong> (default) port.
                            </p>
                          </>
                        ) : null}

                        {selectedNode.type === "for_each" ? (
                          <>
                            <label className="zbFlowFieldLabel">Array / lines field path</label>
                            <input
                              type="text"
                              className="zbFlowInput"
                              placeholder="items (or output for newline-separated text)"
                              value={str("arrayField")}
                              onChange={(e) =>
                                updateNodeConfig(selectedNode.id, "arrayField", e.target.value)
                              }
                            />
                            <label className="zbFlowFieldLabel">Max items (1–50)</label>
                            <input
                              type="number"
                              min={1}
                              max={50}
                              className="zbFlowInput"
                              value={Number(c.maxItems ?? 25)}
                              onChange={(e) =>
                                updateNodeConfig(
                                  selectedNode.id,
                                  "maxItems",
                                  Math.max(1, Math.min(50, Number(e.target.value) || 25)),
                                )
                              }
                            />
                            <p className="zbFlowHint">
                              Downstream nodes run once per item with <code>{"{{item}}"}</code>,{" "}
                              <code>{"{{index}}"}</code>, and <code>{"{{output}}"}</code>.
                            </p>
                          </>
                        ) : null}

                        {selectedNode.type === "merge" ? (
                          <p className="zbFlowHint">
                            Collects outputs from all completed upstream steps into{" "}
                            <code>merged</code> and <code>items</code>.
                          </p>
                        ) : null}

                        {selectedNode.type === "code" ? (
                          <>
                            <label className="zbFlowFieldLabel">Runtime</label>
                            <CustomSelect
                              ariaLabel="Code runtime"
                              block
                              value={str("runtime") || "powershell"}
                              options={[
                                { value: "powershell", label: "PowerShell", hint: "Built-in" },
                                { value: "node", label: "Node.js", hint: "If installed" },
                                { value: "python", label: "Python", hint: "If installed" },
                              ]}
                              onChange={(v) => updateNodeConfig(selectedNode.id, "runtime", v)}
                            />
                            <label className="zbFlowFieldLabel">Script (reads ZETO_INPUT_JSON / stdin)</label>
                            <textarea
                              className="zbFlowTextarea zbFlowTextarea--mono"
                              rows={6}
                              value={str("script")}
                              onChange={(e) => updateNodeConfig(selectedNode.id, "script", e.target.value)}
                            />
                            <p className="zbFlowHint">
                              Print JSON to stdout to expose structured fields downstream, or plain
                              text for <code>{"{{output}}"}</code>.
                            </p>
                          </>
                        ) : null}

                        {/* Error handling & retries (non-trigger nodes) */}
                        {!selectedNode.type.startsWith("trigger_") ? (
                          <div className="zbFlowVarBox">
                            <div className="zbFlowVarLabel">Error handling & retries</div>
                            <label className="zbFlowFieldLabel" style={{ marginTop: 2 }}>
                              On error
                            </label>
                            <CustomSelect
                              ariaLabel="On error behavior"
                              block
                              value={
                                (selectedNode.type === "if_condition" ||
                                  selectedNode.type === "switch") &&
                                str("onError") === "branch"
                                  ? "stop"
                                  : str("onError") || "stop"
                              }
                              options={[
                                { value: "stop", label: "Stop workflow", hint: "Default" },
                                { value: "continue", label: "Continue anyway", hint: "Pass error" },
                                ...(selectedNode.type === "if_condition" ||
                                selectedNode.type === "switch"
                                  ? []
                                  : [
                                      {
                                        value: "branch",
                                        label: "Error branch (E port)",
                                        hint: "Fallback path",
                                      },
                                    ]),
                              ]}
                              onChange={(v) => updateNodeConfig(selectedNode.id, "onError", v)}
                            />
                            <div className="zbFlowTwoCol">
                              <div>
                                <label className="zbFlowFieldLabel">Retries (0–5)</label>
                                <input
                                  type="number"
                                  min={0}
                                  max={5}
                                  className="zbFlowInput"
                                  value={Number(c.retries ?? 0)}
                                  onChange={(e) =>
                                    updateNodeConfig(
                                      selectedNode.id,
                                      "retries",
                                      Math.max(0, Math.min(5, Math.floor(Number(e.target.value) || 0))),
                                    )
                                  }
                                />
                              </div>
                              <div>
                                <label className="zbFlowFieldLabel">Delay (ms)</label>
                                <input
                                  type="number"
                                  min={100}
                                  max={30000}
                                  step={100}
                                  className="zbFlowInput"
                                  value={Number(c.retryDelayMs ?? 1000)}
                                  onChange={(e) =>
                                    updateNodeConfig(
                                      selectedNode.id,
                                      "retryDelayMs",
                                      Math.max(
                                        100,
                                        Math.min(30000, Math.floor(Number(e.target.value) || 1000)),
                                      ),
                                    )
                                  }
                                />
                              </div>
                            </div>
                          </div>
                        ) : null}

                        {/* Template variable helper chips */}
                        <div className="zbFlowVarBox">
                          <div className="zbFlowVarLabel">Variables</div>
                          <div className="zbFlowPresetRow">
                            {["{{output}}", "{{json}}", "{{status}}", "{{body}}"].map((tok) => (
                              <button
                                key={tok}
                                type="button"
                                className="zbFlowChipBtn"
                                onClick={() => copyText(tok, tok)}
                                title="Click to copy variable"
                              >
                                {copiedId === tok ? "Copied!" : tok}
                              </button>
                            ))}
                            {(selectedNode.type === "http_request" || selectedNode.type === "powershell") &&
                              credentials.slice(0, 4).map((cr) => {
                                const tok = `{{cred:${cr.name}}}`;
                                return (
                                  <button
                                    key={cr.id}
                                    type="button"
                                    className="zbFlowChipBtn"
                                    onClick={() => copyText(`tok-${cr.id}`, tok)}
                                    title={`Copy encrypted secret reference (${cr.maskedHint})`}
                                  >
                                    {copiedId === `tok-${cr.id}` ? "Copied!" : tok}
                                  </button>
                                );
                              })}
                          </div>
                        </div>

                        {/* Last run output for this node */}
                        {nodeRun ? (
                          <div className="zbFlowRunPanel">
                            <div className="zbFlowRunPanelHead">
                              <span>Last output</span>
                              <span className={`zbFlowRunTag zbFlowRunTag--${nodeRun.status}`}>
                                {nodeRun.status} · {nodeRun.durationMs}ms
                              </span>
                            </div>
                            {nodeRun.error ? (
                              <div className="zbFlowErrBox">{nodeRun.error}</div>
                            ) : (
                              <pre className="zbFlowJsonBox">
                                {JSON.stringify(nodeRun.output, null, 2)}
                              </pre>
                            )}
                          </div>
                        ) : null}
                      </div>
                    </aside>
                  );
                })() : null}
    </>
  );
}
