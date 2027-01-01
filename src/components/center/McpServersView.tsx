import {
  Check,
  ChevronDown,
  ChevronRight,
  FileJson,
  Loader2,
  Play,
  Plug,
  Plus,
  Trash2,
  Unplug,
  Wrench,
  X,
} from "lucide-react";
import type { McpServerItem } from "../../types";
import { CustomSelect } from "../CustomSelect";
import { MCP_IMPORT_PLACEHOLDER, MCP_TRANSPORT_OPTIONS } from "./constants";
import { parseKeyValueLines, splitCommandArgs } from "./helpers";
import type { HubState } from "./hooks/useHubState";

export function McpServersView({
  mcpServers,
  hub,
  onCreateMcpServer,
  onImportMcpJson,
  onToggleMcpServer,
  onConnectMcpServer,
  onDisconnectMcpServer,
  onDeleteMcpServer,
}: {
  readonly mcpServers: readonly McpServerItem[];
  readonly hub: HubState;
  readonly onCreateMcpServer: (payload: {
    readonly name: string;
    readonly transport: "stdio" | "http" | "sse";
    readonly command?: string;
    readonly args?: readonly string[];
    readonly env?: Readonly<Record<string, string>>;
    readonly cwd?: string;
    readonly url?: string;
    readonly headers?: Readonly<Record<string, string>>;
    readonly description?: string;
    readonly autoConnect?: boolean;
  }) => Promise<void>;
  readonly onImportMcpJson: (jsonText: string) => Promise<{
    readonly importedCount: number;
    readonly skippedCount: number;
  }>;
  readonly onToggleMcpServer: (id: string, enabled: boolean) => Promise<void>;
  readonly onConnectMcpServer: (id: string) => Promise<{
    readonly connected: boolean;
    readonly toolCount: number;
    readonly latencyMs?: number;
    readonly error?: string;
  }>;
  readonly onDisconnectMcpServer: (id: string) => Promise<void>;
  readonly onDeleteMcpServer: (id: string) => Promise<void>;
}) {
  return (
    <>
      {hub.showAddMcp ? (
        <section className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div className="zbCardHead" style={{ marginBottom: 0 }}>
            <div>
              <h3 className="zbCardTitle">Register Any MCP Server (stdio or HTTP/SSE)</h3>
              <p className="zbMuted" style={{ margin: "2px 0 0", fontSize: 12 }}>
                Connect any standard JSON-RPC 2.0 MCP server and expose its tools live to the Head
                Agent and Test Tool runner.
              </p>
            </div>
            <button
              type="button"
              className="zbMiniIconBtn"
              onClick={() => hub.setShowAddMcp(false)}
              aria-label="Close form"
            >
              <X size={14} />
            </button>
          </div>

          <div className="zbGrid2">
            <div className="zbField">
              <label className="zbLabel">Server Name</label>
              <input
                className="zbInput"
                placeholder="e.g., Filesystem MCP, GitHub MCP, SQLite Inspector"
                value={hub.mcpName}
                onChange={(e) => hub.setMcpName(e.target.value)}
              />
            </div>
            <div className="zbField">
              <label className="zbLabel">Transport</label>
              <CustomSelect
                ariaLabel="MCP transport"
                block
                value={hub.mcpTransport}
                options={MCP_TRANSPORT_OPTIONS}
                onChange={(v) => hub.setMcpTransport(v as "stdio" | "http" | "sse")}
              />
            </div>
          </div>

          {hub.mcpTransport === "stdio" ? (
            <>
              <div className="zbGrid2">
                <div className="zbField">
                  <label className="zbLabel">Command</label>
                  <input
                    className="zbInput"
                    style={{ fontFamily: "var(--font-mono)", fontSize: 12 }}
                    placeholder="npx, node, python, uvx…"
                    value={hub.mcpCommand}
                    onChange={(e) => hub.setMcpCommand(e.target.value)}
                  />
                </div>
                <div className="zbField">
                  <label className="zbLabel">Arguments</label>
                  <input
                    className="zbInput"
                    style={{ fontFamily: "var(--font-mono)", fontSize: 12 }}
                    placeholder="-y @modelcontextprotocol/server-memory"
                    value={hub.mcpArgsText}
                    onChange={(e) => hub.setMcpArgsText(e.target.value)}
                  />
                </div>
              </div>
              <div className="zbGrid2">
                <div className="zbField">
                  <label className="zbLabel">Working Directory (optional)</label>
                  <input
                    className="zbInput"
                    style={{ fontFamily: "var(--font-mono)", fontSize: 12 }}
                    placeholder="Path to working directory"
                    value={hub.mcpCwd}
                    onChange={(e) => hub.setMcpCwd(e.target.value)}
                  />
                </div>
                <div className="zbField">
                  <label className="zbLabel">Environment Variables (KEY=VALUE per line)</label>
                  <textarea
                    className="zbTextarea"
                    style={{ minHeight: 54, fontFamily: "var(--font-mono)", fontSize: 11.5 }}
                    placeholder="GITHUB_TOKEN=ghp_..."
                    value={hub.mcpEnvText}
                    onChange={(e) => hub.setMcpEnvText(e.target.value)}
                  />
                </div>
              </div>
            </>
          ) : (
            <div className="zbGrid2">
              <div className="zbField">
                <label className="zbLabel">Endpoint URL</label>
                <input
                  className="zbInput"
                  style={{ fontFamily: "var(--font-mono)", fontSize: 12 }}
                  placeholder="http://127.0.0.1:8080/mcp"
                  value={hub.mcpUrl}
                  onChange={(e) => hub.setMcpUrl(e.target.value)}
                />
              </div>
              <div className="zbField">
                <label className="zbLabel">Headers (Key: Value per line, optional)</label>
                <textarea
                  className="zbTextarea"
                  style={{ minHeight: 54, fontFamily: "var(--font-mono)", fontSize: 11.5 }}
                  placeholder="Authorization: Bearer ..."
                  value={hub.mcpHeadersText}
                  onChange={(e) => hub.setMcpHeadersText(e.target.value)}
                />
              </div>
            </div>
          )}

          <div className="zbField">
            <label className="zbLabel">Description (optional)</label>
            <input
              className="zbInput"
              placeholder="Short note describing what tools this MCP server provides…"
              value={hub.mcpDesc}
              onChange={(e) => hub.setMcpDesc(e.target.value)}
            />
          </div>

          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 10,
              flexWrap: "wrap",
            }}
          >
            <button
              type="button"
              className={`zbCapPill${hub.mcpAutoConnect ? " zbCapPill--granted" : ""}`}
              onClick={() => hub.setMcpAutoConnect((v) => !v)}
            >
              {hub.mcpAutoConnect ? <Check size={11} /> : null}
              Auto-connect &amp; discover tools on save
            </button>

            <div style={{ display: "flex", gap: 8 }}>
              <button type="button" className="zbBtn" onClick={() => hub.setShowAddMcp(false)}>
                Cancel
              </button>
              <button
                type="button"
                className="zbBtn zbBtn--primary"
                disabled={
                  hub.hubBusy ||
                  !hub.mcpName.trim() ||
                  (hub.mcpTransport === "stdio" ? !hub.mcpCommand.trim() : !hub.mcpUrl.trim())
                }
                onClick={async () => {
                  hub.setHubBusy(true);
                  hub.setHubNotice(null);
                  try {
                    await onCreateMcpServer({
                      name: hub.mcpName.trim(),
                      transport: hub.mcpTransport,
                      ...(hub.mcpTransport === "stdio"
                        ? {
                            command: hub.mcpCommand.trim(),
                            args: splitCommandArgs(hub.mcpArgsText),
                            cwd: hub.mcpCwd.trim() || undefined,
                            env: parseKeyValueLines(hub.mcpEnvText),
                          }
                        : {
                            url: hub.mcpUrl.trim(),
                            headers: parseKeyValueLines(hub.mcpHeadersText),
                          }),
                      description: hub.mcpDesc.trim() || undefined,
                      autoConnect: hub.mcpAutoConnect,
                    });
                    hub.setHubNotice({
                      kind: "ok",
                      text: `Registered MCP server "${hub.mcpName.trim()}".`,
                    });
                    hub.setMcpName("");
                    hub.setMcpArgsText("");
                    hub.setMcpEnvText("");
                    hub.setMcpHeadersText("");
                    hub.setMcpDesc("");
                    hub.setShowAddMcp(false);
                  } catch (err) {
                    hub.setHubNotice({
                      kind: "err",
                      text: err instanceof Error ? err.message : "Failed to register MCP server.",
                    });
                  } finally {
                    hub.setHubBusy(false);
                  }
                }}
              >
                {hub.hubBusy ? <Loader2 size={13} className="zbSpinIcon" /> : <Plus size={13} />}
                Save MCP Server
              </button>
            </div>
          </div>
        </section>
      ) : null}

      {mcpServers.length === 0 ? (
        <section
          className="zbCard"
          style={{
            padding: 28,
            textAlign: "center",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            gap: 10,
          }}
        >
          <Plug size={26} style={{ color: "var(--accent)" }} />
          <h3 className="zbCardTitle" style={{ fontSize: 15 }}>
            Connect Any MCP Server
          </h3>
          <p className="zbMuted" style={{ margin: 0, maxWidth: 460 }}>
            Add a local <code>stdio</code> process, remote <code>HTTP / SSE</code> server, or paste
            an <code>mcpServers</code> JSON snippet — or just ask your agent in chat to set it up
            and you&apos;ll see it right here.
          </p>
          <div style={{ display: "flex", gap: 8, marginTop: 4 }}>
            <button
              type="button"
              className="zbBtn zbBtn--primary"
              onClick={() => hub.setShowAddMcp(true)}
            >
              <Plus size={14} /> Add MCP Server
            </button>
            <button type="button" className="zbBtn" onClick={() => hub.setImportMcpOpen(true)}>
              <FileJson size={14} /> Import mcpServers JSON
            </button>
          </div>
        </section>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          {mcpServers.map((srv) => {
            const isConnecting = hub.connectingServerId === srv.id;
            const isConnected = srv.status === "connected" || Boolean(srv.connected);
            return (
              <article
                key={srv.id}
                className="zbCard"
                style={{ display: "flex", flexDirection: "column", gap: 10 }}
              >
                <div className="zbCardHead" style={{ marginBottom: 0, flexWrap: "wrap", gap: 10 }}>
                  <div style={{ minWidth: 0 }}>
                    <div
                      style={{ display: "flex", alignItems: "center", gap: 7, flexWrap: "wrap" }}
                    >
                      <h3 className="zbCardTitle">{srv.name}</h3>
                      <span className="zbBadge zbBadge--accent">{srv.transport}</span>
                      <span
                        className={`zbBadge ${
                          isConnected
                            ? "zbBadge--ok"
                            : srv.status === "error"
                              ? "zbBadge--err"
                              : ""
                        }`}
                      >
                        {isConnected
                          ? `Connected · ${(srv.tools ?? []).length} tool${(srv.tools ?? []).length === 1 ? "" : "s"}`
                          : srv.status === "error"
                            ? "Error"
                            : "Disconnected"}
                      </span>
                    </div>
                    {srv.description ? (
                      <p className="zbMuted" style={{ margin: "3px 0 4px", fontSize: 12 }}>
                        {srv.description}
                      </p>
                    ) : null}
                    <code style={{ fontSize: 11.5, wordBreak: "break-all" }}>
                      {srv.transport === "stdio"
                        ? `${srv.command ?? ""} ${(srv.args ?? []).join(" ")}`.trim()
                        : (srv.url ?? "")}
                    </code>
                  </div>

                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: 7,
                      flexShrink: 0,
                      flexWrap: "wrap",
                    }}
                  >
                    <button
                      type="button"
                      className={`zbBtn${isConnected ? "" : " zbBtn--primary"}`}
                      style={{ padding: "5px 10px", fontSize: 12 }}
                      disabled={isConnecting}
                      onClick={async () => {
                        hub.setConnectingServerId(srv.id);
                        hub.setHubNotice(null);
                        try {
                          const res = await onConnectMcpServer(srv.id);
                          hub.setHubNotice({
                            kind: res.connected ? "ok" : "err",
                            text: res.connected
                              ? `Connected "${srv.name}" in ${res.latencyMs ?? 0}ms — discovered ${res.toolCount} tool(s).`
                              : res.error || `Failed to connect "${srv.name}".`,
                          });
                        } catch (err) {
                          hub.setHubNotice({
                            kind: "err",
                            text: err instanceof Error ? err.message : "MCP connect failed.",
                          });
                        } finally {
                          hub.setConnectingServerId(null);
                        }
                      }}
                    >
                      {isConnecting ? (
                        <Loader2 size={12} className="zbSpinIcon" />
                      ) : (
                        <Plug size={12} />
                      )}
                      {isConnected ? "Rediscover Tools" : "Connect & Discover Tools"}
                    </button>

                    {isConnected ? (
                      <button
                        type="button"
                        className="zbBtn"
                        style={{ padding: "5px 9px", fontSize: 12 }}
                        onClick={() => {
                          void onDisconnectMcpServer(srv.id);
                        }}
                        title="Disconnect server"
                      >
                        <Unplug size={12} />
                      </button>
                    ) : null}

                    <button
                      type="button"
                      role="switch"
                      aria-checked={srv.enabled}
                      aria-label={`Toggle ${srv.name}`}
                      className={`zbSwitch${srv.enabled ? " zbSwitch--on" : ""}`}
                      onClick={() => {
                        void onToggleMcpServer(srv.id, !srv.enabled);
                      }}
                    >
                      <span className="zbSwitchThumb" />
                    </button>

                    <button
                      type="button"
                      className="zbMiniIconBtn"
                      title={`Remove ${srv.name}`}
                      aria-label={`Delete ${srv.name}`}
                      onClick={() => {
                        void onDeleteMcpServer(srv.id);
                      }}
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                </div>

                {srv.lastError ? (
                  <div className="zbInlineNotice zbInlineNotice--err" style={{ fontSize: 11.5 }}>
                    <span>{srv.lastError}</span>
                  </div>
                ) : null}

                {/* Discovered Tools & Inline Test Tool Runner */}
                {(srv.tools ?? []).length > 0 ? (
                  <div className="zbMcpToolList">
                    {(srv.tools ?? []).map((tool) => {
                      const tKey = `${srv.id}::${tool.name}`;
                      const isOpen = hub.activeToolKey === tKey;
                      const isRunning = hub.runningToolKey === tKey;
                      const out = hub.toolOutputs[tKey];
                      const propKeys =
                        tool.inputSchema &&
                        typeof tool.inputSchema.properties === "object" &&
                        tool.inputSchema.properties !== null
                          ? Object.keys(tool.inputSchema.properties as Record<string, unknown>)
                          : [];

                      return (
                        <div
                          key={tool.name}
                          className={`zbMcpToolCard${isOpen ? " zbMcpToolCard--active" : ""}`}
                        >
                          <button
                            type="button"
                            className="zbMcpToolHead"
                            onClick={() => hub.openToolRunner(srv.id, tool)}
                          >
                            <div
                              style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}
                            >
                              <Wrench size={13} style={{ color: "var(--accent)", flexShrink: 0 }} />
                              <code>{tool.name}</code>
                              {tool.description ? (
                                <span
                                  className="zbMuted"
                                  style={{
                                    fontSize: 11.5,
                                    overflow: "hidden",
                                    textOverflow: "ellipsis",
                                    whiteSpace: "nowrap",
                                  }}
                                >
                                  {tool.description}
                                </span>
                              ) : null}
                            </div>
                            <div
                              style={{
                                display: "flex",
                                alignItems: "center",
                                gap: 6,
                                flexShrink: 0,
                              }}
                            >
                              {propKeys.length > 0 ? (
                                <span className="zbMuted" style={{ fontSize: 11 }}>
                                  {propKeys.length} param{propKeys.length === 1 ? "" : "s"}
                                </span>
                              ) : null}
                              <span className="zbBadge zbBadge--accent">Test Tool</span>
                              {isOpen ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                            </div>
                          </button>

                          {isOpen ? (
                            <div className="zbMcpRunner">
                              {tool.inputSchema ? (
                                <div>
                                  <div className="zbLabel" style={{ marginBottom: 4, fontSize: 11 }}>
                                    Parameter Schema
                                  </div>
                                  <pre className="zbJsonOutput" style={{ maxHeight: 120 }}>
                                    {JSON.stringify(tool.inputSchema, null, 2)}
                                  </pre>
                                </div>
                              ) : null}

                              <div className="zbField">
                                <label className="zbLabel" style={{ fontSize: 11 }}>
                                  JSON Arguments
                                </label>
                                <textarea
                                  className="zbTextarea"
                                  style={{
                                    minHeight: 72,
                                    fontFamily: "var(--font-mono)",
                                    fontSize: 11.5,
                                  }}
                                  value={hub.toolArgsMap[tKey] ?? "{}"}
                                  onChange={(e) =>
                                    hub.setToolArgsMap((prev) => ({
                                      ...prev,
                                      [tKey]: e.target.value,
                                    }))
                                  }
                                />
                              </div>

                              <div
                                style={{
                                  display: "flex",
                                  alignItems: "center",
                                  justifyContent: "space-between",
                                }}
                              >
                                <span className="zbMuted" style={{ fontSize: 11 }}>
                                  Invokes <code>POST /api/mcp/servers/{srv.id}/call</code>
                                </span>
                                <button
                                  type="button"
                                  className="zbBtn zbBtn--primary"
                                  style={{ padding: "4px 11px", fontSize: 12 }}
                                  disabled={isRunning}
                                  onClick={() => {
                                    void hub.handleRunMcpTool(srv.id, tool.name);
                                  }}
                                >
                                  {isRunning ? (
                                    <Loader2 size={12} className="zbSpinIcon" />
                                  ) : (
                                    <Play size={12} />
                                  )}
                                  Run Tool
                                </button>
                              </div>

                              {out ? (
                                <div>
                                  <div
                                    style={{
                                      display: "flex",
                                      alignItems: "center",
                                      justifyContent: "space-between",
                                      marginBottom: 4,
                                    }}
                                  >
                                    <span className="zbLabel" style={{ fontSize: 11 }}>
                                      Live JSON Output
                                    </span>
                                    <span
                                      className={`zbBadge ${out.ok ? "zbBadge--ok" : "zbBadge--err"}`}
                                    >
                                      {out.ok ? "OK" : "Error"}
                                      {out.durationMs !== undefined ? ` · ${out.durationMs}ms` : ""}
                                    </span>
                                  </div>
                                  <pre className="zbJsonOutput">{out.output}</pre>
                                </div>
                              ) : null}
                            </div>
                          ) : null}
                        </div>
                      );
                    })}
                  </div>
                ) : null}
              </article>
            );
          })}
        </div>
      )}

      {/* Import mcpServers JSON Modal */}
      {hub.importMcpOpen ? (
        <div
          className="zbModalBackdrop"
          role="dialog"
          aria-modal="true"
          aria-label="Import mcpServers JSON"
          onClick={(e) => {
            if (e.target === e.currentTarget) hub.setImportMcpOpen(false);
          }}
        >
          <div className="zbImportModal">
            <header className="zbDrawerHeader">
              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <FileJson size={16} style={{ color: "var(--accent)" }} />
                <h2 className="zbCardTitle" style={{ fontSize: 15 }}>
                  Import <code>mcpServers</code> JSON
                </h2>
              </div>
              <button
                type="button"
                className="zbMiniIconBtn"
                aria-label="Close import modal"
                onClick={() => hub.setImportMcpOpen(false)}
              >
                <X size={15} />
              </button>
            </header>
            <div style={{ padding: 18, display: "flex", flexDirection: "column", gap: 12 }}>
              <p className="zbMuted" style={{ margin: 0, fontSize: 12.5 }}>
                Paste standard <code>mcpServers</code> JSON.
                Supports both <code>stdio</code> (command/args/env) and <code>http/sse</code>{" "}
                (url/headers) entries.
              </p>
              <textarea
                aria-label="mcpServers JSON payload"
                className="zbTextarea"
                style={{ minHeight: 180, fontFamily: "var(--font-mono)", fontSize: 12 }}
                placeholder={MCP_IMPORT_PLACEHOLDER}
                value={hub.importMcpText}
                onChange={(e) => hub.setImportMcpText(e.target.value)}
              />
              <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
                <button
                  type="button"
                  className="zbBtn"
                  onClick={() => hub.setImportMcpOpen(false)}
                >
                  Cancel
                </button>
                <button
                  type="button"
                  className="zbBtn zbBtn--primary"
                  disabled={hub.hubBusy || !hub.importMcpText.trim()}
                  onClick={async () => {
                    hub.setHubBusy(true);
                    hub.setHubNotice(null);
                    try {
                      const res = await onImportMcpJson(hub.importMcpText);
                      hub.setHubNotice({
                        kind: "ok",
                        text: `Imported ${res.importedCount} MCP server(s)${
                          res.skippedCount > 0 ? ` (${res.skippedCount} skipped)` : ""
                        }.`,
                      });
                      hub.setImportMcpText("");
                      hub.setImportMcpOpen(false);
                    } catch (err) {
                      hub.setHubNotice({
                        kind: "err",
                        text: err instanceof Error ? err.message : "Failed to import JSON.",
                      });
                    } finally {
                      hub.setHubBusy(false);
                    }
                  }}
                >
                  {hub.hubBusy ? <Loader2 size={13} className="zbSpinIcon" /> : <Check size={13} />}
                  Import Servers
                </button>
              </div>
            </div>
          </div>
        </div>
      ) : null}
    </>
  );
}
