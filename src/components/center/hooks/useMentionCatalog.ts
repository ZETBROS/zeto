import { useEffect, useMemo, useState } from "react";
import { apiFetch } from "../../../lib/api/apiClient";
import type { McpServerItem, PluginItem } from "../../../types";
import type { MentionEntry } from "../MentionMenu";

interface SkillSummary {
  readonly id?: string;
  readonly name?: string;
  readonly slug?: string;
  readonly description?: string;
}

function toSlug(raw: string): string {
  return raw
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9._-]+/g, "-")
    .replace(/^-+|-+$/g, "");
}

export function useMentionCatalog({
  backendOnline,
  plugins,
  mcpServers,
}: {
  readonly backendOnline: boolean;
  readonly plugins: readonly PluginItem[];
  readonly mcpServers: readonly McpServerItem[];
}): readonly MentionEntry[] {
  const [skills, setSkills] = useState<readonly SkillSummary[]>([]);

  useEffect(() => {
    if (!backendOnline) return;
    let active = true;
    apiFetch<{ readonly ok: boolean; readonly skills?: readonly SkillSummary[] }>("/api/skills")
      .then((res) => {
        if (active && res?.ok && Array.isArray(res.skills)) {
          setSkills(res.skills);
        }
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [backendOnline]);

  return useMemo(() => {
    const out: MentionEntry[] = [];
    const seen = new Set<string>();

    for (const s of skills) {
      const label = (s.name || s.slug || s.id || "").trim();
      const slug = toSlug(s.slug || s.id || label);
      if (!slug || seen.has(`skill:${slug}`)) continue;
      seen.add(`skill:${slug}`);
      out.push({
        kind: "skill",
        id: s.id || slug,
        slug,
        label: label || slug,
        description: s.description?.trim(),
      });
    }

    for (const p of plugins) {
      const label = (p.name || p.id || "").trim();
      const slug = toSlug(label || p.id);
      if (!slug || seen.has(`plugin:${p.id}`)) continue;
      seen.add(`plugin:${p.id}`);
      out.push({
        kind: "plugin",
        id: p.id,
        slug,
        label: label || slug,
        description: p.description?.trim(),
      });
    }

    for (const m of mcpServers) {
      const label = (m.name || m.id || "").trim();
      const slug = toSlug(label || m.id);
      if (!slug || seen.has(`mcp:${m.id}`)) continue;
      seen.add(`mcp:${m.id}`);
      out.push({
        kind: "mcp",
        id: m.id,
        slug,
        label: label || slug,
        description:
          m.status === "connected"
            ? `${m.tools?.length ?? 0} tool(s) · connected`
            : m.enabled === false
              ? "disabled"
              : m.status || "MCP server",
      });
    }

    return out;
  }, [skills, plugins, mcpServers]);
}
