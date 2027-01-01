import type { ReactNode } from "react";
import katex from "katex";
import "katex/dist/katex.min.css";
import { FileText } from "lucide-react";
import type { CanvasArtifact, CanvasArtifactKind } from "../../types";
import { api, getApiAuthHeaders } from "../../lib/api";

const CHAT_TITLE_MARKER_RE = /\[\[CHAT_TITLE:[^\]\r\n]{0,120}\]\][ \t]*(?:\r?\n)?/gi;

export function stripInternalMarkers(raw: string): string {
  return String(raw ?? "").replace(CHAT_TITLE_MARKER_RE, "");
}

export interface LegacyBtwItem {
  readonly question: string;
  readonly answer: string;
}

export type ParsedBlock =
  | { readonly type: "prose"; readonly text: string }
  | { readonly type: "code"; readonly language: string; readonly title?: string; readonly code: string }
  | { readonly type: "svg"; readonly title: string; readonly code: string }
  | { readonly type: "html"; readonly title: string; readonly code: string }
  | { readonly type: "widget"; readonly code: string }
  | { readonly type: "zeto-ui"; readonly rawJson: string }
  | { readonly type: "orkas"; readonly title: string; readonly rawJson: string; readonly html: string }
  | { readonly type: "artifact"; readonly artifact: CanvasArtifact }
  | { readonly type: "table"; readonly headers: readonly string[]; readonly rows: readonly (readonly string[])[] };

function looksLikeFilePath(val: string): boolean {
  const s = val.trim();
  if (!s || s.length > 260 || /[\r\n]/.test(s)) return false;
  if (/^https?:\/\//i.test(s)) return false;
  // Windows absolute path with file extension: e.g. D:\About me\ABOUT_ME.md
  if (/^[A-Za-z]:[\\/].+\.[A-Za-z0-9]{1,10}$/.test(s)) return true;
  // Relative or Unix path with separator and extension: e.g. src/App.tsx, ./README.md
  if (/^(?:\.\.?[\\/]|\/)?(?:[^\\/:*?"<>|\s]+[\\/])+[^\\/:*?"<>|\s]+\.[A-Za-z0-9]{1,10}$/.test(s)) {
    return true;
  }
  // Standalone common document/code filename: e.g. ABOUT_ME.md, package.json, main.rs
  if (/^[A-Za-z0-9_.-]+\.(?:md|txt|ts|tsx|js|jsx|json|rs|py|html|css|scss|csv|xlsx|docx|pdf|pptx|yml|yaml|toml|sql|sh|ps1|xml|svg)$/i.test(s)) {
    return true;
  }
  return false;
}

function renderMathNode(tex: string, displayMode: boolean, key: string | number): ReactNode {
  const cleaned = tex.trim();
  if (!cleaned) return null;
  try {
    const html = katex.renderToString(cleaned, {
      displayMode,
      throwOnError: false,
      strict: false,
      trust: false,
    });
    return displayMode ? (
      <div
        key={key}
        className="zbMathDisplay"
        dangerouslySetInnerHTML={{ __html: html }}
      />
    ) : (
      <span
        key={key}
        className="zbMathInline"
        dangerouslySetInnerHTML={{ __html: html }}
      />
    );
  } catch {
    return displayMode ? (
      <div key={key} className="zbMathDisplay">
        {cleaned}
      </div>
    ) : (
      <span key={key} className="zbMathInline">
        {cleaned}
      </span>
    );
  }
}

function isLikelyInlineDollarMath(inner: string): boolean {
  const s = inner.trim();
  if (!s || s.length > 400) return false;
  if (/^\d[\d,.]*(?:\s+(?:and|or|to|per|for|from|in|of|then|more|less)\b|,)/i.test(s)) {
    return false;
  }
  return true;
}

const INLINE_TOKEN_RE =
  /(`+)(?!`)([\s\S]*?[^`])\1(?!`)|``|`[^`]+`|\\\[(?:(?!\\\])[\s\S])+?\\\]|\$\$(?:(?!\$\$)[\s\S])+?\$\$|\\\((?:(?!\\\))[\s\S])+?\\\)|(?<!\\|\$)\$(?!\s)(?:\\.|[^$\\\r\n])+?(?<!\s)\$(?!\$|\d)|\*\*[^*]+\*\*|\*[^*\n]+\*|!\[[^\]]*\]\([^)]+\)|\[[^\]]+\]\([^)]+\)/g;

export function renderInlineSpans(
  text: string,
  onOpenFile?: (filePath: string) => void,
  onOpenCanvas?: (artifact: CanvasArtifact) => void,
): ReactNode {
  const parts: string[] = [];
  const re = new RegExp(INLINE_TOKEN_RE.source, "g");
  let lastIdx = 0;
  let match: RegExpExecArray | null;
  while ((match = re.exec(text)) !== null) {
    if (match.index > lastIdx) {
      parts.push(text.slice(lastIdx, match.index));
    }
    parts.push(match[0]);
    lastIdx = match.index + match[0].length;
  }
  if (lastIdx < text.length) {
    parts.push(text.slice(lastIdx));
  }
  return parts.map((part, idx) => {
    if (part.startsWith("`") && part.endsWith("`") && part.length >= 2) {
      const openRun = part.match(/^`+/)?.[0].length ?? 1;
      const closeRun = part.match(/`+$/)?.[0].length ?? 1;
      const strip = openRun === closeRun && part.length > openRun * 2 ? openRun : 1;
      const inner = part.slice(strip, part.length - strip).trim();
      if (onOpenFile && looksLikeFilePath(inner)) {
        return (
          <button
            key={idx}
            type="button"
            className="zbInlineFileChip"
            title={`Open ${inner} in right panel`}
            onClick={() => onOpenFile(inner)}
          >
            <FileText size={12} className="zbInlineFileChipIcon" />
            <span>{inner}</span>
          </button>
        );
      }
      return <code key={idx}>{inner}</code>;
    }
    if (part.startsWith("\\[") && part.endsWith("\\]") && part.length >= 4) {
      return renderMathNode(part.slice(2, -2), true, idx);
    }
    if (part.startsWith("$$") && part.endsWith("$$") && part.length >= 4) {
      return renderMathNode(part.slice(2, -2), true, idx);
    }
    if (part.startsWith("\\(") && part.endsWith("\\)") && part.length >= 4) {
      return renderMathNode(part.slice(2, -2), false, idx);
    }
    if (part.startsWith("$") && part.endsWith("$") && part.length >= 3 && !part.startsWith("$$")) {
      const inner = part.slice(1, -1);
      if (isLikelyInlineDollarMath(inner)) {
        return renderMathNode(inner, false, idx);
      }
      return part;
    }
    if (part.startsWith("**") && part.endsWith("**") && part.length >= 4) {
      return <strong key={idx}>{renderInlineSpans(part.slice(2, -2), onOpenFile, onOpenCanvas)}</strong>;
    }
    if (part.startsWith("*") && part.endsWith("*") && part.length >= 3) {
      return <em key={idx}>{renderInlineSpans(part.slice(1, -1), onOpenFile, onOpenCanvas)}</em>;
    }
    const imgMatch = part.match(/^!\[([^\]]*)\]\(([^)]+)\)$/);
    if (imgMatch) {
      const [, alt, src] = imgMatch;
      return (
        <img
          key={idx}
          src={src}
          alt={alt}
          className="zbInlineVisualImg"
          loading="lazy"
        />
      );
    }
    const linkMatch = part.match(/^\[([^\]]+)\]\(([^)]+)\)$/);
    if (linkMatch) {
      const [, label, rawHref] = linkMatch;
      const href = rawHref.trim();
      const apiDocMatch = /^(?:https?:\/\/(?:127\.0\.0\.1|localhost):\d+)?(\/api\/(?:docs|artifacts)\/.+)$/i.exec(href);
      if (apiDocMatch) {
        const apiPath = apiDocMatch[1].replace(/^\/api\/artifacts\//i, "/api/docs/");
        const resolved = api.uploads.resolveUrl(apiPath);
        const filename = decodeURIComponent(apiPath.split("/").pop() || label || "document");
        const ext = (filename.split(".").pop() || "").toLowerCase();
        const kind: CanvasArtifactKind =
          ext === "html" || ext === "htm"
            ? "html"
            : ext === "pdf"
              ? "pdf"
              : ext === "docx"
                ? "docx"
                : ext === "xlsx"
                  ? "xlsx"
                  : ext === "csv"
                    ? "csv"
                    : ext === "pptx"
                      ? "pptx"
                      : "markdown";
        return (
          <button
            key={idx}
            type="button"
            className="zbInlineLink"
            onClick={() => {
              if (!onOpenCanvas) return;
              if (kind === "html" || kind === "markdown" || kind === "csv") {
                void fetch(resolved, { headers: getApiAuthHeaders() })
                  .then((r) => (r.ok ? r.text() : ""))
                  .then((content) => {
                    onOpenCanvas({
                      id: `doc-link-${Date.now().toString(36)}`,
                      kind,
                      title: label || filename,
                      filename,
                      content,
                      url: resolved,
                      downloadUrl: resolved,
                    });
                  })
                  .catch(() => {
                    onOpenCanvas({
                      id: `doc-link-${Date.now().toString(36)}`,
                      kind,
                      title: label || filename,
                      filename,
                      url: resolved,
                      downloadUrl: resolved,
                    });
                  });
              } else {
                onOpenCanvas({
                  id: `doc-link-${Date.now().toString(36)}`,
                  kind,
                  title: label || filename,
                  filename,
                  url: resolved,
                  downloadUrl: resolved,
                });
              }
            }}
          >
            {label}
          </button>
        );
      }
      const localPath = /^file:\/\/\//i.test(href)
        ? decodeURIComponent(href.replace(/^file:\/\/\/+/i, ""))
        : href;
      if (onOpenFile && looksLikeFilePath(localPath)) {
        return (
          <button
            key={idx}
            type="button"
            className="zbInlineLink"
            title={`Open ${localPath} in right panel`}
            onClick={() => onOpenFile(localPath)}
          >
            {label}
          </button>
        );
      }
      if (/^https?:\/\//i.test(href)) {
        return (
          <a
            key={idx}
            href={href}
            target="_blank"
            rel="noopener noreferrer"
            className="zbInlineLink"
          >
            {label}
          </a>
        );
      }
      return (
        <span key={idx} className="zbInlineLink" style={{ textDecoration: "none", cursor: "default" }}>
          {label}
        </span>
      );
    }
    return part;
  });
}

export function renderProseBlock(
  text: string,
  onOpenFile?: (filePath: string) => void,
  onOpenCanvas?: (artifact: CanvasArtifact) => void,
  depth = 0,
): ReactNode[] {
  const lines = text.split(/\r?\n/);
  const nodes: ReactNode[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i++;
      continue;
    }
    const singleBracketMath = line.match(/^\s*\\\[(.+)\\\]\s*$/);
    if (singleBracketMath) {
      nodes.push(renderMathNode(singleBracketMath[1], true, `dm-${i}`));
      i++;
      continue;
    }
    const singleDollarMath = line.match(/^\s*\$\$(.+)\$\$\s*$/);
    if (singleDollarMath && !singleDollarMath[1].includes("$$")) {
      nodes.push(renderMathNode(singleDollarMath[1], true, `dm-${i}`));
      i++;
      continue;
    }
    const openBracketMath = line.match(/^\s*\\\[\s*(.*)$/);
    if (openBracketMath) {
      const start = i;
      const body: string[] = [];
      if (openBracketMath[1]) body.push(openBracketMath[1]);
      i++;
      while (i < lines.length) {
        const closeM = lines[i].match(/^(.*)\\\]\s*$/);
        if (closeM) {
          if (closeM[1]) body.push(closeM[1]);
          i++;
          break;
        }
        body.push(lines[i]);
        i++;
      }
      nodes.push(renderMathNode(body.join("\n"), true, `dm-${start}`));
      continue;
    }
    const openDollarMath = line.match(/^\s*\$\$\s*(.*)$/);
    if (openDollarMath) {
      const start = i;
      const body: string[] = [];
      if (openDollarMath[1]) body.push(openDollarMath[1]);
      i++;
      while (i < lines.length) {
        const closeM = lines[i].match(/^(.*)\$\$\s*$/);
        if (closeM) {
          if (closeM[1]) body.push(closeM[1]);
          i++;
          break;
        }
        body.push(lines[i]);
        i++;
      }
      nodes.push(renderMathNode(body.join("\n"), true, `dm-${start}`));
      continue;
    }
    if (/^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/.test(line)) {
      nodes.push(<hr key={`hr-${i}`} className="zbMdHr" />);
      i++;
      continue;
    }
    const headingMatch = line.match(/^\s*(#{1,4})\s+(.+)$/);
    if (headingMatch) {
      const level = headingMatch[1].length;
      const content = renderInlineSpans(headingMatch[2], onOpenFile, onOpenCanvas);
      if (level === 1) {
        nodes.push(<h1 key={`h-${i}`} className="zbMdHeading zbMdHeading--h1">{content}</h1>);
      } else if (level === 2) {
        nodes.push(<h2 key={`h-${i}`} className="zbMdHeading zbMdHeading--h2">{content}</h2>);
      } else if (level === 3) {
        nodes.push(<h3 key={`h-${i}`} className="zbMdHeading zbMdHeading--h3">{content}</h3>);
      } else {
        nodes.push(<h4 key={`h-${i}`} className="zbMdHeading zbMdHeading--h4">{content}</h4>);
      }
      i++;
      continue;
    }
    if (/^\s*[-*•]\s+(.+)$/.test(line)) {
      const items: string[] = [];
      const start = i;
      while (i < lines.length) {
        const m = lines[i].match(/^\s*[-*•]\s+(.+)$/);
        if (!m) break;
        items.push(m[1]);
        i++;
      }
      nodes.push(
        <ul key={`ul-${start}`} className="zbMdList">
          {items.map((it, idx) => (
            <li key={idx}>{renderInlineSpans(it, onOpenFile, onOpenCanvas)}</li>
          ))}
        </ul>,
      );
      continue;
    }
    const firstOl = line.match(/^\s*(\d+)\.\s+(.+)$/);
    if (firstOl) {
      const startNum = Number(firstOl[1]) || 1;
      const items: string[] = [];
      const start = i;
      while (i < lines.length) {
        const m = lines[i].match(/^\s*\d+\.\s+(.+)$/);
        if (!m) break;
        items.push(m[1]);
        i++;
      }
      nodes.push(
        <ol key={`ol-${start}`} start={startNum} className="zbMdList zbMdList--ol">
          {items.map((it, idx) => (
            <li key={idx}>{renderInlineSpans(it, onOpenFile, onOpenCanvas)}</li>
          ))}
        </ol>,
      );
      continue;
    }
    if (/^\s*>\s?(.*)$/.test(line)) {
      const quoteLines: string[] = [];
      const start = i;
      while (i < lines.length) {
        const m = lines[i].match(/^\s*>\s?(.*)$/);
        if (!m) break;
        quoteLines.push(m[1]);
        i++;
      }
      nodes.push(
        <blockquote key={`q-${start}`} className="zbMdQuote">
          {depth < 4
            ? renderProseBlock(quoteLines.join("\n"), onOpenFile, onOpenCanvas, depth + 1)
            : renderInlineSpans(quoteLines.join("\n"), onOpenFile, onOpenCanvas)}
        </blockquote>,
      );
      continue;
    }

    const paraLines: string[] = [];
    const start = i;
    while (
      i < lines.length &&
      lines[i].trim() !== "" &&
      !/^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/.test(lines[i]) &&
      !/^\s*(#{1,4})\s+/.test(lines[i]) &&
      !/^\s*[-*•]\s+/.test(lines[i]) &&
      !/^\s*\d+\.\s+/.test(lines[i]) &&
      !/^\s*>\s?/.test(lines[i]) &&
      !/^\s*(?:\\\[|\$\$)/.test(lines[i])
    ) {
      paraLines.push(lines[i]);
      i++;
    }
    const joined = paraLines.join("\n").trim();
    if (joined) {
      nodes.push(
        <p key={`p-${start}`} className="zbMsgProse">
          {renderInlineSpans(joined, onOpenFile, onOpenCanvas)}
        </p>,
      );
    }
  }
  return nodes;
}

function buildInlineOrkasPlayerHtml(rawJson: string): { readonly title: string; readonly html: string } {
  let spec: Record<string, unknown> = {};
  try {
    const parsed: unknown = JSON.parse(rawJson);
    spec =
      parsed && typeof parsed === "object" && !Array.isArray(parsed)
        ? (parsed as Record<string, unknown>)
        : { title: "Orkas Motion Scene" };
  } catch {
    spec = { title: "Orkas Motion Scene" };
  }
  const title = String(spec.title || "Orkas Motion Scene");
  const theme = spec.theme === "light" ? "light" : "dark";
  const durationSec = Math.max(2, Math.min(30, Number(spec.durationSec) || 8));
  const defaultScenes = [
    {
      label: "Orkas Scene",
      startSec: 0,
      endSec: durationSec,
      headline: title,
      subheadline: "Kinetic Motion · Orkas Motions",
      accent: "#22c5d4",
      motion: "orbit-rise",
      particles: 44,
    },
  ];
  const validScenes = Array.isArray(spec.scenes)
    ? spec.scenes
        .filter((s): s is Record<string, unknown> => Boolean(s && typeof s === "object" && !Array.isArray(s)))
        .map((s, idx, arr) => {
          const defStart = (idx * durationSec) / Math.max(1, arr.length);
          const defEnd = ((idx + 1) * durationSec) / Math.max(1, arr.length);
          const startNum = Number(s.startSec);
          const endNum = Number(s.endSec);
          return {
            ...s,
            startSec: Number.isFinite(startNum) ? startNum : defStart,
            endSec: Number.isFinite(endNum) && endNum > (Number.isFinite(startNum) ? startNum : defStart) ? endNum : defEnd,
          };
        })
    : [];
  const scenes = validScenes.length > 0 ? validScenes : defaultScenes;

  const safeSpec = JSON.stringify({ title, theme, durationSec, scenes })
    .replace(/</g, "\\u003c")
    .replace(/>/g, "\\u003e");

  const html = `<!doctype html><html><head><meta charset="utf-8"/><style>
*{box-sizing:border-box;margin:0;padding:0}
body{font-family:"Segoe UI",system-ui,sans-serif;background:${theme === "dark" ? "#0d1115" : "#f4f7f6"};color:${theme === "dark" ? "#eceff2" : "#122226"};display:flex;flex-direction:column;height:100vh;overflow:hidden;user-select:none}
.stage{flex:1;min-height:0}canvas{width:100%;height:100%;display:block}
.hud{display:flex;align-items:center;gap:8px;padding:6px 12px;background:${theme === "dark" ? "#15191f" : "#ffffff"};border-top:1px solid ${theme === "dark" ? "rgba(255,255,255,.09)" : "rgba(16,40,44,.1)"}}
button{border:1px solid ${theme === "dark" ? "rgba(255,255,255,.15)" : "rgba(16,40,44,.16)"};background:${theme === "dark" ? "#1e242c" : "#f2f6f5"};color:inherit;border-radius:7px;padding:3px 10px;font-size:11.5px;font-weight: 500;cursor:pointer}
input[type=range]{flex:1;accent-color:#22c5d4}
.time{font-size:11.5px;opacity:.75;min-width:66px;text-align:right}
</style></head><body><div class="stage"><canvas id="c"></canvas></div>
<div class="hud"><button id="p">Pause</button><button id="r">Replay</button><input id="s" type="range" min="0" max="1000" value="0"/><span id="t" class="time">0.0s</span></div>
<script>(function(){
const SPEC=${safeSpec};const c=document.getElementById("c"),ctx=c.getContext("2d"),pBtn=document.getElementById("p"),rBtn=document.getElementById("r"),sc=document.getElementById("s"),tl=document.getElementById("t");
const ease=(t)=>t>=1?1:1-Math.pow(2,-10*t);
let playing=true,el=0,last=performance.now();
const pts=Array.from({length:56},(_,i)=>({a:(i/56)*Math.PI*2,r:.16+((i*37)%100)/230,sz:2+(i%4),sp:.38+((i*17)%9)*.08,ph:i*.4}));
function resize(){const d=Math.min(devicePixelRatio||1,2),rc=c.getBoundingClientRect();c.width=Math.max(1,rc.width*d);c.height=Math.max(1,rc.height*d);ctx.setTransform(d,0,0,d,0,0);}
addEventListener("resize",resize);resize();
function getScene(t){for(let i=0;i<SPEC.scenes.length;i++){const s=SPEC.scenes[i],a=Number(s.startSec??i*SPEC.durationSec/SPEC.scenes.length),b=Number(s.endSec??(i+1)*SPEC.durationSec/SPEC.scenes.length);if(t>=a&&t<=b)return{s,lt:Math.max(0,Math.min(1,(t-a)/Math.max(.001,b-a)))};}return{s:SPEC.scenes[SPEC.scenes.length-1],lt:1};}
function draw(t){const w=c.getBoundingClientRect().width,h=c.getBoundingClientRect().height,dark=SPEC.theme==="dark",{s,lt}=getScene(t),acc=s.accent||"#22c5d4";
const g=ctx.createRadialGradient(w/2,h*.45,10,w/2,h/2,Math.max(w,h)*.7);g.addColorStop(0,dark?"#16242c":"#fff");g.addColorStop(1,dark?"#0b0e12":"#e9f1f0");ctx.fillStyle=g;ctx.fillRect(0,0,w,h);
const cx=w/2,cy=h*.48,en=ease(Math.min(1,lt*2.2)),al=Math.max(0,Math.min(1,en*(lt>.85?1-(lt-.85)/.15:1)));
ctx.save();ctx.globalAlpha=.24*al;ctx.strokeStyle=acc;for(let k=0;k<3;k++){const rad=Math.min(w,h)*(.22+k*.1);ctx.lineWidth=k?1:2;ctx.beginPath();ctx.ellipse(cx,cy,rad,rad*.7,t*.22*(k%2?-1:1),0,Math.PI*2);ctx.stroke();}ctx.restore();
ctx.save();for(const p of pts){const ang=p.a+t*p.sp,rx=Math.min(w,h)*p.r,px=cx+Math.cos(ang)*rx,py=cy+Math.sin(ang)*rx*.74;ctx.globalAlpha=(.25+.55*(.5+.5*Math.sin(t*2.4+p.ph)))*al;ctx.fillStyle=acc;ctx.beginPath();ctx.arc(px,py,p.sz,0,Math.PI*2);ctx.fill();}ctx.restore();
ctx.save();ctx.globalAlpha=al;ctx.textAlign="center";ctx.textBaseline="middle";const rise=(1-en)*20;
ctx.font="700 "+Math.max(18,Math.min(34,Math.floor(w/18)))+"px 'Segoe UI',system-ui,sans-serif";ctx.fillStyle=dark?"#f2f6f8":"#102226";ctx.fillText(String(s.headline||SPEC.title),cx,cy-10+rise);
if(s.subheadline){ctx.font="450 13.5px 'Segoe UI',system-ui,sans-serif";ctx.fillStyle=dark?"#9eb0b8":"#4a6168";ctx.fillText(String(s.subheadline),cx,cy+22+rise*1.3);}
ctx.restore();sc.value=String(Math.round((t/SPEC.durationSec)*1000));tl.textContent=t.toFixed(1)+"s";}
function loop(n){const dt=Math.min(.05,(n-last)/1000);last=n;if(playing){el+=dt;if(el>SPEC.durationSec)el=0;}draw(el);if(playing)raf=requestAnimationFrame(loop);else raf=0;}
let raf=0;
function kick(){if(!raf){last=performance.now();raf=requestAnimationFrame(loop);}}
pBtn.onclick=()=>{playing=!playing;pBtn.textContent=playing?"Pause":"Play";if(playing)kick();else if(raf){cancelAnimationFrame(raf);raf=0;}};
rBtn.onclick=()=>{el=0;playing=true;pBtn.textContent="Pause";kick();};
sc.oninput=()=>{el=(Number(sc.value)/1000)*SPEC.durationSec;draw(el);};
kick();})();</script></body></html>`;

  return { title, html };
}

function parseProseAndTables(chunk: string): ParsedBlock[] {
  const lines = chunk.split(/\r?\n/);
  const out: ParsedBlock[] = [];
  let proseBuf: string[] = [];

  function flushProse() {
    const joined = proseBuf.join("\n").trim();
    if (joined) out.push({ type: "prose", text: joined });
    proseBuf = [];
  }

  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    const next = lines[i + 1];
    if (
      line &&
      next &&
      line.includes("|") &&
      /^\s*\|?[\s:-]+\|[\s|:-]*$/.test(next)
    ) {
      flushProse();
      const splitRow = (r: string) =>
        r
          .trim()
          .replace(/^\|/, "")
          .replace(/\|$/, "")
          .split("|")
          .map((c) => c.trim());
      const headers = splitRow(line);
      const rows: string[][] = [];
      i += 2;
      while (i < lines.length && lines[i].includes("|") && lines[i].trim() !== "") {
        rows.push(splitRow(lines[i]));
        i++;
      }
      out.push({ type: "table", headers, rows });
      continue;
    }
    proseBuf.push(line);
    i++;
  }
  flushProse();
  return out;
}

export function parseMessageBlocks(raw: string): {
  readonly blocks: ParsedBlock[];
  readonly legacyBtw: LegacyBtwItem[];
} {
  const text = stripInternalMarkers(raw);
  const lines = text.split(/\r?\n/);
  const blocks: ParsedBlock[] = [];
  const legacyBtw: LegacyBtwItem[] = [];
  let proseBuf: string[] = [];

  function flushProse() {
    if (proseBuf.length === 0) return;
    const chunk = proseBuf.join("\n");
    proseBuf = [];
    if (chunk.trim()) {
      blocks.push(...parseProseAndTables(chunk));
    }
  }

  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    // CommonMark fenced code block opening: 0-3 spaces, 3+ backticks or tildes.
    // Backtick fences cannot contain backticks in their info string (prevents
    // inline spans like ```` ```widget ```` from opening a fake code block).
    const openMatch = /^ {0,3}(`{3,}|~{3,})([^\r\n]*)$/.exec(line);
    const openFence = openMatch ? openMatch[1] : "";
    const openChar = openFence[0] ?? "";
    const infoRaw = openMatch ? openMatch[2] : "";
    const validOpen =
      Boolean(openMatch) && (openChar === "~" || !infoRaw.includes("`"));

    if (validOpen) {
      const openLen = openFence.length;
      const closeRe = new RegExp(`^ {0,3}${openChar}{${openLen},}[ \\t]*$`);
      let closeIdx = -1;
      for (let j = i + 1; j < lines.length; j++) {
        if (closeRe.test(lines[j])) {
          closeIdx = j;
          break;
        }
      }
      if (closeIdx !== -1) {
        flushProse();
        const header = infoRaw.trim();
        const body = lines.slice(i + 1, closeIdx).join("\n");
        const [rawLang, ...titleParts] = header.split(":");
        const lang = (rawLang || "text").trim().toLowerCase();
        const title = titleParts.join(":").trim() || undefined;

        if (lang === "artifact") {
          try {
            const parsed = JSON.parse(body) as Partial<CanvasArtifact>;
            blocks.push({
              type: "artifact",
              artifact: {
                id: parsed.id || `art-${i}`,
                kind: (parsed.kind as CanvasArtifactKind) || "code",
                title: parsed.title || "Generated Artifact",
                subtitle: parsed.subtitle,
                language: parsed.language,
                content: parsed.content,
                filename: parsed.filename,
                filePath: parsed.filePath,
                sizeBytes: parsed.sizeBytes,
                url: parsed.url,
                downloadUrl: parsed.downloadUrl,
                preview: parsed.preview,
              },
            });
          } catch {
            blocks.push({ type: "code", language: "json", title: title || "artifact", code: body });
          }
        } else if (lang === "btw") {
          let question = "";
          let answer = body.trim();
          try {
            const parsed = JSON.parse(body) as {
              readonly question?: string;
              readonly q?: string;
              readonly answer?: string;
              readonly a?: string;
            };
            if (parsed && (parsed.question || parsed.q || parsed.answer || parsed.a)) {
              question = (parsed.question ?? parsed.q ?? "").trim();
              answer = (parsed.answer ?? parsed.a ?? "").trim();
            }
          } catch {
            const qa = /^\s*(?:Q|Question)\s*:\s*([\s\S]*?)\r?\n+\s*(?:A|Answer)\s*:\s*([\s\S]*)$/i.exec(body.trim());
            if (qa) {
              question = qa[1].trim();
              answer = qa[2].trim();
            }
          }
          legacyBtw.push({ question, answer });
        } else if (lang === "widget" || lang === "ui" || lang === "interactive") {
          blocks.push({ type: "widget", code: body });
        } else if (lang === "zeto-ui") {
          blocks.push({ type: "zeto-ui", rawJson: body });
        } else if (lang === "svg" && /<svg[\s>]/i.test(body)) {
          blocks.push({ type: "svg", title: title || "SVG Visual", code: body });
        } else if (lang === "canvas" || lang === "doc" || lang === "document" || lang === "story") {
          const looksLikeHtml =
            /<(?:!doctype|html|head|body|div|section|main|header|footer|canvas|svg|style|script|p|h[1-6]|ul|ol|table|form|button|img)\b/i.test(
              body,
            );
          if (looksLikeHtml) {
            blocks.push({ type: "html", title: title || "Canvas", code: body });
          } else {
            blocks.push({ type: "code", language: "markdown", title: title || "Canvas", code: body });
          }
        } else if (lang === "html") {
          blocks.push({ type: "html", title: title || "HTML Preview", code: body });
        } else if (lang === "orkas" || lang === "orkas-motion") {
          const built = buildInlineOrkasPlayerHtml(body);
          blocks.push({
            type: "orkas",
            title: title || built.title,
            rawJson: body,
            html: built.html,
          });
        } else {
          blocks.push({ type: "code", language: lang || "text", title, code: body });
        }

        i = closeIdx + 1;
        continue;
      }
    }

    proseBuf.push(line);
    i++;
  }

  flushProse();
  return { blocks, legacyBtw };
}
