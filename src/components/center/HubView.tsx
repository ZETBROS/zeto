import { useEffect, useState } from "react";
import { FileJson, Plug, Plus, Puzzle, RefreshCw, X } from "lucide-react";
import type { McpServerItem, PluginItem } from "../../types";
import type { HubState } from "./hooks/useHubState";
import { McpServersView } from "./McpServersView";
import { PluginsView } from "./PluginsView";

export function HubView({
  initialTab,
  mcpServers,
  visiblePlugins,
  hub,
  onRefreshPluginsAndMcp,
  onCreateMcpServer,
  onImportMcpJson,
  onToggleMcpServer,
  onConnectMcpServer,
  onDisconnectMcpServer,
  onDeleteMcpServer,
  onCreatePlugin,
  onUpdatePlugin,
  onDeletePlugin,
  onCallPlugin,
}: {
  readonly initialTab?: "mcp" | "plugins";
  readonly mcpServers: readonly McpServerItem[];
  readonly visiblePlugins: readonly PluginItem[];
  readonly capCatalog?: readonly string[];
  readonly hub: HubState;
  readonly onRefreshPluginsAndMcp: () => Promise<void>;
  readonly onCreateMcpServer: Parameters<typeof McpServersView>[0]["onCreateMcpServer"];
  readonly onImportMcpJson: Parameters<typeof McpServersView>[0]["onImportMcpJson"];
  readonly onToggleMcpServer: Parameters<typeof McpServersView>[0]["onToggleMcpServer"];
  readonly onConnectMcpServer: Parameters<typeof McpServersView>[0]["onConnectMcpServer"];
  readonly onDisconnectMcpServer: Parameters<typeof McpServersView>[0]["onDisconnectMcpServer"];
  readonly onDeleteMcpServer: Parameters<typeof McpServersView>[0]["onDeleteMcpServer"];
  readonly onCreatePlugin?: () => void;
  readonly onInstallPlugin?: (payload: Record<string, unknown>) => Promise<void>;
  readonly onUpdatePlugin: Parameters<typeof PluginsView>[0]["onUpdatePlugin"];
  readonly onDeletePlugin: Parameters<typeof PluginsView>[0]["onDeletePlugin"];
  readonly onCallPlugin: Parameters<typeof PluginsView>[0]["onCallPlugin"];
}) {
  const [tab, setTab] = useState<"mcp" | "plugins">(initialTab ?? "mcp");

  useEffect(() => {
    if (initialTab) setTab(initialTab);
  }, [initialTab]);

  return (
    <div className="zbMiddleBody">
      <div
        style={{
          width: "100%",
          maxWidth: 920,
          margin: "0 auto",
          display: "flex",
          flexDirection: "column",
          gap: 14,
        }}
      >
        {/* Section Header + Primary Actions */}
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 10,
            flexWrap: "wrap",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
            <div style={{ display: "flex", alignItems: "center", gap: 9 }}>
              {tab === "mcp" ? (
                <Plug size={16} style={{ color: "var(--accent)" }} />
              ) : (
                <Puzzle size={16} style={{ color: "var(--accent)" }} />
              )}
              <h2 className="zbCardTitle" style={{ fontSize: 15, margin: 0 }}>
                {tab === "mcp"
                  ? `MCP Servers (${mcpServers.length})`
                  : `Plugins (${visiblePlugins.length})`}
              </h2>
            </div>

            <div
              className="zbSegmentBar"
              role="tablist"
              aria-label="MCP and Plugins switch"
              style={{ gridTemplateColumns: "repeat(2, minmax(0, 1fr))", width: "auto" }}
            >
              <button
                type="button"
                role="tab"
                aria-selected={tab === "mcp"}
                className={`zbSegmentBtn${tab === "mcp" ? " zbSegmentBtn--active" : ""}`}
                style={{ padding: "4px 12px", whiteSpace: "nowrap" }}
                onClick={() => setTab("mcp")}
              >
                MCP ({mcpServers.length})
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={tab === "plugins"}
                className={`zbSegmentBtn${tab === "plugins" ? " zbSegmentBtn--active" : ""}`}
                style={{ padding: "4px 12px", whiteSpace: "nowrap" }}
                onClick={() => setTab("plugins")}
              >
                Plugins ({visiblePlugins.length})
              </button>
            </div>
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 7, flexWrap: "wrap" }}>
            {tab === "mcp" ? (
              <>
                <button
                  type="button"
                  className="zbBtn"
                  onClick={() => hub.setImportMcpOpen(true)}
                >
                  <FileJson size={13} /> Import mcpServers JSON
                </button>
                <button
                  type="button"
                  className="zbBtn zbBtn--primary"
                  onClick={() => hub.setShowAddMcp((v) => !v)}
                >
                  <Plus size={14} /> Add MCP Server
                </button>
                <button
                  type="button"
                  className="zbBtn"
                  disabled={hub.hubBusy}
                  onClick={async () => {
                    hub.setHubBusy(true);
                    try {
                      await onRefreshPluginsAndMcp();
                    } finally {
                      hub.setHubBusy(false);
                    }
                  }}
                  title="Refresh MCP servers"
                >
                  <RefreshCw size={13} className={hub.hubBusy ? "zbSpinIcon" : undefined} />
                </button>
              </>
            ) : (
              <button
                type="button"
                className="zbBtn zbBtn--primary"
                onClick={() => onCreatePlugin?.()}
              >
                <Plus size={14} /> Create Plugin
              </button>
            )}
          </div>
        </div>

        {hub.hubNotice ? (
          <div className={`zbInlineNotice zbInlineNotice--${hub.hubNotice.kind}`}>
            <span>{hub.hubNotice.text}</span>
            <button
              type="button"
              className="zbMiniIconBtn"
              aria-label="Dismiss notice"
              onClick={() => hub.setHubNotice(null)}
            >
              <X size={12} />
            </button>
          </div>
        ) : null}

        {tab === "mcp" ? (
          <McpServersView
            mcpServers={mcpServers}
            hub={hub}
            onCreateMcpServer={onCreateMcpServer}
            onImportMcpJson={onImportMcpJson}
            onToggleMcpServer={onToggleMcpServer}
            onConnectMcpServer={onConnectMcpServer}
            onDisconnectMcpServer={onDisconnectMcpServer}
            onDeleteMcpServer={onDeleteMcpServer}
          />
        ) : (
          <PluginsView
            visiblePlugins={visiblePlugins}
            hub={hub}
            onUpdatePlugin={onUpdatePlugin}
            onDeletePlugin={onDeletePlugin}
            onCallPlugin={onCallPlugin}
          />
        )}
      </div>
    </div>
  );
}
