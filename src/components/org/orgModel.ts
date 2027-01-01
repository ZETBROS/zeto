import type { ModelCapabilityItem, PermissionLevel } from "../../types";

export type OrgTier =
  | "executive"
  | "manager"
  | "specialist"
  | "worker"
  | "reviewer";

export interface OrgNode {
  readonly id: string;
  readonly parentId: string | null;
  readonly employeeName?: string;
  readonly title: string;
  readonly role: string;
  readonly tier: OrgTier;
  readonly modelId: string;
  readonly reasoning: string;
  readonly responsibilities: string;
  readonly permissionLevel: PermissionLevel;
  readonly pluginMcpIds?: readonly string[];
}

export const ORG_MAX_NODES = 200;
export const ORG_MAX_DEPTH = 8;

export const TIER_ORDER: readonly OrgTier[] = [
  "executive",
  "manager",
  "specialist",
  "worker",
  "reviewer",
];

export const TIER_LABELS: Readonly<Record<OrgTier, string>> = {
  executive: "Executive",
  manager: "Manager",
  specialist: "Specialist",
  worker: "Worker",
  reviewer: "Reviewer",
};

export function clampOrgPermission(raw: string | undefined): "sandbox" | "standard" {
  return raw === "sandbox" ? "sandbox" : "standard";
}

export const TIER_DEFAULT_RESPONSIBILITIES: Readonly<Record<OrgTier, string>> = {
  executive:
    "Continuously check Law/Legal, Competitors, Marketing, Progress, Revenue, and Profit. Review manager requests to scale or swap employees by cost/performance, and ask You for approval before recruiting, firing, changing employees, payments, rules changes, promos, or marketing actions.",
  manager:
    "Plan and coordinate workstreams for direct reports, enforce milestones and SOP quality, monitor employee output vs. token spend, and request recruiting, firing, or swapping workers through CEO approval.",
  specialist:
    "Apply deep domain expertise to research, risk assessment, architecture, and policy guidance; document clear recommendations and escalate cross-team decisions to your manager.",
  worker:
    "Execute assigned tasks accurately and efficiently, follow checklists and workspace conventions, report blockers promptly, and hand completed deliverables to your manager or reviewer.",
  reviewer:
    "Independently verify deliverables for correctness, edge cases, security, policy compliance, and acceptance criteria; report concrete findings and sign off only when checks pass.",
};

export const TIER_REASONING_PREFS: Readonly<Record<OrgTier, readonly string[]>> = {
  executive: ["xhigh", "max", "high"],
  reviewer: ["high", "xhigh"],
  manager: ["high", "medium"],
  specialist: ["high", "medium"],
  worker: ["medium", "low"],
};

export const PERMISSION_LEVEL_OPTIONS: readonly {
  readonly value: PermissionLevel;
  readonly label: string;
  readonly description: string;
}[] = [
  {
    value: "sandbox",
    label: "Sandbox",
    description: "Read-only and workspace-isolated execution.",
  },
  {
    value: "standard",
    label: "Standard",
    description: "Balanced operator approvals for routine tasks.",
  },
];

export const CEO_OVERSIGHT_PILLARS: readonly string[] = [
  "Law / Legal",
  "Competitors",
  "Marketing",
  "Progress",
  "Revenue",
  "Profit",
];

export const ORG_APPROVAL_RULES: readonly {
  readonly key: string;
  readonly label: string;
}[] = [
  { key: "agent_addition", label: "Recruit Employee" },
  { key: "agent_deletion", label: "Fire Employee" },
  { key: "agent_change", label: "Change Employee" },
  { key: "payment", label: "Payment" },
  { key: "rules_change", label: "Rules Change" },
  { key: "promo", label: "Promo" },
  { key: "marketing", label: "Marketing" },
];

const DEFAULT_TEMPLATE: readonly OrgNode[] = [
  {
    id: "ceo",
    parentId: null,
    title: "CEO",
    role: "Chief Executive Officer",
    tier: "executive",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Continuously check Law/Legal, Competitors, Marketing, Progress, Revenue, and Profit. Review manager requests to scale or swap employees by cost/performance, and ask You for approval before recruiting, firing, changing employees, payments, rules changes, promos, or marketing actions.",
    permissionLevel: "standard",
  },
  {
    id: "legal-counsel",
    parentId: "ceo",
    title: "Legal Counsel",
    role: "Policy & Risk Specialist",
    tier: "specialist",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Review contracts, licensing, regulatory exposure, privacy obligations, and policy alignment.",
    permissionLevel: "sandbox",
  },
  {
    id: "marketing-manager",
    parentId: "ceo",
    title: "Marketing Manager",
    role: "Growth, Competitors & Campaigns",
    tier: "manager",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Track competitors, plan marketing and promo campaigns (requiring CEO and operator approval before launch/spend), and request worker additions or model swaps based on ROI.",
    permissionLevel: "standard",
  },
  {
    id: "finance-manager",
    parentId: "ceo",
    title: "Finance Manager",
    role: "Financial Planning & Controls",
    tier: "manager",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Own budgets, revenue, profit margins, employee cost spend audits, and escalate payment or worker-scaling requests through CEO approval.",
    permissionLevel: "standard",
  },
  {
    id: "accountant",
    parentId: "finance-manager",
    title: "Accountant",
    role: "Bookkeeping & Reconciliation",
    tier: "worker",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Reconcile ledgers, categorize invoices and expenses, and prepare periodic financial statements.",
    permissionLevel: "sandbox",
  },
  {
    id: "branch-manager",
    parentId: "ceo",
    title: "Branch Manager",
    role: "Operations Delivery Lead",
    tier: "manager",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Coordinate day-to-day execution, task queues, SOP adherence, and request recruiting, firing, or swapping workers under CEO permission based on output and spend.",
    permissionLevel: "standard",
  },
  {
    id: "ops-worker-1",
    parentId: "branch-manager",
    title: "Operations Worker 1",
    role: "Execution & Fulfillment",
    tier: "worker",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Handle scheduled routines, intake triage, data updates, and operational checklists.",
    permissionLevel: "standard",
  },
  {
    id: "ops-worker-2",
    parentId: "branch-manager",
    title: "Operations Worker 2",
    role: "Support & Logistics",
    tier: "worker",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Manage follow-ups, communications drafts, tracking updates, and exception escalations.",
    permissionLevel: "standard",
  },
  {
    id: "engineering-manager",
    parentId: "ceo",
    title: "Engineering Manager",
    role: "Technical Architecture & Delivery",
    tier: "manager",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Plan architecture, coordinate coders, audit worker quality vs. token spend, and request recruiting, firing, or swapping workers under CEO permission.",
    permissionLevel: "standard",
  },
  {
    id: "frontend-coder",
    parentId: "engineering-manager",
    title: "Frontend Coder",
    role: "UI & Client Engineering",
    tier: "worker",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Implement accessible, responsive interfaces, state management, styling, and client-side checks.",
    permissionLevel: "standard",
  },
  {
    id: "backend-coder",
    parentId: "engineering-manager",
    title: "Backend Coder",
    role: "API & Systems Engineering",
    tier: "worker",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Implement API routes, storage schemas, integrations, validation logic, and unit tests.",
    permissionLevel: "standard",
  },
  {
    id: "review-lead",
    parentId: "ceo",
    title: "Review Lead",
    role: "Quality & Release Gatekeeper",
    tier: "reviewer",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Coordinate independent verification, track findings to closure, and sign off on deliverables.",
    permissionLevel: "sandbox",
  },
  {
    id: "code-reviewer",
    parentId: "review-lead",
    title: "Code Reviewer",
    role: "Security & Correctness Review",
    tier: "reviewer",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Audit diffs for correctness, edge cases, maintainability, test coverage, and security regressions.",
    permissionLevel: "sandbox",
  },
  {
    id: "compliance-reviewer",
    parentId: "review-lead",
    title: "Compliance Reviewer",
    role: "Policy & Standards Audit",
    tier: "reviewer",
    modelId: "",
    reasoning: "",
    responsibilities:
      "Verify outputs satisfy legal constraints, internal guidelines, privacy rules, and acceptance criteria.",
    permissionLevel: "sandbox",
  },
];

export function createDefaultOrgTemplate(): OrgNode[] {
  return DEFAULT_TEMPLATE.map((node) => ({
    ...node,
    employeeName: node.employeeName ?? "",
  }));
}

function countReasoningCapabilities(model: ModelCapabilityItem): {
  readonly count: number;
  readonly hasTopEffort: boolean;
  readonly hasBalancedEffort: boolean;
  readonly hasLightEffort: boolean;
} {
  const levels = (model.reasoningLevels ?? []).map((lvl) => lvl.id.toLowerCase());
  return {
    count: levels.length,
    hasTopEffort: levels.some((id) => id === "xhigh" || id === "max" || id === "high"),
    hasBalancedEffort: levels.some((id) => id === "high" || id === "medium"),
    hasLightEffort: levels.some((id) => id === "low" || id === "minimal" || id === "off"),
  };
}

export function scoreModelForTier(
  tier: OrgTier,
  model: ModelCapabilityItem,
): number {
  const { count, hasTopEffort, hasBalancedEffort, hasLightEffort } =
    countReasoningCapabilities(model);
  const apiBonus = model.source === "provider-api" ? 5 : 0;
  if (tier === "executive" || tier === "reviewer") {
    return (hasTopEffort ? 60 : 20) + Math.min(count, 6) * 5 + apiBonus;
  }
  if (tier === "manager" || tier === "specialist") {
    return (hasBalancedEffort ? 55 : 25) + Math.min(count, 5) * 4 + apiBonus;
  }
  return (hasLightEffort ? 60 : 30) + apiBonus;
}

export function recommendModels(
  tier: OrgTier,
  modelCapabilities: readonly ModelCapabilityItem[],
): ModelCapabilityItem[] {
  return modelCapabilities
    .map((model, index) => ({
      model,
      score: scoreModelForTier(tier, model),
      index,
    }))
    .sort((a, b) => {
      if (b.score !== a.score) return b.score - a.score;
      return a.index - b.index;
    })
    .map((entry) => entry.model);
}

export function pickBestReasoning(
  tier: OrgTier,
  model: ModelCapabilityItem,
): string {
  const levels = model.reasoningLevels ?? [];
  const prefs = TIER_REASONING_PREFS[tier];
  for (const pref of prefs) {
    const found = levels.find((lvl) => lvl.id.toLowerCase() === pref);
    if (found) return found.id;
  }
  if (model.defaultReasoning) {
    return model.defaultReasoning;
  }
  return levels[0]?.id ?? "";
}

export function findRootNode(nodes: readonly OrgNode[]): OrgNode | undefined {
  return nodes.find((n) => n.parentId === null);
}

export function getNodeDepth(
  nodes: readonly OrgNode[],
  nodeId: string,
): number {
  const byId = new Map<string, OrgNode>();
  for (const n of nodes) byId.set(n.id, n);
  let depth = 0;
  let cur = byId.get(nodeId);
  const seen = new Set<string>();
  while (cur && cur.parentId !== null) {
    if (seen.has(cur.id)) break;
    seen.add(cur.id);
    depth += 1;
    cur = byId.get(cur.parentId);
  }
  return depth;
}

export function collectSubtreeIds(
  nodes: readonly OrgNode[],
  rootId: string,
): Set<string> {
  const childrenByParent = new Map<string, string[]>();
  for (const node of nodes) {
    if (node.parentId !== null) {
      const list = childrenByParent.get(node.parentId) ?? [];
      list.push(node.id);
      childrenByParent.set(node.parentId, list);
    }
  }
  const result = new Set<string>();
  const stack = [rootId];
  while (stack.length > 0) {
    const id = stack.pop();
    if (!id || result.has(id)) continue;
    result.add(id);
    const children = childrenByParent.get(id);
    if (children) {
      for (const childId of children) {
        stack.push(childId);
      }
    }
  }
  return result;
}

export function makeNodeId(existing: readonly OrgNode[]): string {
  const used = new Set(existing.map((n) => n.id));
  const rand =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID().replace(/-/g, "").slice(0, 8)
      : Math.random().toString(36).slice(2, 10);
  let candidate = `node-${rand}`;
  let idx = 1;
  while (used.has(candidate)) {
    candidate = `node-${rand}-${idx}`;
    idx += 1;
  }
  return candidate;
}

export function defaultTierForChild(parentTier: OrgTier): OrgTier {
  if (parentTier === "executive") return "manager";
  if (parentTier === "reviewer") return "reviewer";
  return "worker";
}

export function getDefaultResponsibilitiesForTier(tier: OrgTier): string {
  return TIER_DEFAULT_RESPONSIBILITIES[tier];
}

export function isDefaultResponsibility(text: string): boolean {
  const trimmed = text.trim();
  if (!trimmed) return true;
  if (Object.values(TIER_DEFAULT_RESPONSIBILITIES).some((d) => d.trim() === trimmed)) {
    return true;
  }
  return DEFAULT_TEMPLATE.some((n) => n.responsibilities.trim() === trimmed);
}

export function formatModelLabel(
  modelId: string,
  modelCapabilities: readonly ModelCapabilityItem[],
): string {
  if (!modelId) return "Unassigned";
  const found = modelCapabilities.find((m) => m.id === modelId);
  return found ? found.label : modelId;
}

/**
 * Top-down BFS enforcement matching the Rust backend:
 * - Root (CEO) always holds all org-included Plugins / MCP items.
 * - Every descendant may only hold items granted to its direct parent.
 */
export function enforcePluginMcpHierarchy(
  nodes: readonly OrgNode[],
  includedIds: readonly string[],
): OrgNode[] {
  const includedSet = new Set(includedIds);
  const byId = new Map<string, OrgNode>();
  const children = new Map<string, string[]>();
  const roots: string[] = [];

  for (const n of nodes) {
    byId.set(n.id, n);
    if (n.parentId === null) {
      roots.push(n.id);
    } else {
      const list = children.get(n.parentId) ?? [];
      list.push(n.id);
      children.set(n.parentId, list);
    }
  }

  const effective = new Map<string, string[]>();
  const queue = [...roots];
  for (const r of roots) {
    effective.set(r, [...includedIds]);
  }
  while (queue.length > 0) {
    const pid = queue.shift()!;
    const parentSet = new Set(effective.get(pid) ?? []);
    for (const cid of children.get(pid) ?? []) {
      const child = byId.get(cid);
      if (!child) continue;
      const seen = new Set<string>();
      const filtered = (child.pluginMcpIds ?? []).filter((id) => {
        if (!includedSet.has(id) || !parentSet.has(id) || seen.has(id)) return false;
        seen.add(id);
        return true;
      });
      effective.set(cid, filtered);
      queue.push(cid);
    }
  }

  return nodes.map((n) => ({
    ...n,
    pluginMcpIds: effective.get(n.id) ?? [],
  }));
}

export function getParentAllowedPluginMcp(
  nodes: readonly OrgNode[],
  nodeId: string,
  includedIds: readonly string[],
): string[] {
  const node = nodes.find((n) => n.id === nodeId);
  if (!node) return [];
  if (node.parentId === null) return [...includedIds];
  const enforced = enforcePluginMcpHierarchy(nodes, includedIds);
  const parent = enforced.find((n) => n.id === node.parentId);
  return [...(parent?.pluginMcpIds ?? [])];
}

export function updateNodePluginMcpWithCascade(
  nodes: readonly OrgNode[],
  nodeId: string,
  nextIds: readonly string[],
  includedIds: readonly string[],
): OrgNode[] {
  const updated = nodes.map((n) =>
    n.id === nodeId ? { ...n, pluginMcpIds: [...nextIds] } : n,
  );
  return enforcePluginMcpHierarchy(updated, includedIds);
}
