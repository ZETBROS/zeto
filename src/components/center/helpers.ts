import type {
  ApiProviderItem,
  ChatItem,
  ModelCapabilityItem,
  PluginItem,
  ReasoningEffort,
} from "../../types";
import { api } from "../../lib/api";
import { stripInternalMarkers } from "../ChatContentRenderer";
import type { ModelOption, ReasoningCapInfo } from "./types";

export function isImageAttachment(val: string): boolean {
  return (
    val.startsWith("data:image/") ||
    /^\/api\/docs\/.*\.(png|jpe?g|webp|gif)$/i.test(val)
  );
}

export function attachmentImgSrc(val: string): string {
  return val.startsWith("/api/") ? api.uploads.resolveUrl(val) : val;
}

export function cleanTextForSpeech(raw: string): string {
  return stripInternalMarkers(raw)
    .replace(
      /^(?:\s*(?:\[\d{4}-\d{2}-\d{2}[ T]\d{2}:\d{2}(?::\d{2})?(?:\s+[A-Z]{2,5})?\]|\[\d{1,2}:\d{2}(?::\d{2})?(?:\s*[AP]M)?\]))+\s*/i,
      "",
    )
    .replace(/```btw\s*\r?\n[\s\S]*?```/gi, " ")
    .replace(/```[\s\S]*?```/g, " code block ")
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/\\text\{([^}]*)\}/g, "$1")
    .replace(/\$\$|\\\(|\\\)|\\\[|\\\]|\$/g, " ")
    .replace(/^#{1,6}\s+/gm, "")
    .replace(/^>\s?/gm, "")
    .replace(/^\s*[-*+]\s+/gm, "")
    .replace(/(\*\*|__|\*|_|~~)/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

export function splitCommandArgs(raw: string): string[] {
  const trimmed = raw.trim();
  if (!trimmed) return [];
  const matches = trimmed.match(/(?:[^\s"']+|"[^"]*"|'[^']*')+/g) ?? [];
  return matches.map((m) => m.replace(/^["']|["']$/g, ""));
}

export function parseKeyValueLines(raw: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const line of raw.split(/\r?\n/)) {
    const clean = line.trim();
    if (!clean || clean.startsWith("#")) continue;
    const eqIdx = clean.indexOf("=");
    const colonIdx = clean.indexOf(":");
    const sepIdx = eqIdx > 0 ? eqIdx : colonIdx;
    if (sepIdx > 0) {
      const k = clean.slice(0, sepIdx).trim();
      const v = clean.slice(sepIdx + 1).trim();
      if (k) out[k] = v;
    }
  }
  return out;
}

export function formatSecs(ms: number): string {
  return `${(Math.max(0, ms) / 1000).toFixed(1)}s`;
}

export function buildSampleArgsForSchema(schema?: Record<string, unknown>): string {
  if (!schema || typeof schema !== "object") return "{}";
  const props = schema.properties;
  if (!props || typeof props !== "object") return "{}";
  const sample: Record<string, unknown> = {};
  for (const [key, defRaw] of Object.entries(props as Record<string, unknown>)) {
    const def = defRaw && typeof defRaw === "object" ? (defRaw as Record<string, unknown>) : {};
    if (def.default !== undefined) {
      sample[key] = def.default;
    } else if (def.type === "number" || def.type === "integer") {
      sample[key] = 0;
    } else if (def.type === "boolean") {
      sample[key] = false;
    } else if (def.type === "array") {
      sample[key] = [];
    } else if (def.type === "object") {
      sample[key] = {};
    } else {
      sample[key] = "";
    }
  }
  return JSON.stringify(sample, null, 2);
}

export function buildModelOptions(
  apiProviders: readonly ApiProviderItem[],
  modelCapabilities: readonly ModelCapabilityItem[],
): ModelOption[] {
  const capById = new Map(modelCapabilities.map((m) => [m.id.toLowerCase(), m]));
  const seen = new Set<string>();
  const out: ModelOption[] = [];

  for (const cap of modelCapabilities) {
    if (cap.source === "zetbros-cloud" || cap.provider === "zetbros") {
      const id = String(cap.id || "").trim();
      if (!id || seen.has(id.toLowerCase())) continue;
      seen.add(id.toLowerCase());
      out.push({
        value: id,
        label: cap.label || id,
        hint: "ZetBros",
      });
    }
  }

  for (const prov of apiProviders) {
    const isConfigured = prov.status === "verified" || prov.status === "local";
    if (!isConfigured) continue;
    for (const rawId of prov.models) {
      const id = String(rawId || "").trim();
      if (!id || seen.has(id.toLowerCase())) continue;
      seen.add(id.toLowerCase());
      const cap = capById.get(id.toLowerCase());
      out.push({
        value: id,
        label: cap?.label || id,
        hint: "API",
      });
    }
  }

  return out;
}

export function getReasoningLevelsForModel(
  modelId: string | undefined,
  modelOptions: readonly ModelOption[],
  modelCapabilities: readonly ModelCapabilityItem[],
): ReasoningCapInfo {
  if (!modelId || modelOptions.length === 0) {
    return { levels: [] as readonly { readonly id: ReasoningEffort; readonly label: string }[], defaultReasoning: null };
  }
  const effectiveId = modelOptions.some((o) => o.value.toLowerCase() === modelId.toLowerCase())
    ? modelId
    : modelOptions[0]?.value;
  if (!effectiveId) {
    return { levels: [] as readonly { readonly id: ReasoningEffort; readonly label: string }[], defaultReasoning: null };
  }
  const matched = modelCapabilities.find(
    (m) => m.id.toLowerCase() === effectiveId.toLowerCase(),
  );
  if (matched) {
    return {
      levels: Array.isArray(matched.reasoningLevels) ? matched.reasoningLevels : [],
      defaultReasoning: matched.defaultReasoning ?? matched.reasoningLevels?.[0]?.id ?? null,
    };
  }
  return { levels: [] as readonly { readonly id: ReasoningEffort; readonly label: string }[], defaultReasoning: null };
}

export function buildBranchOptions(
  availableBranches: readonly string[],
  activeBranch?: string,
): { readonly value: string; readonly label: string }[] {
  const base =
    availableBranches.length > 0 ? availableBranches : [activeBranch || "main", "main"];
  const unique = Array.from(new Set(base.filter(Boolean)));
  if (activeBranch && !unique.includes(activeBranch)) {
    unique.unshift(activeBranch);
  }
  return unique.map((b) => ({ value: b, label: b }));
}

export function filterVisiblePlugins(plugins: readonly PluginItem[]): PluginItem[] {
  return plugins.filter(
    (plg) =>
      !plg.builtIn &&
      (plg.kind ?? "").toLowerCase() !== "mcp" &&
      plg.kind !== "Built-in Core" &&
      plg.kind !== "Local Tool" &&
      !["plg-ps", "plg-browser", "plg-fs", "plg-desktop"].includes(plg.id),
  );
}

export async function pickFolderFromSystem(
  onPicked: (folderPath: string) => void,
  onFallbackInput: () => void,
): Promise<void> {
  const desktopBridge = (
    window as unknown as {
      zetoDesktop?: { readonly pickFolder?: (defaultPath?: string) => Promise<string | null> };
    }
  ).zetoDesktop;
  if (typeof desktopBridge?.pickFolder === "function") {
    try {
      const picked = await desktopBridge.pickFolder();
      if (picked) {
        onPicked(picked);
      }
      return;
    } catch {
      // fall through to browser picker
    }
  }
  const picker = (
    window as unknown as {
      showDirectoryPicker?: () => Promise<{ readonly name: string }>;
    }
  ).showDirectoryPicker;
  if (typeof picker === "function") {
    try {
      const handle = await picker();
      if (handle?.name) {
        onPicked(handle.name);
        return;
      }
    } catch (err) {
      if ((err as { name?: string })?.name === "AbortError") return;
    }
  }
  onFallbackInput();
}

export function computeContextMeterStats(activeChat: ChatItem): {
  readonly limit: number;
  readonly used: number;
  readonly pct: number;
  readonly tone: "ok" | "warn" | "err";
  readonly label: string;
} {
  const limit = Math.max(16_000, activeChat.compactSizeTokens ?? 450_000);
  const buf = Math.min(64_000, Math.max(4_000, Math.round((limit * 0.08) / 1000) * 1000));
  const trigger = Math.max(8_000, limit - buf);
  let startIdx = 0;
  for (let i = activeChat.messages.length - 1; i >= 0; i--) {
    const k = activeChat.messages[i]?.kind;
    if (k === "context_cleared") {
      startIdx = i + 1;
      break;
    }
    if (k === "context_compacted") {
      startIdx = i;
      break;
    }
  }
  let chars = 0;
  for (let i = startIdx; i < activeChat.messages.length; i++) {
    const m = activeChat.messages[i];
    if (!m || m.ephemeral) continue;
    chars += (m.text?.length ?? 0) + 32;
  }
  const used = Math.max(0, Math.round(chars / 4));
  const pct = Math.min(100, Math.round((used / limit) * 100));
  const tone = pct >= 90 ? "err" : pct >= 75 ? "warn" : "ok";
  const fmt = (n: number) =>
    n >= 1_000_000
      ? `${(n / 1_000_000).toFixed(n % 1_000_000 === 0 ? 0 : 1)}M`
      : `${Math.round(n / 1000)}k`;
  const label = `Context: ~${fmt(used)} / ${fmt(limit)} tokens (${pct}%) · Auto-compact at ${fmt(trigger)}`;
  return { limit, used, pct, tone, label };
}
