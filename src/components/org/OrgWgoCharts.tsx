import type {
  OrgEmployeeItem,
  OrgFinanceBucket,
  OrgFinanceCategoryTotal,
} from "../../lib/api/apiOrg";

export function formatTokens(n: number): string {
  const safe = Number.isFinite(n) ? Math.max(0, n) : 0;
  if (safe >= 1_000_000) return `${(safe / 1_000_000).toFixed(2)}M`;
  if (safe >= 1_000) return `${(safe / 1_000).toFixed(1)}k`;
  return String(Math.round(safe));
}

export function formatUsd(usd: number): string {
  if (!Number.isFinite(usd) || Math.abs(usd) < 0.005) {
    if (Number.isFinite(usd) && usd > 0) return "<$0.01";
    return "$0.00";
  }
  const sign = usd < 0 ? "-" : "";
  const abs = Math.abs(usd);
  if (abs >= 1_000) {
    return `${sign}$${abs.toLocaleString("en-US", {
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    })}`;
  }
  return `${sign}$${abs.toFixed(2)}`;
}

function formatUsdCompact(usd: number): string {
  if (!Number.isFinite(usd) || Math.abs(usd) < 0.005) return "$0";
  const sign = usd < 0 ? "-" : "";
  const abs = Math.abs(usd);
  if (abs >= 1_000_000) return `${sign}$${(abs / 1_000_000).toFixed(1)}M`;
  if (abs >= 1_000) return `${sign}$${(abs / 1_000).toFixed(1)}k`;
  if (abs >= 10) return `${sign}$${abs.toFixed(0)}`;
  return `${sign}$${abs.toFixed(2)}`;
}

function truncateLabel(label: string, max: number): string {
  if (label.length <= max) return label;
  return `${label.slice(0, Math.max(1, max - 1))}…`;
}

const CATEGORY_PALETTE = [
  "var(--accent)",
  "#22c55e",
  "#f59e0b",
  "#a855f7",
  "#ec4899",
  "#14b8a6",
  "#6366f1",
  "#ef4444",
];

export function EmployeeSalaryChart({
  employees,
  period,
}: {
  readonly employees: readonly OrgEmployeeItem[];
  readonly period: "weekly" | "monthly";
}) {
  const rows = employees
    .map((e) => {
      const api = period === "weekly" ? e.weeklyApiCostUsd : e.monthlyApiCostUsd;
      const manual = period === "weekly" ? e.weeklyManualCostUsd : e.monthlyManualCostUsd;
      const total = period === "weekly" ? e.weeklyCostUsd : e.monthlyCostUsd;
      const displayName = e.employeeName?.trim()
        ? `${e.employeeName.trim()} (${e.title})`
        : e.title || e.id;
      return {
        id: e.id,
        label: displayName,
        shortLabel: truncateLabel(e.employeeName?.trim() || e.title || e.id, 18),
        api: Number.isFinite(api) ? Math.max(0, api) : 0,
        manual: Number.isFinite(manual) ? Math.max(0, manual) : 0,
        total: Number.isFinite(total) ? Math.max(0, total) : 0,
      };
    })
    .sort((a, b) => b.total - a.total);

  if (rows.length === 0) {
    return (
      <div className="zbWgoChartEmpty">
        No employees configured in My Org yet.
      </div>
    );
  }

  const maxVal = Math.max(0.01, ...rows.map((r) => r.total));
  const rowH = 30;
  const labelW = 148;
  const valueW = 76;
  const barAreaW = 360;
  const svgW = labelW + barAreaW + valueW;
  const svgH = Math.max(88, rows.length * rowH + 24);
  const allZero = rows.every((r) => r.total <= 0);

  return (
    <div className="zbWgoChartCard">
      <div className="zbWgoChartHead">
        <span className="zbWgoChartTitle">
          {period === "weekly" ? "Weekly" : "Monthly"} Cost Spend per Employee
        </span>
        <div className="zbWgoLegend">
          <span className="zbWgoLegendItem">
            <span className="zbWgoLegendSwatch zbWgoLegendSwatch--api" />
            API / Compute
          </span>
          <span className="zbWgoLegendItem">
            <span className="zbWgoLegendSwatch zbWgoLegendSwatch--manual" />
            Manual / Salary
          </span>
        </div>
      </div>

      {allZero ? (
        <div className="zbWgoChartHint">
          No {period} spend recorded yet — bars populate automatically from org token usage and Accountant entries.
        </div>
      ) : null}

      <div className="zbWgoSvgScroll">
        <svg
          className="zbWgoSvg"
          viewBox={`0 0 ${svgW} ${svgH}`}
          role="img"
          aria-label={`${period} cost spend per employee bar chart`}
        >
          {[0.25, 0.5, 0.75, 1].map((frac) => {
            const gx = labelW + barAreaW * frac;
            return (
              <line
                key={frac}
                x1={gx}
                y1={6}
                x2={gx}
                y2={svgH - 16}
                className="zbWgoGridLine"
              />
            );
          })}

          {rows.map((r, i) => {
            const y = 8 + i * rowH;
            const rawApiW = r.total > 0 ? Math.max(0, (r.api / maxVal) * barAreaW) : 0;
            const rawManW = r.total > 0 ? Math.max(0, (r.manual / maxVal) * barAreaW) : 0;
            const apiW = r.api > 0 ? Math.min(barAreaW, Math.max(2, rawApiW)) : 0;
            const remainW = Math.max(0, barAreaW - apiW);
            const manW = r.manual > 0 && remainW > 0 ? Math.min(remainW, Math.max(2, rawManW)) : 0;
            return (
              <g key={r.id}>
                <title>
                  {`${r.label}: Total ${formatUsd(r.total)} (API ${formatUsd(r.api)}, Manual ${formatUsd(r.manual)})`}
                </title>
                <text
                  x={labelW - 10}
                  y={y + 15}
                  textAnchor="end"
                  className="zbWgoAxisLabel"
                >
                  {r.shortLabel}
                </text>
                <rect
                  x={labelW}
                  y={y + 4}
                  width={barAreaW}
                  height={14}
                  rx={4}
                  className="zbWgoBarTrack"
                />
                {apiW > 0 ? (
                  <rect
                    x={labelW}
                    y={y + 4}
                    width={apiW}
                    height={14}
                    rx={manW > 0 ? 0 : 4}
                    className="zbWgoBarApi"
                  />
                ) : null}
                {manW > 0 ? (
                  <rect
                    x={labelW + apiW}
                    y={y + 4}
                    width={manW}
                    height={14}
                    rx={apiW > 0 ? 0 : 4}
                    className="zbWgoBarManual"
                  />
                ) : null}
                <text
                  x={labelW + barAreaW + 8}
                  y={y + 15}
                  className="zbWgoValueLabel"
                >
                  {formatUsd(r.total)}
                </text>
              </g>
            );
          })}
        </svg>
      </div>
    </div>
  );
}

export function RevenueProfitChart({
  buckets,
  period,
}: {
  readonly buckets: readonly OrgFinanceBucket[];
  readonly period: "weekly" | "monthly";
}) {
  if (buckets.length === 0) {
    return (
      <div className="zbWgoChartEmpty">
        No {period} revenue or spend buckets available yet.
      </div>
    );
  }

  const maxVal = Math.max(
    1,
    ...buckets.map((b) => Math.max(Math.abs(b.revenue), Math.abs(b.spend))),
  );
  const svgW = 640;
  const svgH = 232;
  const padL = 56;
  const padR = 16;
  const padT = 18;
  const padB = 58;
  const plotW = svgW - padL - padR;
  const plotH = svgH - padT - padB;
  const groupW = plotW / buckets.length;
  const barW = Math.min(20, Math.max(8, groupW * 0.28));
  const baselineY = padT + plotH;

  return (
    <div className="zbWgoChartCard">
      <div className="zbWgoChartHead">
        <span className="zbWgoChartTitle">
          Revenue vs. Spend ({period === "weekly" ? "Last 8 Weeks" : "Last 6 Months"})
        </span>
        <div className="zbWgoLegend">
          <span className="zbWgoLegendItem">
            <span className="zbWgoLegendSwatch zbWgoLegendSwatch--rev" />
            Revenue
          </span>
          <span className="zbWgoLegendItem">
            <span className="zbWgoLegendSwatch zbWgoLegendSwatch--spend" />
            Spend
          </span>
        </div>
      </div>

      <div className="zbWgoSvgScroll">
        <svg
          className="zbWgoSvg"
          viewBox={`0 0 ${svgW} ${svgH}`}
          role="img"
          aria-label={`Revenue vs spend ${period} chart`}
        >
          {[0, 0.25, 0.5, 0.75, 1].map((frac) => {
            const y = padT + plotH * (1 - frac);
            const tickVal = maxVal * frac;
            return (
              <g key={frac}>
                <line
                  x1={padL}
                  y1={y}
                  x2={svgW - padR}
                  y2={y}
                  className={frac === 0 ? "zbWgoBaseline" : "zbWgoGridLine"}
                />
                <text
                  x={padL - 8}
                  y={y + 4}
                  textAnchor="end"
                  className="zbWgoTickLabel"
                >
                  {formatUsdCompact(tickVal)}
                </text>
              </g>
            );
          })}

          {buckets.map((b, idx) => {
            const cx = padL + groupW * idx + groupW / 2;
            const revVal = Number.isFinite(b.revenue) ? Math.max(0, b.revenue) : 0;
            const spVal = Number.isFinite(b.spend) ? Math.max(0, b.spend) : 0;
            const net = Number.isFinite(b.profitLoss) ? b.profitLoss : revVal - spVal;
            const revH = revVal > 0 ? Math.max(2, (revVal / maxVal) * plotH) : 0;
            const spH = spVal > 0 ? Math.max(2, (spVal / maxVal) * plotH) : 0;
            const pnlRaw = net > 0 ? `+${formatUsdCompact(net)}` : formatUsdCompact(net);
            const pnlLabel = truncateLabel(pnlRaw, 10);
            return (
              <g key={`${b.label}-${idx}`}>
                <title>
                  {`${b.label}: Revenue ${formatUsd(revVal)} · Spend ${formatUsd(spVal)} · P&L ${net >= 0 ? "+" : ""}${formatUsd(net)}`}
                </title>
                <rect
                  x={cx - barW - 2}
                  y={baselineY - revH}
                  width={barW}
                  height={revH}
                  rx={3}
                  className="zbWgoBarRev"
                />
                <rect
                  x={cx + 2}
                  y={baselineY - spH}
                  width={barW}
                  height={spH}
                  rx={3}
                  className="zbWgoBarSpend"
                />
                <text
                  x={cx}
                  y={baselineY + 16}
                  textAnchor="middle"
                  className="zbWgoAxisLabel"
                >
                  {b.label}
                </text>
                <text
                  x={cx}
                  y={baselineY + 32}
                  textAnchor="middle"
                  className={`zbWgoPnlLabel${net < 0 ? " zbWgoPnlLabel--loss" : net > 0 ? " zbWgoPnlLabel--profit" : ""}`}
                >
                  {pnlLabel}
                </text>
              </g>
            );
          })}
        </svg>
      </div>
    </div>
  );
}

export function CategorySpendChart({
  categories,
  period,
}: {
  readonly categories: readonly OrgFinanceCategoryTotal[];
  readonly period: "weekly" | "monthly";
}) {
  const safe = categories
    .map((c) => ({
      category: c.category || "Other",
      amountUsd: Number.isFinite(c.amountUsd) ? Math.max(0, c.amountUsd) : 0,
    }))
    .filter((c) => c.amountUsd > 0);
  const total = safe.reduce((acc, c) => acc + c.amountUsd, 0);

  return (
    <div className="zbWgoChartCard">
      <div className="zbWgoChartHead">
        <span className="zbWgoChartTitle">
          Spend by Category ({period === "weekly" ? "This Week" : "This Month"})
        </span>
        <span className="zbMuted" style={{ fontSize: 11.5 }}>
          Total {formatUsd(total)}
        </span>
      </div>

      {safe.length === 0 ? (
        <div className="zbWgoChartEmpty">
          No category spend recorded for this {period === "weekly" ? "week" : "month"} yet. Use the Accountant ledger below to log expenses or add a new category.
        </div>
      ) : (
        <div className="zbWgoCatBars">
          {safe.map((c, idx) => {
            const pct = total > 0 ? (c.amountUsd / total) * 100 : 0;
            const color = CATEGORY_PALETTE[idx % CATEGORY_PALETTE.length];
            return (
              <div key={c.category} className="zbWgoCatRow">
                <div className="zbWgoCatMeta">
                  <span className="zbWgoCatName" title={c.category}>
                    <span
                      className="zbWgoCatDot"
                      style={{ background: color }}
                      aria-hidden="true"
                    />
                    {c.category}
                  </span>
                  <span className="zbWgoCatVals">
                    <strong>{formatUsd(c.amountUsd)}</strong>
                    <span>{pct.toFixed(0)}%</span>
                  </span>
                </div>
                <div className="zbWgoCatTrack">
                  <div
                    className="zbWgoCatFill"
                    style={{
                      width: `${Math.max(2, Math.min(100, pct))}%`,
                      background: color,
                    }}
                  />
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
