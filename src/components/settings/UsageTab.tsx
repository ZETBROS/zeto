import { useCallback, useEffect, useState } from "react";
import { AlertCircle } from "lucide-react";
import { apiFetch } from "../../lib/api/apiClient";
import "../../styles/usage.css";

type UsageSource = "zetbros" | "api-local";
type UsageScope = "assistant" | "chats" | "org";
type UsagePeriod = "daily" | "monthly";

interface UsageBucket {
  readonly date: string;
  readonly label: string;
  readonly tokens: number;
  readonly thinkingTokens: number;
  readonly answerTokens: number;
  readonly costUsd: number;
  readonly messages: number;
}

interface UsageModelRow {
  readonly modelId: string;
  readonly tokens: number;
  readonly thinkingTokens: number;
  readonly answerTokens: number;
  readonly costUsd: number;
  readonly messages: number;
}

interface UsageScopeData {
  readonly totalTokens: number;
  readonly thinkingTokens: number;
  readonly answerTokens: number;
  readonly totalCostUsd: number;
  readonly messageCount: number;
  readonly daily: readonly UsageBucket[];
  readonly monthly: readonly UsageBucket[];
  readonly byModel: readonly UsageModelRow[];
}

interface RemoteUsageModelRow {
  readonly model?: string;
  readonly requests?: number;
  readonly credits?: number;
}

interface RemoteUsageData {
  readonly totalCredits?: number;
  readonly totalEvents?: number;
  readonly totalInputTokens?: number;
  readonly totalOutputTokens?: number;
  readonly byModel?: readonly RemoteUsageModelRow[];
}

interface UsageApiResponse {
  readonly ok: boolean;
  readonly pricingConfigured: boolean;
  readonly assistant: UsageScopeData;
  readonly chats: UsageScopeData;
  readonly org: UsageScopeData;
  readonly zetbros?: {
    readonly assistant: UsageScopeData;
    readonly chats: UsageScopeData;
    readonly org: UsageScopeData;
    readonly remote?: RemoteUsageData | null;
  };
  readonly apiLocal?: {
    readonly assistant: UsageScopeData;
    readonly chats: UsageScopeData;
    readonly org: UsageScopeData;
  };
}

const SOURCE_TABS: readonly { readonly id: UsageSource; readonly label: string }[] = [
  { id: "zetbros", label: "ZetBros" },
  { id: "api-local", label: "API / Local" },
];

const SCOPE_TABS: readonly { readonly id: UsageScope; readonly label: string }[] = [
  { id: "assistant", label: "Assistant" },
  { id: "chats", label: "Chats" },
  { id: "org", label: "Org" },
];

function fmtTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return String(Math.round(n));
}

function fmtUsd(v: number): string {
  if (!Number.isFinite(v) || v <= 0) return "$0.00";
  if (v < 0.01) return `$${v.toFixed(4)}`;
  return `$${v.toFixed(2)}`;
}

function fmtCredits(v: number | undefined): string {
  const n = Number(v ?? 0);
  if (!Number.isFinite(n) || n <= 0) return "0";
  return n.toLocaleString("en-US", { maximumFractionDigits: 2 });
}

function UsageChart({
  buckets,
  period,
  scopeLabel,
  showCost,
}: {
  readonly buckets: readonly UsageBucket[];
  readonly period: UsagePeriod;
  readonly scopeLabel: string;
  readonly showCost: boolean;
}) {
  const hasAny = buckets.some((b) => b.tokens > 0 || (showCost && b.costUsd > 0));
  if (!hasAny) {
    return (
      <div className="zbUsageChartCard">
        <div className="zbUsageEmpty">
          No {period === "daily" ? "14-day" : "6-month"} usage recorded for {scopeLabel} yet.
        </div>
      </div>
    );
  }

  const maxTok = Math.max(1, ...buckets.map((b) => b.tokens));
  const maxCost = Math.max(0.0001, ...buckets.map((b) => b.costUsd));
  const svgW = 640;
  const svgH = 220;
  const padL = 52;
  const padR = showCost ? 56 : 20;
  const padT = 18;
  const padB = 40;
  const plotW = svgW - padL - padR;
  const plotH = svgH - padT - padB;
  const baselineY = padT + plotH;
  const groupW = plotW / Math.max(1, buckets.length);
  const barW = showCost
    ? Math.min(18, Math.max(6, groupW * 0.34))
    : Math.min(24, Math.max(8, groupW * 0.52));
  const labelEvery = buckets.length > 8 ? 2 : 1;

  return (
    <div className="zbUsageChartCard">
      <div className="zbUsageChartHead">
        <span className="zbUsageChartTitle">
          {scopeLabel} {showCost ? "Tokens & Price" : "Tokens"} ({period === "daily" ? "Last 14 Days" : "Last 6 Months"})
        </span>
        <div className="zbUsageLegend">
          <span className="zbUsageLegendItem">
            <span className="zbUsageSwatch zbUsageSwatch--tok" />
            Tokens
          </span>
          {showCost ? (
            <span className="zbUsageLegendItem">
              <span className="zbUsageSwatch zbUsageSwatch--cost" />
              Price
            </span>
          ) : null}
        </div>
      </div>

      <div className="zbUsageSvgWrap">
        <svg
          className="zbUsageSvg"
          viewBox={`0 0 ${svgW} ${svgH}`}
          role="img"
          aria-label={
            showCost
              ? `${scopeLabel} ${period} token and price chart`
              : `${scopeLabel} ${period} token chart`
          }
        >
          {[0, 0.25, 0.5, 0.75, 1].map((frac) => {
            const y = padT + plotH * (1 - frac);
            return (
              <g key={frac}>
                <line
                  x1={padL}
                  y1={y}
                  x2={svgW - padR}
                  y2={y}
                  className={frac === 0 ? "zbUsageBaseline" : "zbUsageGrid"}
                />
                <text x={padL - 8} y={y + 3.5} textAnchor="end" className="zbUsageTick">
                  {fmtTokens(maxTok * frac)}
                </text>
                {showCost ? (
                  <text x={svgW - padR + 8} y={y + 3.5} textAnchor="start" className="zbUsageTick">
                    {fmtUsd(maxCost * frac)}
                  </text>
                ) : null}
              </g>
            );
          })}

          {buckets.map((b, i) => {
            const cx = padL + groupW * i + groupW / 2;
            const tokH = b.tokens > 0 ? Math.max(2, (b.tokens / maxTok) * plotH) : 0;
            const costH = showCost && b.costUsd > 0 ? Math.max(2, (b.costUsd / maxCost) * plotH) : 0;
            const tooltip = showCost
              ? `${b.label}: ${fmtTokens(b.tokens)} tokens (Think ${fmtTokens(b.thinkingTokens)} · Reply ${fmtTokens(b.answerTokens)}) · ${fmtUsd(b.costUsd)} · ${b.messages} msg`
              : `${b.label}: ${fmtTokens(b.tokens)} tokens (Think ${fmtTokens(b.thinkingTokens)} · Reply ${fmtTokens(b.answerTokens)}) · ${b.messages} msg`;
            return (
              <g key={b.date}>
                <title>{tooltip}</title>
                <rect
                  x={showCost ? cx - barW - 1.5 : cx - barW / 2}
                  y={baselineY - tokH}
                  width={barW}
                  height={tokH}
                  rx={2.5}
                  className="zbUsageBarTok"
                />
                {showCost ? (
                  <rect
                    x={cx + 1.5}
                    y={baselineY - costH}
                    width={barW}
                    height={costH}
                    rx={2.5}
                    className="zbUsageBarCost"
                  />
                ) : null}
                {i % labelEvery === 0 || i === buckets.length - 1 ? (
                  <text x={cx} y={baselineY + 18} textAnchor="middle" className="zbUsageAxisLabel">
                    {b.label}
                  </text>
                ) : null}
              </g>
            );
          })}
        </svg>
      </div>
    </div>
  );
}

export function UsageTab({ backendOnline }: { readonly backendOnline: boolean }) {
  const [source, setSource] = useState<UsageSource>("zetbros");
  const [scope, setScope] = useState<UsageScope>("assistant");
  const [period, setPeriod] = useState<UsagePeriod>("daily");
  const [data, setData] = useState<UsageApiResponse | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const loadUsage = useCallback(async () => {
    if (!backendOnline) return;
    try {
      const res = await apiFetch<UsageApiResponse>("/api/settings/usage");
      setData(res);
      setErrorMsg(null);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "Failed to load usage.");
    }
  }, [backendOnline]);

  useEffect(() => {
    void loadUsage();
  }, [loadUsage]);

  useEffect(() => {
    function onAuthSync() {
      void loadUsage();
    }
    window.addEventListener("zeto-account-auth-changed", onAuthSync);
    return () => window.removeEventListener("zeto-account-auth-changed", onAuthSync);
  }, [loadUsage]);

  const isZetBros = source === "zetbros";
  const active = isZetBros
    ? data?.zetbros?.[scope] ?? null
    : data?.apiLocal?.[scope] ?? data?.[scope] ?? null;
  const remoteZb = isZetBros ? data?.zetbros?.remote ?? null : null;
  const scopeLabel = SCOPE_TABS.find((t) => t.id === scope)?.label ?? scope;
  const buckets = active ? (period === "daily" ? active.daily : active.monthly) : [];

  return (
    <div className="zbUsageRoot">
      <div className="zbUsageToolbar">
        <div className="zbUsageTabs" role="tablist" aria-label="Usage provider source">
          {SOURCE_TABS.map((t) => (
            <button
              key={t.id}
              type="button"
              role="tab"
              aria-selected={source === t.id}
              className={`zbUsageTabBtn${source === t.id ? " zbUsageTabBtn--active" : ""}`}
              onClick={() => setSource(t.id)}
            >
              {t.label}
            </button>
          ))}
        </div>

        <div className="zbUsageTabs" role="tablist" aria-label="Usage scope">
          {SCOPE_TABS.map((t) => (
            <button
              key={t.id}
              type="button"
              role="tab"
              aria-selected={scope === t.id}
              className={`zbUsageTabBtn${scope === t.id ? " zbUsageTabBtn--active" : ""}`}
              onClick={() => setScope(t.id)}
            >
              {t.label}
            </button>
          ))}
        </div>

        <div className="zbUsageTabs" role="tablist" aria-label="Usage period">
          <button
            type="button"
            role="tab"
            aria-selected={period === "daily"}
            className={`zbUsageTabBtn${period === "daily" ? " zbUsageTabBtn--active" : ""}`}
            onClick={() => setPeriod("daily")}
          >
            14 Days
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={period === "monthly"}
            className={`zbUsageTabBtn${period === "monthly" ? " zbUsageTabBtn--active" : ""}`}
            onClick={() => setPeriod("monthly")}
          >
            6 Months
          </button>
        </div>
      </div>

      {!backendOnline ? (
        <div className="zbUsageNote">Backend is offline — live usage will appear once connected.</div>
      ) : null}

      {errorMsg ? (
        <div className="zbUsageNote" role="alert" style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <AlertCircle size={14} />
          <span>{errorMsg}</span>
        </div>
      ) : null}

      <div className={isZetBros ? "zbUsageKpiGrid" : "zbUsageKpiGrid zbUsageKpiGrid--three"}>
        <div className="zbUsageKpiCard">
          <span className="zbUsageKpiLabel">Total Tokens</span>
          <span className="zbUsageKpiValue">{fmtTokens(active?.totalTokens ?? 0)}</span>
          <span className="zbUsageKpiSub">{scopeLabel}</span>
        </div>
        <div className="zbUsageKpiCard">
          <span className="zbUsageKpiLabel">Thinking / Reply</span>
          <span className="zbUsageKpiValue">
            {fmtTokens(active?.thinkingTokens ?? 0)} / {fmtTokens(active?.answerTokens ?? 0)}
          </span>
          <span className="zbUsageKpiSub">Token split</span>
        </div>
        {isZetBros ? (
          <div className="zbUsageKpiCard">
            <span className="zbUsageKpiLabel">Credits / Price</span>
            <span className="zbUsageKpiValue">
              {remoteZb ? `${fmtCredits(remoteZb.totalCredits)} cr` : fmtUsd(active?.totalCostUsd ?? 0)}
            </span>
            <span className="zbUsageKpiSub">
              {remoteZb ? "30d ZetBros account" : "ZetBros models"}
            </span>
          </div>
        ) : null}
        <div className="zbUsageKpiCard">
          <span className="zbUsageKpiLabel">Messages</span>
          <span className="zbUsageKpiValue">{active?.messageCount ?? 0}</span>
          <span className="zbUsageKpiSub">Counted turns</span>
        </div>
      </div>

      <UsageChart
        buckets={buckets}
        period={period}
        scopeLabel={scopeLabel}
        showCost={isZetBros}
      />

      <div className="zbUsageTableWrap">
        <table className="zbUsageTable">
          <thead>
            <tr>
              <th>Model</th>
              <th className="zbUsageNum">Messages</th>
              <th className="zbUsageNum">Thinking</th>
              <th className="zbUsageNum">Reply</th>
              <th className="zbUsageNum">Total Tokens</th>
              {isZetBros ? <th className="zbUsageNum">Price</th> : null}
            </tr>
          </thead>
          <tbody>
            {active && active.byModel.length > 0 ? (
              active.byModel.map((row) => (
                <tr key={row.modelId}>
                  <td>{row.modelId}</td>
                  <td className="zbUsageNum">{row.messages}</td>
                  <td className="zbUsageNum">{fmtTokens(row.thinkingTokens)}</td>
                  <td className="zbUsageNum">{fmtTokens(row.answerTokens)}</td>
                  <td className="zbUsageNum">{fmtTokens(row.tokens)}</td>
                  {isZetBros ? (
                    <td className="zbUsageNum">{fmtUsd(row.costUsd)}</td>
                  ) : null}
                </tr>
              ))
            ) : (
              <tr>
                <td colSpan={isZetBros ? 6 : 5} className="zbUsageEmpty" style={{ padding: 14 }}>
                  No {isZetBros ? "ZetBros" : "API / local"} model usage recorded for {scopeLabel} yet.
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}
