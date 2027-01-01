import { useState } from "react";
import type { McpToolCallResult, McpToolSchema } from "../../../types";
import { buildSampleArgsForSchema } from "../helpers";
import type { HubNotice, ToolOutputEntry } from "../types";

export function useHubState(
  onCallMcpTool: (
    serverId: string,
    toolName: string,
    args: Record<string, unknown>,
  ) => Promise<McpToolCallResult>,
) {
  const [hubBusy, setHubBusy] = useState(false);
  const [hubNotice, setHubNotice] = useState<HubNotice | null>(null);

  // Add MCP Server inline form
  const [showAddMcp, setShowAddMcp] = useState(false);
  const [mcpName, setMcpName] = useState("");
  const [mcpTransport, setMcpTransport] = useState<"stdio" | "http" | "sse">("stdio");
  const [mcpCommand, setMcpCommand] = useState("npx");
  const [mcpArgsText, setMcpArgsText] = useState("");
  const [mcpCwd, setMcpCwd] = useState("");
  const [mcpEnvText, setMcpEnvText] = useState("");
  const [mcpUrl, setMcpUrl] = useState("http://127.0.0.1:8080/mcp");
  const [mcpHeadersText, setMcpHeadersText] = useState("");
  const [mcpDesc, setMcpDesc] = useState("");
  const [mcpAutoConnect, setMcpAutoConnect] = useState(true);

  // Import mcpServers JSON modal
  const [importMcpOpen, setImportMcpOpen] = useState(false);
  const [importMcpText, setImportMcpText] = useState("");

  // MCP server connect & inline tool runner state
  const [connectingServerId, setConnectingServerId] = useState<string | null>(null);
  const [activeToolKey, setActiveToolKey] = useState<string | null>(null);
  const [toolArgsMap, setToolArgsMap] = useState<Readonly<Record<string, string>>>({});
  const [runningToolKey, setRunningToolKey] = useState<string | null>(null);
  const [toolOutputs, setToolOutputs] = useState<Readonly<Record<string, ToolOutputEntry>>>({});

  // Add / Create Plugin inline form
  const [showAddPlugin, setShowAddPlugin] = useState(false);
  const [pluginInstallMode, setPluginInstallMode] = useState<"scaffold" | "local" | "npm">(
    "scaffold",
  );
  const [pluginName, setPluginName] = useState("");
  const [pluginId, setPluginId] = useState("");
  const [pluginDesc, setPluginDesc] = useState("");
  const [pluginLocalPath, setPluginLocalPath] = useState("");
  const [pluginCopyLocal, setPluginCopyLocal] = useState(false);
  const [pluginNpmPkg, setPluginNpmPkg] = useState("");
  const [pluginIsolation, setPluginIsolation] = useState<"isolated" | "in-process">("isolated");
  const [pluginSelectedCaps, setPluginSelectedCaps] = useState<readonly string[]>(["fs:read"]);
  const [pluginCallOutputs, setPluginCallOutputs] = useState<Readonly<Record<string, string>>>({});

  function openToolRunner(serverId: string, tool: McpToolSchema) {
    const key = `${serverId}::${tool.name}`;
    setActiveToolKey((prev) => (prev === key ? null : key));
    setToolArgsMap((prev) =>
      prev[key] !== undefined
        ? prev
        : { ...prev, [key]: buildSampleArgsForSchema(tool.inputSchema) },
    );
  }

  async function handleRunMcpTool(serverId: string, toolName: string) {
    const key = `${serverId}::${toolName}`;
    const rawArgs = toolArgsMap[key] ?? "{}";
    let parsed: Record<string, unknown> = {};
    try {
      const val = JSON.parse(rawArgs || "{}") as unknown;
      if (val && typeof val === "object" && !Array.isArray(val)) {
        parsed = val as Record<string, unknown>;
      } else {
        throw new Error("Tool arguments must be a JSON object.");
      }
    } catch (err) {
      setToolOutputs((prev) => ({
        ...prev,
        [key]: {
          ok: false,
          output: `Invalid JSON arguments: ${err instanceof Error ? err.message : "parse error"}`,
        },
      }));
      return;
    }

    setRunningToolKey(key);
    try {
      const res = await onCallMcpTool(serverId, toolName, parsed);
      const formatted = JSON.stringify(
        {
          isError: Boolean(res.isError),
          durationMs: res.durationMs,
          text: res.text,
          ...(res.structuredContent !== undefined
            ? { structuredContent: res.structuredContent }
            : {}),
          content: res.content,
        },
        null,
        2,
      );
      setToolOutputs((prev) => ({
        ...prev,
        [key]: { ok: !res.isError, durationMs: res.durationMs, output: formatted },
      }));
    } catch (err) {
      setToolOutputs((prev) => ({
        ...prev,
        [key]: {
          ok: false,
          output: err instanceof Error ? err.message : "MCP tool call failed.",
        },
      }));
    } finally {
      setRunningToolKey(null);
    }
  }

  return {
    hubBusy,
    setHubBusy,
    hubNotice,
    setHubNotice,
    showAddMcp,
    setShowAddMcp,
    mcpName,
    setMcpName,
    mcpTransport,
    setMcpTransport,
    mcpCommand,
    setMcpCommand,
    mcpArgsText,
    setMcpArgsText,
    mcpCwd,
    setMcpCwd,
    mcpEnvText,
    setMcpEnvText,
    mcpUrl,
    setMcpUrl,
    mcpHeadersText,
    setMcpHeadersText,
    mcpDesc,
    setMcpDesc,
    mcpAutoConnect,
    setMcpAutoConnect,
    importMcpOpen,
    setImportMcpOpen,
    importMcpText,
    setImportMcpText,
    connectingServerId,
    setConnectingServerId,
    activeToolKey,
    toolArgsMap,
    setToolArgsMap,
    runningToolKey,
    toolOutputs,
    openToolRunner,
    handleRunMcpTool,
    showAddPlugin,
    setShowAddPlugin,
    pluginInstallMode,
    setPluginInstallMode,
    pluginName,
    setPluginName,
    pluginId,
    setPluginId,
    pluginDesc,
    setPluginDesc,
    pluginLocalPath,
    setPluginLocalPath,
    pluginCopyLocal,
    setPluginCopyLocal,
    pluginNpmPkg,
    setPluginNpmPkg,
    pluginIsolation,
    setPluginIsolation,
    pluginSelectedCaps,
    setPluginSelectedCaps,
    pluginCallOutputs,
    setPluginCallOutputs,
  };
}

export type HubState = ReturnType<typeof useHubState>;
