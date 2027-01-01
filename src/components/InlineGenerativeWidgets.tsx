import { useEffect, useId, useMemo, useRef, useState } from "react";
import {
  DEFAULT_SERIES_COLORS,
  DeclarativeChart,
  DeclarativeDiagram,
  formatScaledValue,
  lightenHexFallback,
  resolveGradientStops,
  resolvePaletteColor,
  type ChartSeries,
  type DiagramEdge,
  type DiagramNode,
} from "./widgets/chartAndDiagramWidgets";

export function SeamlessWidgetFrame({ code }: { readonly code: string }) {
  const frameId = useId();
  const iframeRef = useRef<HTMLIFrameElement | null>(null);
  const [height, setHeight] = useState<number>(180);
  const [isLight, setIsLight] = useState<boolean>(
    () =>
      typeof document !== "undefined" &&
      document.documentElement.getAttribute("data-theme") === "light",
  );

  useEffect(() => {
    const el = document.documentElement;
    const syncTheme = () => setIsLight(el.getAttribute("data-theme") === "light");
    syncTheme();
    const obs = new MutationObserver(syncTheme);
    obs.observe(el, { attributes: true, attributeFilter: ["data-theme"] });
    return () => obs.disconnect();
  }, []);

  useEffect(() => {
    function onMsg(ev: MessageEvent) {
      if (iframeRef.current?.contentWindow && ev.source !== iframeRef.current.contentWindow) {
        return;
      }
      const data = ev.data as { type?: string; id?: string; height?: number } | null;
      if (data?.type === "zeto-widget-height" && data.id === frameId && typeof data.height === "number") {
        setHeight(Math.max(40, Math.min(920, Math.ceil(data.height))));
      }
    }
    window.addEventListener("message", onMsg);
    return () => window.removeEventListener("message", onMsg);
  }, [frameId]);

  const srcDoc = useMemo(() => {
    const safeCode = typeof code === "string" ? code : "";
    const isFullDoc = /<!doctype|<html/i.test(safeCode);
    const scheme = isLight ? "light" : "dark";
    const themeVars = isLight
      ? `--ink:#142225;--ink-muted:#516468;--bg-card:#f4f6f3;--bg-track:rgba(16,40,44,0.12);--border:rgba(16,40,44,0.14);--accent:#006875;`
      : `--ink:#eceef0;--ink-muted:#90969e;--bg-card:#1a1c1f;--bg-track:rgba(255,255,255,0.12);--border:rgba(255,255,255,0.12);--accent:#22c5d4;`;
    const resizeScript = `<script>(function(){
      var id=${JSON.stringify(frameId)};
      function report(){
        var root=document.getElementById("zeto-widget-root");
        var h=root?Math.ceil(root.getBoundingClientRect().height):Math.max(document.body?document.body.scrollHeight:0,0);
        if(h>0&&window.parent)window.parent.postMessage({type:"zeto-widget-height",id:id,height:h+4},"*");
      }
      var target=document.getElementById("zeto-widget-root")||document.body;
      if(typeof ResizeObserver!=="undefined"&&target){new ResizeObserver(report).observe(target);}
      window.addEventListener("load",report);
      setTimeout(report,20);setTimeout(report,120);setTimeout(report,360);
    })();</script>`;
    const baseStyle = `<meta name="color-scheme" content="${scheme}"/><style>
      :root{color-scheme:${scheme};${themeVars}--green:#22c55e;--red:#ef4444;--blue:#3b82f6;--orange:#f59e0b;--purple:#a855f7;--teal:#22c5d4;}
      *{box-sizing:border-box}
      html,body{margin:0;padding:0;background:transparent!important;color:var(--ink);font-family:"Segoe UI Variable Text","Segoe UI",system-ui,sans-serif;font-size:14px;line-height:1.5;overflow:hidden}
      #zeto-widget-root{display:flow-root;width:100%}
      input[type=range]{width:100%;accent-color:var(--ink);cursor:pointer}
      button{font-family:inherit;cursor:pointer;border:1px solid var(--border);background:var(--bg-card);color:var(--ink);border-radius:8px;padding:6px 12px;font-size:13px;font-weight:500}
      svg{max-width:100%;height:auto;display:block}
    </style>`;

    if (isFullDoc) {
      const withStyle = /<\/head>/i.test(safeCode)
        ? safeCode.replace(/<\/head>/i, `${baseStyle}</head>`)
        : `${baseStyle}${safeCode}`;
      return /<\/body>/i.test(withStyle)
        ? withStyle.replace(/<\/body>/i, `${resizeScript}</body>`)
        : `${withStyle}${resizeScript}`;
    }
    return `<!doctype html><html><head><meta charset="utf-8"/>${baseStyle}</head><body><div id="zeto-widget-root">${safeCode}</div>${resizeScript}</body></html>`;
  }, [code, frameId, isLight]);

  return (
    <iframe
      ref={iframeRef}
      className="zbGenWidgetFrame"
      title="Interactive inline widget"
      sandbox="allow-scripts"
      srcDoc={srcDoc}
      style={{ height, colorScheme: isLight ? "light" : "dark", background: "transparent" }}
    />
  );
}

interface IndicatorItem {
  readonly text: string;
  readonly color?: string;
  readonly gradient?: string | readonly string[];
}

interface ProgressItem {
  readonly label: string;
  readonly value: number;
  readonly max?: number;
  readonly color?: string;
  readonly gradient?: string | readonly string[];
}

interface SliderOutputSpec {
  readonly label: string;
  readonly factor: number;
  readonly unit?: string;
  readonly decimals?: number;
}

interface KpiItem {
  readonly label: string;
  readonly value: string | number;
  readonly delta?: string;
  readonly color?: string;
  readonly gradient?: string | readonly string[];
}

interface PieSliceItem {
  readonly label: string;
  readonly value: number;
  readonly color?: string;
  readonly gradient?: string | readonly string[];
}

type ZetoUiSpec =
  | { readonly type: "indicators"; readonly items: readonly IndicatorItem[] }
  | { readonly type: "progress"; readonly items: readonly ProgressItem[] }
  | { readonly type: "kpi"; readonly title?: string; readonly items: readonly KpiItem[] }
  | {
      readonly type: "pie" | "donut";
      readonly title?: string;
      readonly donut?: boolean;
      readonly centerLabel?: string;
      readonly items: readonly PieSliceItem[];
    }
  | {
      readonly type: "chart";
      readonly chartType?: "line" | "bar";
      readonly stacked?: boolean;
      readonly title?: string;
      readonly labels: readonly string[];
      readonly series: readonly ChartSeries[];
      readonly yMax?: number;
    }
  | {
      readonly type: "diagram";
      readonly title?: string;
      readonly nodes: readonly DiagramNode[];
      readonly edges?: readonly DiagramEdge[];
    }
  | {
      readonly type: "slider";
      readonly title: string;
      readonly min: number;
      readonly max: number;
      readonly step?: number;
      readonly defaultValue: number;
      readonly unit?: string;
      readonly decimals?: number;
      readonly outputs: readonly SliderOutputSpec[];
      readonly note?: string;
    };

function mapStatusColor(raw: unknown): string | undefined {
  if (typeof raw !== "string") return undefined;
  const s = raw.trim().toLowerCase();
  if (!s) return undefined;
  if (/^(ok|good|done|ready|active|healthy|online|pass|passed|success|verified|completed)$/.test(s)) return "green";
  if (/^(warn|warning|pending|degraded|slow|partial|caution|draft|paused)$/.test(s)) return "orange";
  if (/^(err|error|fail|failed|offline|down|blocked|critical|missing)$/.test(s)) return "red";
  if (/^(info|running|in_progress|active_run|loading)$/.test(s)) return "blue";
  return raw;
}

function DeclarativeIndicators({ items }: { readonly items: readonly IndicatorItem[] }) {
  const safeItems = items.filter((it) => it !== null && it !== undefined);
  return (
    <div className="zbGenIndicators">
      {safeItems.map((raw, idx) => {
        const obj =
          typeof raw === "string"
            ? { text: raw }
            : (raw as unknown as Record<string, unknown>);
        const baseText = obj.text ?? obj.label ?? obj.title ?? obj.name ?? "";
        const valSuffix = obj.value ?? obj.detail ?? obj.status ?? "";
        const displayText =
          baseText && valSuffix && typeof valSuffix !== "object"
            ? `${String(baseText)} — ${String(valSuffix)}`
            : String(baseText || valSuffix || "");
        const colorKey = obj.color ?? mapStatusColor(obj.status) ?? mapStatusColor(obj.state) ?? "blue";
        const pal = resolvePaletteColor(colorKey, "blue");
        const grad = resolveGradientStops(colorKey, obj.gradient, "blue");
        return (
          <div key={idx} className="zbGenIndicatorRow" style={{ color: grad ? grad[0] : pal.fg }}>
            <span
              className="zbGenDot"
              style={{ background: grad ? `linear-gradient(135deg, ${grad[0]}, ${grad[1]})` : pal.fg }}
            />
            <span>{displayText}</span>
          </div>
        );
      })}
    </div>
  );
}

function DeclarativeProgress({ items }: { readonly items: readonly ProgressItem[] }) {
  const safeItems = items.filter((it): it is ProgressItem => Boolean(it && typeof it === "object"));
  return (
    <div className="zbGenProgressList">
      {safeItems.map((item, idx) => {
        const maxNum = Number(item.max);
        const max = Number.isFinite(maxNum) && maxNum > 0 ? maxNum : 100;
        const valNum = Number(item.value);
        const pct = Math.max(0, Math.min(100, ((Number.isFinite(valNum) ? valNum : 0) / max) * 100));
        const fallback = DEFAULT_SERIES_COLORS[idx % DEFAULT_SERIES_COLORS.length];
        const pal = resolvePaletteColor(item.color, fallback);
        const grad = resolveGradientStops(item.color, item.gradient, fallback);
        return (
          <div key={idx} className="zbGenProgressItem">
            <div className="zbGenProgressHead">
              <span className="zbGenProgressLabel">{String(item.label ?? "")}</span>
              <span className="zbGenProgressVal">{Math.round(pct)}%</span>
            </div>
            <div className="zbGenProgressTrack">
              <div
                className="zbGenProgressFill"
                style={{
                  width: `${pct}%`,
                  background: grad
                    ? `linear-gradient(90deg, ${grad[0]}, ${grad[1]})`
                    : `linear-gradient(90deg, ${pal.fg}, ${lightenHexFallback(item.color ?? fallback)})`,
                }}
              />
            </div>
          </div>
        );
      })}
    </div>
  );
}

function DeclarativeKpi({
  title,
  items,
}: {
  readonly title?: string;
  readonly items: readonly KpiItem[];
}) {
  const safeItems = items.filter((it): it is KpiItem => Boolean(it && typeof it === "object"));
  return (
    <div className="zbGenChartWrap">
      {title ? <div className="zbGenChartTitle">{String(title)}</div> : null}
      <div className="zbGenKpiRow">
        {safeItems.map((item, idx) => {
          const fallback = DEFAULT_SERIES_COLORS[idx % DEFAULT_SERIES_COLORS.length];
          const pal = resolvePaletteColor(item.color, fallback);
          const grad = resolveGradientStops(item.color, item.gradient, fallback);
          const deltaStr = item.delta !== undefined && item.delta !== null ? String(item.delta).trim() : "";
          const deltaColor = deltaStr.startsWith("+")
            ? "var(--ok)"
            : deltaStr.startsWith("-")
              ? "var(--warn)"
              : grad
                ? grad[0]
                : pal.fg;
          const labelStr = String(item.label ?? "");
          return (
            <div
              key={idx}
              className="zbGenKpiCard"
              style={
                grad
                  ? {
                      borderColor: grad[0],
                      background: `linear-gradient(135deg, ${grad[0]}1f, ${grad[1]}0f)`,
                    }
                  : item.color
                    ? { borderColor: pal.border, background: pal.bg }
                    : undefined
              }
            >
              <span className="zbGenKpiLabel" title={labelStr}>
                {labelStr}
              </span>
              <span className="zbGenKpiValue">{String(item.value ?? "")}</span>
              {deltaStr ? (
                <span className="zbGenKpiDelta" style={{ color: deltaColor }}>
                  {deltaStr}
                </span>
              ) : null}
            </div>
          );
        })}
      </div>
    </div>
  );
}

function DeclarativePie({
  title,
  items,
  isDonut,
  centerLabel,
}: {
  readonly title?: string;
  readonly items: readonly PieSliceItem[];
  readonly isDonut: boolean;
  readonly centerLabel?: string;
}) {
  const gradPrefix = useId().replace(/[^a-zA-Z0-9_-]/g, "");
  const cleanItems = items
    .filter((it): it is PieSliceItem => Boolean(it && typeof it === "object"))
    .map((it, idx) => {
      const rawVal = Number(it.value);
      const val = Number.isFinite(rawVal) ? Math.max(0, rawVal) : 0;
      const fallback = DEFAULT_SERIES_COLORS[idx % DEFAULT_SERIES_COLORS.length];
      const pal = resolvePaletteColor(it.color, fallback);
      const grad = resolveGradientStops(it.color, it.gradient, fallback);
      const c1 = grad ? grad[0] : pal.fg;
      const c2 = grad ? grad[1] : lightenHexFallback(it.color ?? fallback);
      return { ...it, label: String(it.label ?? ""), val, c1, c2, gradId: `${gradPrefix}-p-${idx}` };
    })
    .filter((it) => it.val > 0);
  const total = cleanItems.reduce((sum, it) => sum + it.val, 0);
  const cx = 92;
  const cy = 92;
  const r = 74;
  const innerR = isDonut ? 44 : 0;

  let curAngle = -Math.PI / 2;
  const slices = cleanItems.map((it) => {
    const frac = total > 0 ? it.val / total : 0;
    const sweep = frac * Math.PI * 2;
    const a0 = curAngle;
    const a1 = curAngle + sweep;
    curAngle = a1;
    const largeArc = sweep > Math.PI ? 1 : 0;
    const x0 = cx + Math.cos(a0) * r;
    const y0 = cy + Math.sin(a0) * r;
    const x1 = cx + Math.cos(a1) * r;
    const y1 = cy + Math.sin(a1) * r;
    let d = "";
    if (frac >= 0.9999) {
      d = isDonut
        ? `M ${cx} ${cy - r} A ${r} ${r} 0 1 1 ${cx - 0.01} ${cy - r} Z M ${cx} ${cy - innerR} A ${innerR} ${innerR} 0 1 0 ${cx - 0.01} ${cy - innerR} Z`
        : `M ${cx} ${cy - r} A ${r} ${r} 0 1 1 ${cx - 0.01} ${cy - r} Z`;
    } else if (isDonut) {
      const ix0 = cx + Math.cos(a0) * innerR;
      const iy0 = cy + Math.sin(a0) * innerR;
      const ix1 = cx + Math.cos(a1) * innerR;
      const iy1 = cy + Math.sin(a1) * innerR;
      d = `M ${x0} ${y0} A ${r} ${r} 0 ${largeArc} 1 ${x1} ${y1} L ${ix1} ${iy1} A ${innerR} ${innerR} 0 ${largeArc} 0 ${ix0} ${iy0} Z`;
    } else {
      d = `M ${cx} ${cy} L ${x0} ${y0} A ${r} ${r} 0 ${largeArc} 1 ${x1} ${y1} Z`;
    }
    return { ...it, frac, pct: Math.round(frac * 1000) / 10, d };
  });

  return (
    <div className="zbGenChartWrap">
      {title ? <div className="zbGenChartTitle">{title}</div> : null}
      <div className="zbGenPieWrap">
        <svg viewBox="0 0 184 184" className="zbGenPieSvg" role="img" aria-label={title || (isDonut ? "Donut chart" : "Pie chart")}>
          <defs>
            {slices.map((s, idx) => (
              <linearGradient key={idx} id={s.gradId} x1="0" y1="0" x2="1" y2="1">
                <stop offset="0%" stopColor={s.c1} />
                <stop offset="100%" stopColor={s.c2} />
              </linearGradient>
            ))}
          </defs>
          {slices.map((s, idx) => (
            <path
              key={idx}
              d={s.d}
              fill={`url(#${s.gradId})`}
              fillRule="evenodd"
              stroke="var(--bg-canvas)"
              strokeWidth="1.5"
            >
              <title>{`${s.label}: ${s.val} (${s.pct}%)`}</title>
            </path>
          ))}
          {isDonut ? (
            <text
              x={cx}
              y={cy + 4}
              textAnchor="middle"
              fontSize="13"
              fontWeight="600"
              fill="var(--ink)"
            >
              {centerLabel || `${Math.round(total * 10) / 10}`}
            </text>
          ) : null}
        </svg>
        <div className="zbGenPieLegend">
          {slices.map((s, idx) => (
            <div key={idx} className="zbGenPieLegendRow">
              <span className="zbGenLegendItem">
                <span
                  className="zbGenDot"
                  style={{ background: `linear-gradient(135deg, ${s.c1}, ${s.c2})` }}
                />
                <span>{s.label}</span>
              </span>
              <span style={{ color: "var(--ink-muted)", fontVariantNumeric: "tabular-nums" }}>
                {s.val} ({s.pct}%)
              </span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function DeclarativeSlider({
  spec,
}: {
  readonly spec: Extract<ZetoUiSpec, { readonly type: "slider" }> & {
    readonly value?: number;
    readonly color?: string;
    readonly gradient?: string | readonly string[];
  };
}) {
  const safeMin = Number.isFinite(Number(spec.min)) ? Number(spec.min) : 0;
  const safeMax = Number.isFinite(Number(spec.max)) ? Number(spec.max) : safeMin + 100;
  const safeStep = Number.isFinite(Number(spec.step)) && Number(spec.step) > 0 ? Number(spec.step) : 1;
  const rawInit = spec.defaultValue ?? spec.value;
  const initVal = Number.isFinite(Number(rawInit)) ? Number(rawInit) : safeMin;
  const [val, setVal] = useState<number>(Math.max(safeMin, Math.min(safeMax, initVal)));
  const clampedVal = Math.max(safeMin, Math.min(safeMax, val));
  const safeOutputs = (Array.isArray(spec.outputs) ? spec.outputs : []).filter(
    (o): o is SliderOutputSpec => Boolean(o && typeof o === "object"),
  );
  const titleStr = String(spec.title ?? "Calculator");
  const accent = spec.color ? resolvePaletteColor(spec.color, "teal").fg : undefined;

  return (
    <div className="zbGenSliderCard">
      <div className="zbGenSliderTitle">{titleStr}</div>
      <div className="zbGenSliderHero" style={accent ? { color: accent } : undefined}>
        {formatScaledValue(clampedVal, spec.unit, spec.decimals)}
      </div>
      <input
        type="range"
        className="zbGenRange"
        min={safeMin}
        max={safeMax}
        step={safeStep}
        value={clampedVal}
        style={accent ? { accentColor: accent } : undefined}
        aria-label={titleStr}
        onChange={(e) => setVal(Number(e.target.value))}
      />
      {safeOutputs.length > 0 ? (
        <div className="zbGenSliderGrid">
          {safeOutputs.map((out, idx) => {
            const factor = Number.isFinite(Number(out.factor)) ? Number(out.factor) : 1;
            return (
              <div key={idx} className="zbGenSliderMetric">
                <div className="zbGenSliderMetricLabel">{String(out.label ?? "")}</div>
                <div className="zbGenSliderMetricVal">
                  {formatScaledValue(clampedVal * factor, out.unit, out.decimals)}
                </div>
              </div>
            );
          })}
        </div>
      ) : null}
      {spec.note ? <div className="zbGenSliderNote">{String(spec.note)}</div> : null}
    </div>
  );
}

export function DeclarativeZetoUi({ rawJson }: { readonly rawJson: string }) {
  const parsed = useMemo(() => {
    try {
      return JSON.parse(rawJson) as ZetoUiSpec;
    } catch {
      return null;
    }
  }, [rawJson]);

  if (!parsed || typeof parsed !== "object") {
    return <pre className="zbGenFallbackPre">{rawJson}</pre>;
  }

  if (parsed.type === "indicators" && Array.isArray(parsed.items)) {
    return <DeclarativeIndicators items={parsed.items} />;
  }
  if (parsed.type === "progress" && Array.isArray(parsed.items)) {
    return <DeclarativeProgress items={parsed.items} />;
  }
  if (parsed.type === "kpi" && Array.isArray(parsed.items)) {
    return <DeclarativeKpi title={parsed.title} items={parsed.items} />;
  }
  if ((parsed.type === "pie" || parsed.type === "donut") && Array.isArray(parsed.items)) {
    return (
      <DeclarativePie
        title={parsed.title}
        items={parsed.items}
        isDonut={parsed.type === "donut" || parsed.donut === true}
        centerLabel={parsed.centerLabel}
      />
    );
  }
  const rawChart = parsed as unknown as Record<string, unknown>;
  const rawType = typeof rawChart.type === "string" ? rawChart.type.toLowerCase() : "";
  const rawLabels = Array.isArray(rawChart.labels)
    ? rawChart.labels
    : Array.isArray(rawChart.x)
      ? rawChart.x
      : Array.isArray(rawChart.categories)
        ? rawChart.categories
        : null;
  if (
    (rawType === "chart" || rawType === "bar" || rawType === "line") &&
    rawLabels &&
    Array.isArray(rawChart.series)
  ) {
    const rawKind = String(rawChart.chartType ?? rawChart.chart_type ?? rawType).toLowerCase();
    const chartType: "line" | "bar" = rawKind === "bar" || rawKind === "stacked" ? "bar" : "line";
    return (
      <DeclarativeChart
        chartType={chartType}
        stacked={rawChart.stacked === true || rawKind === "stacked"}
        title={typeof rawChart.title === "string" ? rawChart.title : undefined}
        labels={rawLabels.map((l) => String(l ?? ""))}
        series={rawChart.series as readonly ChartSeries[]}
        yMax={typeof rawChart.yMax === "number" ? rawChart.yMax : undefined}
      />
    );
  }
  if (parsed.type === "slider") {
    return <DeclarativeSlider spec={parsed} />;
  }
  if (parsed.type === "diagram" && Array.isArray(parsed.nodes)) {
    return <DeclarativeDiagram title={parsed.title} nodes={parsed.nodes} edges={parsed.edges} />;
  }

  return <pre className="zbGenFallbackPre">{rawJson}</pre>;
}
