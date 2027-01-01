import { Check, Play, Trash2 } from "lucide-react";
import type { PluginItem } from "../../types";
import type { HubState } from "./hooks/useHubState";

export function PluginsView({
  visiblePlugins,
  hub,
  onUpdatePlugin,
  onDeletePlugin,
  onCallPlugin,
}: {
  readonly visiblePlugins: readonly PluginItem[];
  readonly hub: HubState;
  readonly onUpdatePlugin: (
    id: string,
    patch: {
      readonly enabled?: boolean;
      readonly isolationTier?: "isolated" | "in-process";
      readonly toggleCapability?: { readonly capability: string };
    },
  ) => Promise<void>;
  readonly onDeletePlugin: (id: string) => Promise<void>;
  readonly onCallPlugin: (id: string) => Promise<Record<string, unknown>>;
}) {
  if (visiblePlugins.length === 0) {
    return (
      <div className="zbCard" style={{ padding: 20, textAlign: "center" }}>
        <p className="zbMuted" style={{ margin: 0 }}>
          No plugins installed yet. Click <strong>Create Plugin</strong> above to start a guided build in chat.
        </p>
      </div>
    );
  }

  return (
    <div className="zbGrid2">
      {visiblePlugins.map((plg) => {
        const tier = plg.isolationTier ?? (plg.builtIn ? "in-process" : "isolated");
        const safeCaps = Array.isArray(plg.capabilities) ? plg.capabilities : [];
        const grantedSet = new Set(
          plg.grantedCapabilities ??
            (plg.grants
              ? Object.entries(plg.grants)
                  .filter(([, v]) => v)
                  .map(([k]) => k)
              : safeCaps),
        );
        const displayedCaps = Array.from(
          new Set([
            ...(Array.isArray(plg.requestedCapabilities) ? plg.requestedCapabilities : []),
            ...safeCaps,
            ...Array.from(grantedSet),
          ]),
        );

        return (
          <article
            key={plg.id}
            className="zbCard"
            style={{ display: "flex", flexDirection: "column", gap: 10 }}
          >
            <div className="zbCardHead" style={{ marginBottom: 0 }}>
              <div style={{ minWidth: 0 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                  <h3 className="zbCardTitle">{plg.name}</h3>
                  {plg.version ? (
                    <span className="zbMuted" style={{ fontSize: 11 }}>
                      v{plg.version}
                    </span>
                  ) : null}
                </div>
                <div style={{ display: "flex", gap: 5, flexWrap: "wrap", marginTop: 5 }}>
                  <span className="zbBadge zbBadge--accent">{plg.kind}</span>
                  {plg.integrityVerified ? (
                    <span className="zbBadge zbBadge--ok">SHA-256 Verified</span>
                  ) : null}
                </div>
              </div>

              <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
                <button
                  type="button"
                  role="switch"
                  aria-checked={plg.enabled}
                  aria-label={`Toggle ${plg.name}`}
                  className={`zbSwitch${plg.enabled ? " zbSwitch--on" : ""}`}
                  onClick={() => {
                    void onUpdatePlugin(plg.id, { enabled: !plg.enabled });
                  }}
                >
                  <span className="zbSwitchThumb" />
                </button>
                {plg.removable ? (
                  <button
                    type="button"
                    className="zbMiniIconBtn"
                    title={`Remove ${plg.name}`}
                    aria-label={`Delete ${plg.name}`}
                    onClick={() => {
                      void onDeletePlugin(plg.id);
                    }}
                  >
                    <Trash2 size={12} />
                  </button>
                ) : null}
              </div>
            </div>

            <p className="zbMuted" style={{ margin: 0, fontSize: 12.5 }}>
              {plg.description}
            </p>

            {plg.sourcePath ? (
              <div
                style={{
                  fontFamily: "var(--font-mono)",
                  fontSize: 10.5,
                  color: "var(--ink-muted)",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
                title={plg.sourcePath}
              >
                {plg.sourcePath}
              </div>
            ) : null}

            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 8,
              }}
            >
              <span className="zbMuted" style={{ fontSize: 11.5 }}>
                Isolation Tier
              </span>
              <div
                className="zbMemSwitch"
                role="group"
                aria-label={`Isolation tier for ${plg.name}`}
              >
                <button
                  type="button"
                  className={`zbMemSwitchBtn${tier === "isolated" ? " zbMemSwitchBtn--active" : ""}`}
                  style={{ padding: "3px 8px", fontSize: 11 }}
                  onClick={() => {
                    void onUpdatePlugin(plg.id, { isolationTier: "isolated" });
                  }}
                >
                  Isolated
                </button>
                <button
                  type="button"
                  className={`zbMemSwitchBtn${tier === "in-process" ? " zbMemSwitchBtn--active" : ""}`}
                  style={{ padding: "3px 8px", fontSize: 11 }}
                  onClick={() => {
                    void onUpdatePlugin(plg.id, { isolationTier: "in-process" });
                  }}
                >
                  In-process
                </button>
              </div>
            </div>

            {displayedCaps.length > 0 ? (
              <div style={{ display: "flex", flexWrap: "wrap", gap: 5 }}>
                {displayedCaps.map((cap) => {
                  const isGranted = grantedSet.has(cap);
                  return (
                    <button
                      key={cap}
                      type="button"
                      className={`zbCapPill${isGranted ? " zbCapPill--granted" : ""}`}
                      title={
                        isGranted
                          ? `${cap} granted — click to revoke`
                          : `${cap} revoked — click to grant`
                      }
                      onClick={() => {
                        void onUpdatePlugin(plg.id, {
                          toggleCapability: { capability: cap },
                        });
                      }}
                    >
                      {isGranted ? <Check size={10} /> : null}
                      {cap}
                    </button>
                  );
                })}
              </div>
            ) : null}

            {!plg.builtIn && plg.tools && plg.tools.length > 0 ? (
              <div style={{ marginTop: "auto", paddingTop: 4 }}>
                <button
                  type="button"
                  className="zbBtn"
                  style={{ padding: "4px 9px", fontSize: 11.5 }}
                  onClick={async () => {
                    try {
                      const res = await onCallPlugin(plg.id);
                      hub.setPluginCallOutputs((prev) => ({
                        ...prev,
                        [plg.id]: JSON.stringify(res, null, 2),
                      }));
                    } catch (err) {
                      hub.setPluginCallOutputs((prev) => ({
                        ...prev,
                        [plg.id]:
                          err instanceof Error ? err.message : "Plugin execution failed.",
                      }));
                    }
                  }}
                >
                  <Play size={11} /> Test Plugin ({plg.tools[0].name})
                </button>
                {hub.pluginCallOutputs[plg.id] ? (
                  <pre className="zbJsonOutput" style={{ marginTop: 7, maxHeight: 130 }}>
                    {hub.pluginCallOutputs[plg.id]}
                  </pre>
                ) : null}
              </div>
            ) : null}
          </article>
        );
      })}
    </div>
  );
}
