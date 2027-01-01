import { useId, useMemo } from "react";

const COLOR_MAP: Record<string, { readonly fg: string; readonly bg: string; readonly border: string }> = {
  green: {
    fg: "#22c55e",
    bg: "rgba(34, 197, 94, 0.12)",
    border: "rgba(34, 197, 94, 0.65)",
  },
  red: {
    fg: "#ef4444",
    bg: "rgba(239, 68, 68, 0.12)",
    border: "rgba(239, 68, 68, 0.65)",
  },
  blue: {
    fg: "#3b82f6",
    bg: "rgba(59, 130, 246, 0.13)",
    border: "rgba(59, 130, 246, 0.7)",
  },
  orange: {
    fg: "#f59e0b",
    bg: "rgba(245, 158, 11, 0.12)",
    border: "rgba(245, 158, 11, 0.65)",
  },
  purple: {
    fg: "#a855f7",
    bg: "rgba(168, 85, 247, 0.13)",
    border: "rgba(168, 85, 247, 0.7)",
  },
  teal: {
    fg: "#22c5d4",
    bg: "rgba(34, 197, 212, 0.12)",
    border: "rgba(34, 197, 212, 0.65)",
  },
  cyan: {
    fg: "#06b6d4",
    bg: "rgba(6, 182, 212, 0.13)",
    border: "rgba(6, 182, 212, 0.7)",
  },
  rose: {
    fg: "#f43f5e",
    bg: "rgba(244, 63, 94, 0.12)",
    border: "rgba(244, 63, 94, 0.65)",
  },
  neutral: {
    fg: "var(--ink)",
    bg: "var(--bg-surface-2)",
    border: "var(--border-strong)",
  },
};

export function resolvePaletteColor(raw?: unknown, fallback = "blue") {
  const safeStr = typeof raw === "string" ? raw : "";
  const key = (safeStr || fallback).trim().toLowerCase();
  if (COLOR_MAP[key]) return COLOR_MAP[key];
  if (safeStr && /^#[0-9a-f]{3,8}$/i.test(safeStr.trim())) {
    const hex = safeStr.trim();
    return { fg: hex, bg: `${hex}20`, border: `${hex}b0` };
  }
  return COLOR_MAP[fallback] ?? COLOR_MAP.blue;
}

export function resolveGradientStops(
  rawColor?: unknown,
  rawGradient?: unknown,
  fallback = "blue",
): readonly [string, string] | null {
  if (Array.isArray(rawGradient) && rawGradient.length >= 2) {
    return [
      resolvePaletteColor(String(rawGradient[0] ?? ""), fallback).fg,
      resolvePaletteColor(String(rawGradient[rawGradient.length - 1] ?? ""), fallback).fg,
    ];
  }
  const colorStr = typeof rawColor === "string" ? rawColor.trim() : "";
  const src =
    typeof rawGradient === "string" && rawGradient.trim() ? rawGradient.trim() : colorStr;
  if (src.includes("->")) {
    const [a, b] = src.split("->").map((s) => s.trim());
    if (a && b) return [resolvePaletteColor(a, fallback).fg, resolvePaletteColor(b, fallback).fg];
  }
  const pairMatch = /^(?:linear-gradient\([^,]*,)?\s*(#[0-9a-f]{3,8}|[a-z]+)\s*,\s*(#[0-9a-f]{3,8}|[a-z]+)\)?$/i.exec(src);
  if (pairMatch && rawGradient) {
    return [resolvePaletteColor(pairMatch[1], fallback).fg, resolvePaletteColor(pairMatch[2], fallback).fg];
  }
  return null;
}

export function lightenHexFallback(colorKey: unknown): string {
  const safe = typeof colorKey === "string" ? colorKey : "blue";
  const pairs: Record<string, string> = {
    blue: "#38bdf8",
    green: "#4ade80",
    purple: "#c084fc",
    orange: "#fbbf24",
    red: "#fb7185",
    teal: "#67e8f9",
    cyan: "#60a5fa",
    rose: "#fda4af",
  };
  return pairs[safe.toLowerCase()] ?? safe;
}

export const DEFAULT_SERIES_COLORS = ["blue", "green", "purple", "orange", "red", "teal"];

export function formatScaledValue(val: number, unit?: unknown, decimals?: unknown): string {
  const num = Number.isFinite(val) ? val : 0;
  const d =
    typeof decimals === "number" && Number.isFinite(decimals)
      ? Math.max(0, Math.min(8, Math.floor(decimals)))
      : Number.isInteger(num)
        ? 0
        : 1;
  const formatted = num.toLocaleString("en-US", {
    minimumFractionDigits: d,
    maximumFractionDigits: d,
  });
  const u = typeof unit === "string" ? unit : "";
  return u ? `${formatted}${u.startsWith(" ") || u.length > 2 ? ` ${u}` : u}` : formatted;
}

export interface ChartSeries {
  readonly name: string;
  readonly color?: string;
  readonly gradient?: string | readonly string[];
  readonly values: readonly number[];
}

export interface DiagramNode {
  readonly id: string;
  readonly label: string;
  readonly color?: string;
  readonly gradient?: string | readonly string[];
  readonly row?: number;
  readonly col?: number;
}

export interface DiagramEdge {
  readonly from: string;
  readonly to: string;
  readonly label?: string;
}

export function DeclarativeChart({
  chartType = "line",
  stacked = false,
  title,
  labels,
  series,
  yMax,
}: {
  readonly chartType?: "line" | "bar";
  readonly stacked?: boolean;
  readonly title?: string;
  readonly labels: readonly string[];
  readonly series: readonly ChartSeries[];
  readonly yMax?: number;
}) {
  const width = 680;
  const padL = 44;
  const padR = 20;
  const padT = 18;
  const safeLabels = Array.isArray(labels) ? labels.map((l) => String(l ?? "")) : [];
  const safeSeries = Array.isArray(series)
    ? series
        .filter((s): s is ChartSeries => Boolean(s && typeof s === "object"))
        .map((s, sIdx) => {
          const rawData = (s as unknown as { readonly data?: unknown }).data;
          const rawArr = Array.isArray(s.values)
            ? s.values
            : Array.isArray(rawData)
              ? rawData
              : [];
          return {
            ...s,
            name: String(s.name ?? `Series ${sIdx + 1}`),
            values: rawArr.map((v) => {
              const n = Number(v);
              return Number.isFinite(n) ? n : 0;
            }),
          };
        })
    : [];
  const xCount = Math.max(safeLabels.length, ...safeSeries.map((s) => s.values.length), 1);
  const allVals =
    chartType === "bar" && stacked
      ? Array.from({ length: xCount }, (_, idx) =>
          safeSeries.reduce((sum, s) => sum + Math.max(0, s.values[idx] ?? 0), 0),
        )
      : safeSeries.flatMap((s) => s.values);
  const numericYMax = typeof yMax === "number" && Number.isFinite(yMax) && yMax > 0 ? yMax : undefined;
  const computedMax = allVals.reduce((m, v) => (v > m ? v : m), 0);
  const rawMax = numericYMax ?? (computedMax > 0 ? computedMax : 10);
  const { niceMax, ticks, step } = useMemo(() => {
    const target = Number.isFinite(rawMax) && rawMax > 0 ? rawMax : 10;
    const rawStep = target / 4;
    const exp = Math.floor(Math.log10(Math.max(rawStep, 1e-9)));
    const mag = Math.pow(10, Number.isFinite(exp) ? exp : 0);
    const norm = rawStep / mag;
    const niceMult =
      norm <= 1 ? 1 : norm <= 2 ? 2 : norm <= 2.5 ? 2.5 : norm <= 5 ? 5 : 10;
    let chosenStep = niceMult * mag;
    let count = Math.max(1, Math.min(10, Math.ceil(target / chosenStep)));
    if (count > 5) {
      const nextMult =
        niceMult === 1 ? 2 : niceMult === 2 ? 2.5 : niceMult === 2.5 ? 5 : 10;
      chosenStep = nextMult * mag;
      count = Math.max(1, Math.min(10, Math.ceil(target / chosenStep)));
    }
    if (numericYMax !== undefined) {
      const fixedTicks = count >= 2 ? count : 4;
      return { niceMax: chosenStep * fixedTicks, ticks: fixedTicks, step: chosenStep };
    }
    const finalTicks = Math.max(4, count);
    return { niceMax: chosenStep * finalTicks, ticks: finalTicks, step: chosenStep };
  }, [rawMax, numericYMax]);
  const plotW = width - padL - padR;
  const slotW = plotW / xCount;
  const maxLabelLen = safeLabels.reduce((m, l) => Math.max(m, l.length), 0);
  const estimatedLabelPx = maxLabelLen * 6.4;
  const tiltLabels = xCount > 1 && estimatedLabelPx > slotW - 6;
  const padB = tiltLabels ? Math.min(108, Math.max(58, Math.round(maxLabelLen * 3.8 + 20))) : 34;
  const height = 246 + padB;
  const plotH = height - padT - padB;

  const xPos = (idx: number) => {
    if (chartType === "bar") {
      return padL + slotW * idx + slotW / 2;
    }
    if (xCount <= 1) return padL + plotW / 2;
    return padL + (idx / (xCount - 1)) * plotW;
  };
  const yPos = (val: number) => {
    const safeVal = Number.isFinite(val) ? val : 0;
    const denom = niceMax > 0 ? niceMax : 10;
    return padT + plotH - (Math.max(0, safeVal) / denom) * plotH;
  };

  const chartGradPrefix = useId().replace(/[^a-zA-Z0-9_-]/g, "");
  const seriesMeta = useMemo(
    () =>
      safeSeries.map((s, sIdx) => {
        const fallback = DEFAULT_SERIES_COLORS[sIdx % DEFAULT_SERIES_COLORS.length];
        const pal = resolvePaletteColor(s.color, fallback);
        const explicitGrad = resolveGradientStops(s.color, s.gradient, fallback);
        const c1 = explicitGrad ? explicitGrad[0] : pal.fg;
        const c2 = explicitGrad ? explicitGrad[1] : lightenHexFallback(s.color ?? fallback);
        const gradId = `${chartGradPrefix}-s-${sIdx}`;
        const areaGradId = `${chartGradPrefix}-a-${sIdx}`;
        return { pal, c1, c2, gradId, areaGradId, hasCustomGrad: Boolean(explicitGrad) };
      }),
    [safeSeries, chartGradPrefix],
  );

  return (
    <div className="zbGenChartWrap">
      {title ? <div className="zbGenChartTitle">{title}</div> : null}
      <svg viewBox={`0 0 ${width} ${height}`} className="zbGenChartSvg" role="img" aria-label={title || "Chart"}>
        <defs>
          {seriesMeta.map((m, sIdx) => (
            <g key={sIdx}>
              <linearGradient id={m.gradId} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor={m.c2} stopOpacity="1" />
                <stop offset="100%" stopColor={m.c1} stopOpacity="0.92" />
              </linearGradient>
              <linearGradient id={m.areaGradId} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor={m.c1} stopOpacity="0.22" />
                <stop offset="100%" stopColor={m.c2} stopOpacity="0.01" />
              </linearGradient>
            </g>
          ))}
        </defs>
        {Array.from({ length: ticks + 1 }, (_, t) => {
          const v = Number((step * t).toFixed(4));
          const y = yPos(v);
          return (
            <g key={t}>
              <line
                x1={padL}
                y1={y}
                x2={width - padR}
                y2={y}
                stroke="var(--border)"
                strokeDasharray="3 3"
              />
              <text
                x={padL - 8}
                y={y + 4}
                textAnchor="end"
                fontSize="11.5"
                fill="var(--ink-muted)"
              >
                {v}
              </text>
            </g>
          );
        })}

        {safeLabels.map((lbl, idx) => {
          const x = xPos(idx);
          const rawLabel = lbl;
          const displayLabel =
            tiltLabels && rawLabel.length > 24 ? `${rawLabel.slice(0, 23)}…` : rawLabel;
          if (tiltLabels) {
            const ty = padT + plotH + 14;
            return (
              <text
                key={idx}
                x={x}
                y={ty}
                textAnchor="end"
                fontSize="11"
                fill="var(--ink-muted)"
                transform={`rotate(-32 ${x} ${ty})`}
              >
                <title>{rawLabel}</title>
                {displayLabel}
              </text>
            );
          }
          return (
            <text
              key={idx}
              x={x}
              y={height - 10}
              textAnchor="middle"
              fontSize="11.5"
              fill="var(--ink-muted)"
            >
              <title>{rawLabel}</title>
              {displayLabel}
            </text>
          );
        })}

        {chartType === "bar"
          ? stacked
            ? Array.from({ length: xCount }, (_, idx) => {
                const barW = Math.min(44, (plotW / xCount) * 0.58);
                const bx = xPos(idx) - barW / 2;
                let cum = 0;
                return (
                  <g key={idx}>
                    {safeSeries.map((s, sIdx) => {
                      const val = Math.max(0, s.values[idx] ?? 0);
                      if (val <= 0) return null;
                      const yBottom = yPos(cum);
                      cum += val;
                      const yTop = yPos(cum);
                      const h = Math.max(1.5, yBottom - yTop);
                      const meta = seriesMeta[sIdx];
                      const isTop = sIdx === safeSeries.length - 1;
                      return (
                        <rect
                          key={sIdx}
                          x={bx}
                          y={yTop}
                          width={barW}
                          height={h}
                          rx={isTop ? 3 : 0}
                          fill={`url(#${meta.gradId})`}
                        >
                          <title>{`${s.name} (${safeLabels[idx] ?? idx + 1}): ${val} · cumulative ${cum}`}</title>
                        </rect>
                      );
                    })}
                  </g>
                );
              })
            : safeSeries.map((s, sIdx) => {
                const meta = seriesMeta[sIdx];
                const slotW = plotW / xCount;
                const groupW = Math.min(48, slotW * 0.72);
                const barW = Math.max(6, groupW / Math.max(1, safeSeries.length) - 3);
                return (
                  <g key={sIdx}>
                    {s.values.map((rawVal, idx) => {
                      const val = Number(rawVal) || 0;
                      const y = yPos(val);
                      const h = Math.max(2, padT + plotH - y);
                      const bx = xPos(idx) - groupW / 2 + sIdx * (barW + 3);
                      return (
                        <rect
                          key={idx}
                          x={bx}
                          y={y}
                          width={barW}
                          height={h}
                          rx={3}
                          fill={`url(#${meta.gradId})`}
                        >
                          <title>{`${s.name} (${safeLabels[idx] ?? idx + 1}): ${val}`}</title>
                        </rect>
                      );
                    })}
                  </g>
                );
              })
          : safeSeries.map((s, sIdx) => {
              const meta = seriesMeta[sIdx];
              const pts = s.values.map((rawVal, idx) => ({
                x: xPos(idx),
                y: yPos(Number(rawVal) || 0),
                val: Number(rawVal) || 0,
              }));
              const poly = pts.map((p) => `${p.x},${p.y}`).join(" ");
              const baselineY = padT + plotH;
              const areaPath =
                pts.length > 1
                  ? `M ${pts[0].x},${baselineY} ` +
                    pts.map((p) => `L ${p.x},${p.y}`).join(" ") +
                    ` L ${pts[pts.length - 1].x},${baselineY} Z`
                  : "";
              const yVals = pts.map((p) => p.y);
              const isFlat = yVals.length > 0 && Math.max(...yVals) - Math.min(...yVals) < 0.5;
              return (
                <g key={sIdx}>
                  {areaPath ? <path d={areaPath} fill={`url(#${meta.areaGradId})`} /> : null}
                  {pts.length > 1 ? (
                    <polyline
                      fill="none"
                      stroke={isFlat ? meta.c1 : `url(#${meta.gradId})`}
                      strokeWidth="2.4"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                      points={poly}
                    />
                  ) : null}
                  {pts.map((p, idx) => (
                    <circle
                      key={idx}
                      cx={p.x}
                      cy={p.y}
                      r="4.2"
                      fill={meta.c1}
                      stroke="var(--bg-canvas)"
                      strokeWidth="1.5"
                    >
                      <title>{`${s.name} (${safeLabels[idx] ?? idx + 1}): ${p.val}`}</title>
                    </circle>
                  ))}
                </g>
              );
            })}
      </svg>

      {safeSeries.length > 0 ? (
        <div className="zbGenChartLegend">
          {safeSeries.map((s, idx) => {
            const meta = seriesMeta[idx];
            return (
              <span key={idx} className="zbGenLegendItem">
                <span
                  className="zbGenDot"
                  style={{ background: `linear-gradient(135deg, ${meta.c2}, ${meta.c1})` }}
                />
                <span>{s.name}</span>
              </span>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}

export function DeclarativeDiagram({
  title,
  nodes,
  edges = [],
}: {
  readonly title?: string;
  readonly nodes: readonly DiagramNode[];
  readonly edges?: readonly DiagramEdge[];
}) {
  const safeNodes = useMemo(
    () =>
      (Array.isArray(nodes) ? nodes : [])
        .filter((n): n is DiagramNode => Boolean(n && typeof n === "object"))
        .map((n, idx) => {
          const raw = n as unknown as Record<string, unknown>;
          return {
            id: String(raw.id ?? `n-${idx}`),
            label: String(raw.label ?? raw.text ?? raw.title ?? raw.name ?? raw.id ?? `Node ${idx + 1}`),
            color: n.color,
            gradient: n.gradient,
            row: typeof raw.row === "number" && Number.isFinite(raw.row) ? raw.row : undefined,
            col: typeof raw.col === "number" && Number.isFinite(raw.col) ? raw.col : undefined,
          };
        }),
    [nodes],
  );
  const safeEdges = useMemo(
    () =>
      (Array.isArray(edges) ? edges : [])
        .filter((e): e is DiagramEdge => Boolean(e && typeof e === "object"))
        .map((e) => {
          const raw = e as unknown as Record<string, unknown>;
          return {
            from: String(raw.from ?? ""),
            to: String(raw.to ?? ""),
            label: raw.label !== undefined && raw.label !== null ? String(raw.label) : undefined,
          };
        }),
    [edges],
  );

  const layout = useMemo(() => {
    const hasExplicitRows = safeNodes.some((n) => typeof n.row === "number");
    const rowById = new Map<string, number>();

    if (hasExplicitRows) {
      safeNodes.forEach((n, idx) => rowById.set(n.id, n.row ?? idx));
    } else {
      const indeg = new Map<string, number>();
      safeNodes.forEach((n) => indeg.set(n.id, 0));
      safeEdges.forEach((e) => indeg.set(e.to, (indeg.get(e.to) ?? 0) + 1));
      const queue: string[] = safeNodes.filter((n) => (indeg.get(n.id) ?? 0) === 0).map((n) => n.id);
      if (queue.length === 0 && safeNodes.length > 0) queue.push(safeNodes[0].id);
      queue.forEach((id) => rowById.set(id, 0));

      let guard = 0;
      while (queue.length > 0 && guard < 128) {
        guard++;
        const cur = queue.shift()!;
        const r = rowById.get(cur) ?? 0;
        for (const e of safeEdges) {
          if (e.from === cur) {
            const nextR = Math.max(rowById.get(e.to) ?? 0, r + 1);
            rowById.set(e.to, nextR);
            if (!queue.includes(e.to)) queue.push(e.to);
          }
        }
      }
      safeNodes.forEach((n) => {
        if (!rowById.has(n.id)) rowById.set(n.id, 0);
      });
    }

    const rowMap = new Map<number, DiagramNode[]>();
    safeNodes.forEach((n) => {
      const r = rowById.get(n.id) ?? 0;
      const list = rowMap.get(r) ?? [];
      list.push(n);
      rowMap.set(r, list);
    });

    const sortedRows = Array.from(rowMap.keys()).sort((a, b) => a - b);
    const hasEdgeLabels = safeEdges.some((e) => Boolean(e.label && e.label.trim()));
    const canvasW = 720;
    const outerMargin = 24;
    const boxW = 212;
    const boxH = 54;
    const rowGap = hasEdgeLabels ? 64 : 42;
    const posById = new Map<
      string,
      { readonly x: number; readonly y: number; readonly w: number; readonly rowIdx: number; readonly node: DiagramNode }
    >();

    sortedRows.forEach((rVal, rIdx) => {
      const rowNodes = [...(rowMap.get(rVal) ?? [])].sort((a, b) => (a.col ?? 0) - (b.col ?? 0));
      const count = rowNodes.length;
      const gapX = 22;
      const availW = canvasW - outerMargin * 2;
      const effBoxW = count > 2 ? Math.min(boxW, Math.max(72, Math.floor((availW - gapX * (count - 1)) / count))) : boxW;
      const totalW = count * effBoxW + Math.max(0, count - 1) * gapX;
      const startX = (canvasW - totalW) / 2;
      const y = 16 + rIdx * (boxH + rowGap);

      rowNodes.forEach((n, cIdx) => {
        const x = startX + cIdx * (effBoxW + gapX);
        posById.set(n.id, { x, y, w: effBoxW, rowIdx: rIdx, node: n });
      });
    });

    const totalH = Math.max(96, sortedRows.length * (boxH + rowGap) - rowGap + 32);
    return { canvasW, totalH, boxH, rowGap, posById, hasEdgeLabels };
  }, [safeNodes, safeEdges]);

  const diagGradPrefix = useId().replace(/[^a-zA-Z0-9_-]/g, "");

  // Compute routed edge geometry and label positions first so ALL edge paths render
  // beneath ALL label pill masks (prevents crossing lines from covering text).
  const routedEdges = useMemo(() => {
    const outCount = new Map<string, number>();
    const inCount = new Map<string, number>();
    for (const e of safeEdges) {
      outCount.set(e.from, (outCount.get(e.from) ?? 0) + 1);
      inCount.set(e.to, (inCount.get(e.to) ?? 0) + 1);
    }

    return safeEdges
      .map((e, idx) => {
        const fromPos = layout.posById.get(e.from);
        const toPos = layout.posById.get(e.to);
        if (!fromPos || !toPos) return null;

        const rowDiff = toPos.rowIdx - fromPos.rowIdx;
        const x1Center = fromPos.x + fromPos.w / 2;
        const x2Center = toPos.x + toPos.w / 2;
        let d = "";
        let lx = (x1Center + x2Center) / 2;
        let ly = (fromPos.y + layout.boxH + toPos.y) / 2;
        let anchor: "start" | "middle" | "end" = "middle";

        if (rowDiff === 0) {
          // Same-row horizontal connection: side-to-side (never through box center)
          const goingRight = toPos.x >= fromPos.x;
          const sx = goingRight ? fromPos.x + fromPos.w : fromPos.x;
          const sy = fromPos.y + layout.boxH / 2;
          const tx = goingRight ? toPos.x : toPos.x + toPos.w;
          const ty = toPos.y + layout.boxH / 2;
          d = `M ${sx} ${sy} L ${tx} ${ty}`;
          lx = (sx + tx) / 2;
          ly = sy - 10;
        } else if (rowDiff === 1) {
          // Adjacent-row connection: place horizontal bus high enough when labeled so
          // each branch label sits cleanly centered above its own destination box.
          const y1 = fromPos.y + layout.boxH;
          const y2 = toPos.y;
          const span = y2 - y1;
          const fanOut = (outCount.get(e.from) ?? 0) > 1;
          const fanIn = (inCount.get(e.to) ?? 0) > 1;
          const busY = layout.hasEdgeLabels
            ? fanOut && !fanIn
              ? y1 + Math.round(span * 0.34)
              : !fanOut && fanIn
                ? y1 + Math.round(span * 0.66)
                : y1 + Math.round(span * 0.5)
            : y1 + Math.round(span * 0.5);

          if (Math.abs(x1Center - x2Center) < 2) {
            d = `M ${x1Center} ${y1} L ${x2Center} ${y2}`;
          } else {
            const r = Math.min(8, Math.abs(x2Center - x1Center) / 2, Math.abs(busY - y1), Math.abs(y2 - busY));
            const dir = x2Center > x1Center ? 1 : -1;
            d = `M ${x1Center} ${y1} L ${x1Center} ${busY - r} Q ${x1Center} ${busY} ${x1Center + dir * r} ${busY} L ${x2Center - dir * r} ${busY} Q ${x2Center} ${busY} ${x2Center} ${busY + r} L ${x2Center} ${y2}`;
          }

          if (fanOut && !fanIn) {
            lx = x2Center;
            ly = busY + (y2 - busY) * 0.48;
          } else if (!fanOut && fanIn) {
            lx = x1Center;
            ly = y1 + (busY - y1) * 0.52;
          } else {
            lx = x2Center;
            ly = y1 + span * 0.5;
          }
        } else {
          // Multi-row or upward back-edge: route around nearest outer gutter so it never cuts across middle nodes
          const goRight = x1Center + x2Center >= layout.canvasW;
          const gutterX = goRight ? layout.canvasW - 14 - (idx % 3) * 5 : 14 + (idx % 3) * 5;
          const sy = fromPos.y + layout.boxH / 2;
          const sx = goRight ? fromPos.x + fromPos.w : fromPos.x;
          const ty = toPos.y + layout.boxH / 2;
          const tx = goRight ? toPos.x + toPos.w : toPos.x;
          d = `M ${sx} ${sy} L ${gutterX} ${sy} L ${gutterX} ${ty} L ${tx} ${ty}`;
          lx = gutterX + (goRight ? -8 : 8);
          ly = (sy + ty) / 2;
          anchor = goRight ? "end" : "start";
        }

        return { idx, d, lx, ly, anchor, label: e.label?.trim() || "" };
      })
      .filter((item): item is NonNullable<typeof item> => item !== null);
  }, [safeEdges, layout]);

  function wrapNodeLabel(raw: unknown, maxChars: number): string[] {
    const clean = String(raw ?? "").trim();
    if (clean.length <= maxChars) return [clean];
    const words = clean.split(/\s+/);
    const lines: string[] = [];
    let cur = "";
    for (let wi = 0; wi < words.length; wi++) {
      const w = words[wi];
      const next = cur ? `${cur} ${w}` : w;
      if (next.length <= maxChars) {
        cur = next;
      } else {
        if (cur) lines.push(cur);
        if (lines.length === 1) {
          const rest = words.slice(wi).join(" ");
          lines.push(rest.length > maxChars ? `${rest.slice(0, maxChars - 1)}…` : rest);
          return lines;
        }
        cur = w;
      }
    }
    if (cur) lines.push(cur.length > maxChars ? `${cur.slice(0, maxChars - 1)}…` : cur);
    return lines.slice(0, 2);
  }

  return (
    <div className="zbGenDiagramWrap">
      {title ? <div className="zbGenChartTitle">{title}</div> : null}
      <svg
        viewBox={`0 0 ${layout.canvasW} ${layout.totalH}`}
        className="zbGenDiagramSvg"
        role="img"
        aria-label={title || "Architecture diagram"}
      >
        <defs>
          <marker
            id={`${diagGradPrefix}-arrow`}
            viewBox="0 0 8 8"
            refX="7"
            refY="4"
            markerWidth="6"
            markerHeight="6"
            orient="auto-start-reverse"
          >
            <path d="M 1 1 L 7 4 L 1 7 z" fill="var(--border-strong)" />
          </marker>
          {Array.from(layout.posById.values()).map(({ node }, nIdx) => {
            const explicitGrad = resolveGradientStops(node.color, node.gradient, "neutral");
            if (!explicitGrad) return null;
            return (
              <linearGradient key={node.id} id={`${diagGradPrefix}-n-${nIdx}`} x1="0" y1="0" x2="1" y2="1">
                <stop offset="0%" stopColor={explicitGrad[0]} stopOpacity="0.24" />
                <stop offset="100%" stopColor={explicitGrad[1]} stopOpacity="0.14" />
              </linearGradient>
            );
          })}
        </defs>

        {/* Layer 1: Connector paths */}
        {routedEdges.map((re) => (
          <path
            key={`edge-${re.idx}`}
            d={re.d}
            fill="none"
            stroke="var(--border-strong)"
            strokeWidth="1.5"
            strokeLinejoin="round"
            markerEnd={`url(#${diagGradPrefix}-arrow)`}
          />
        ))}

        {/* Layer 2: Label pills above all paths so stems never cut through text */}
        {routedEdges.map((re) => {
          if (!re.label) return null;
          const pillW = Math.max(36, Math.round(re.label.length * 6.2 + 14));
          const pillH = 18;
          const pillX =
            re.anchor === "end"
              ? re.lx - pillW + 5
              : re.anchor === "start"
                ? re.lx - 5
                : re.lx - pillW / 2;
          return (
            <g key={`lbl-${re.idx}`}>
              <rect
                x={pillX}
                y={re.ly - pillH / 2}
                width={pillW}
                height={pillH}
                rx={6}
                fill="var(--bg-canvas)"
                stroke="var(--border)"
                strokeWidth="0.75"
              />
              <text
                x={re.lx}
                y={re.ly + 3.5}
                textAnchor={re.anchor}
                fontSize="11"
                fill="var(--ink-secondary)"
              >
                {re.label}
              </text>
            </g>
          );
        })}

        {/* Layer 3: Nodes */}
        {Array.from(layout.posById.values()).map(({ x, y, w, node }, nIdx) => {
          const pal = resolvePaletteColor(node.color, "neutral");
          const explicitGrad = resolveGradientStops(node.color, node.gradient, "neutral");
          const maxChars = Math.max(12, Math.floor((w - 20) / 6.7));
          const wrapped = wrapNodeLabel(node.label, maxChars);
          return (
            <g key={node.id}>
              <rect
                x={x}
                y={y}
                width={w}
                height={layout.boxH}
                rx={12}
                fill={explicitGrad ? `url(#${diagGradPrefix}-n-${nIdx})` : pal.bg}
                stroke={explicitGrad ? explicitGrad[0] : pal.border}
                strokeWidth="1.5"
              />
              <text
                x={x + w / 2}
                y={
                  wrapped.length === 2
                    ? y + layout.boxH / 2 - 4
                    : y + layout.boxH / 2 + 4.5
                }
                textAnchor="middle"
                fontSize="13"
                fontWeight="500"
                fill="var(--ink)"
              >
                <title>{node.label}</title>
                {wrapped.map((ln, li) => (
                  <tspan
                    key={li}
                    x={x + w / 2}
                    dy={li === 0 ? 0 : 15}
                  >
                    {ln}
                  </tspan>
                ))}
              </text>
            </g>
          );
        })}
      </svg>
    </div>
  );
}
