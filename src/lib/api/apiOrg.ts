import { apiFetch } from "./apiClient";
import type { OrgNode, OrgTier } from "../../components/org/orgModel";

export type OrgApprovalCategory =
  | "agent_addition"
  | "agent_deletion"
  | "agent_change"
  | "payment"
  | "rules_change"
  | "promo"
  | "marketing";

export interface OrgProposalItem {
  readonly id: string;
  readonly category: OrgApprovalCategory;
  readonly title: string;
  readonly requestedBy: string;
  readonly proposedBy: string;
  readonly rationale: string;
  readonly estimatedCost: string;
  readonly payload: Readonly<Record<string, unknown>>;
  readonly status: "pending" | "approved" | "rejected";
  readonly decisionNote: string;
  readonly chatId: string;
  readonly createdAt: string;
  readonly decidedAt: string | null;
}

export interface OrgWorkingAgentItem {
  readonly id: string;
  readonly chatId: string;
  readonly parentChatId: string | null;
  readonly name: string;
  readonly employeeName?: string;
  readonly emoji: string;
  readonly modelId: string;
  readonly reasoningEffort: string;
  readonly kind: "ceo" | "agent" | "subagent" | "chat" | "assistant" | "background";
  readonly isCeo?: boolean;
  readonly canDirectChat?: boolean;
  readonly workingOn: string;
  readonly currentStep: string;
  readonly totalTokens: number;
  readonly estimatedCostUsd: number;
}

export type OrgRunningItem = OrgWorkingAgentItem;

export interface OrgConversationItem {
  readonly id: string;
  readonly title: string;
  readonly isOrgChat: boolean;
  readonly isAgentChat: boolean;
  readonly isCeo?: boolean;
  readonly canDirectChat?: boolean;
  readonly agentName: string;
  readonly employeeName?: string;
  readonly agentEmoji: string;
  readonly modelId: string;
  readonly reasoningEffort: string;
  readonly status: "running" | "idle";
  readonly messageCount: number;
  readonly lastMessagePreview: string;
  readonly lastAuthor: string;
  readonly lastUsedAt: string;
  readonly thinkingTokens: number;
  readonly answerTokens: number;
  readonly totalTokens: number;
  readonly estimatedCostUsd: number;
  readonly subAgentCount: number;
  readonly activeWork: string;
}

export type OrgActivityItem = OrgConversationItem;

export interface OrgEmployeeItem {
  readonly id: string;
  readonly parentId: string | null;
  readonly employeeName: string;
  readonly title: string;
  readonly role: string;
  readonly tier: OrgTier;
  readonly reportsTo: string;
  readonly modelId: string;
  readonly reasoning: string;
  readonly permissionLevel: string;
  readonly isCeo: boolean;
  readonly canDirectChat: boolean;
  readonly status: "running" | "idle";
  readonly activeTask: string;
  readonly weeklyTokens: number;
  readonly monthlyTokens: number;
  readonly totalTokens: number;
  readonly weeklyApiCostUsd: number;
  readonly monthlyApiCostUsd: number;
  readonly weeklyManualCostUsd: number;
  readonly monthlyManualCostUsd: number;
  readonly weeklyCostUsd: number;
  readonly monthlyCostUsd: number;
  readonly totalCostUsd: number;
  readonly messageCount: number;
}

export interface OrgAgentSpendItem {
  readonly chatId: string;
  readonly name: string;
  readonly title: string;
  readonly modelId: string;
  readonly reasoningEffort: string;
  readonly status: "running" | "idle";
  readonly thinkingTokens: number;
  readonly answerTokens: number;
  readonly totalTokens: number;
  readonly estimatedCostUsd: number;
  readonly messageCount: number;
  readonly canDirectChat?: boolean;
}

export interface OrgFinanceEntry {
  readonly id: string;
  readonly kind: "revenue" | "spend";
  readonly category: string;
  readonly amountUsd: number;
  readonly description: string;
  readonly employeeId: string | null;
  readonly date: string;
  readonly recordedBy: string;
  readonly createdAt: string;
}

export interface OrgFinanceCategoryTotal {
  readonly category: string;
  readonly amountUsd: number;
}

export interface OrgFinanceBucket {
  readonly label: string;
  readonly startDate?: string;
  readonly endDate?: string;
  readonly month?: string;
  readonly revenue: number;
  readonly spend: number;
  readonly profitLoss: number;
}

export interface OrgFinancePeriod {
  readonly revenue: number;
  readonly manualSpend: number;
  readonly apiSpend: number;
  readonly totalSpend: number;
  readonly profitLoss: number;
  readonly categories: readonly OrgFinanceCategoryTotal[];
  readonly buckets?: readonly OrgFinanceBucket[];
}

export interface OrgFinanceSummary {
  readonly entries: readonly OrgFinanceEntry[];
  readonly categories: readonly string[];
  readonly weekly: OrgFinancePeriod;
  readonly monthly: OrgFinancePeriod;
  readonly totals: OrgFinancePeriod;
}

export interface OrgGovernanceRules {
  readonly ceoPillars: readonly string[];
  readonly approvalCategories: readonly OrgApprovalCategory[];
  readonly managerAutonomy: string;
  readonly updatedAt?: string;
}

export interface GetOrgResponse {
  readonly ok: boolean;
  readonly nodes: readonly OrgNode[] | null;
}

export interface SaveOrgResponse {
  readonly ok: boolean;
  readonly nodes: readonly OrgNode[];
}

export interface BriefCeoResponse {
  readonly ok: boolean;
  readonly chatId: string;
}

export interface OrgWgoResponse {
  readonly ok: boolean;
  readonly workingAgents: readonly OrgWorkingAgentItem[];
  readonly running: readonly OrgRunningItem[];
  readonly activities: readonly OrgActivityItem[];
  readonly conversations: readonly OrgConversationItem[];
  readonly employees: readonly OrgEmployeeItem[];
  readonly agentSpend: readonly OrgAgentSpendItem[];
  readonly finance: OrgFinanceSummary;
  readonly proposals: readonly OrgProposalItem[];
  readonly rules: OrgGovernanceRules;
  readonly nodes: readonly OrgNode[] | null;
}

export interface DecideOrgProposalResponse {
  readonly ok: boolean;
  readonly proposal: OrgProposalItem;
  readonly nodes: readonly OrgNode[] | null;
}

export interface OrgFinanceInput {
  readonly kind: "revenue" | "spend";
  readonly category: string;
  readonly amountUsd: number;
  readonly description?: string;
  readonly employeeId?: string | null;
  readonly date?: string;
  readonly recordedBy?: string;
}

export interface OrgFinanceResponse extends OrgFinanceSummary {
  readonly ok: boolean;
}

export interface AddOrgFinanceEntryResponse {
  readonly ok: boolean;
  readonly entry: OrgFinanceEntry;
  readonly categories: readonly string[];
}

export interface DeleteOrgFinanceEntryResponse {
  readonly ok: boolean;
  readonly deletedId: string;
}

export interface AddOrgFinanceCategoryResponse {
  readonly ok: boolean;
  readonly categories: readonly string[];
}

export interface OrgAvailablePluginMcpItem {
  readonly id: string;
  readonly name: string;
  readonly itemKind: "mcp" | "plugin";
  readonly kind: string;
  readonly description?: string;
  readonly enabled: boolean;
  readonly status: string;
}

export interface OrgPluginsMcpResponse {
  readonly ok: boolean;
  readonly includedIds: readonly string[];
  readonly availableItems: readonly OrgAvailablePluginMcpItem[];
  readonly nodes?: readonly OrgNode[] | null;
}

export interface OrgSettings {
  readonly defaultPermissionLevel: "sandbox" | "standard";
  readonly defaultWorkspaceName: string;
  readonly defaultWorkspacePath: string;
  readonly compactSizeTokens: number;
  readonly autoApproveRecruit: boolean;
  readonly autoApproveFire: boolean;
  readonly allowSubAgents: boolean;
  readonly maxSubAgents: number;
  readonly defaultCharacter:
    | "balanced"
    | "concise"
    | "detailed"
    | "direct"
    | "analytical"
    | "creative"
    | "mentor";
  readonly defaultSystemPrompt: string;
  readonly defaultMemoryProfile: boolean;
  readonly defaultMemoryPreference: boolean;
}

export interface OrgCeoChatResponse {
  readonly ok: boolean;
  readonly chatId: string | null;
  readonly chat: import("../../types").ChatItem | null;
}

export interface OrgSettingsResponse {
  readonly ok: boolean;
  readonly settings: OrgSettings;
}

export function getOrg(): Promise<GetOrgResponse> {
  return apiFetch<GetOrgResponse>("/api/org");
}

export function saveOrg(nodes: readonly OrgNode[]): Promise<SaveOrgResponse> {
  return apiFetch<SaveOrgResponse>("/api/org", {
    method: "PUT",
    body: { nodes },
  });
}

export function getOrgCeoChat(): Promise<OrgCeoChatResponse> {
  return apiFetch<OrgCeoChatResponse>("/api/org/ceo-chat");
}

export function briefCeo(task: string): Promise<BriefCeoResponse> {
  return apiFetch<BriefCeoResponse>("/api/org/brief", {
    method: "POST",
    body: { task },
  });
}

export function getOrgWgo(): Promise<OrgWgoResponse> {
  return apiFetch<OrgWgoResponse>("/api/org/wgo");
}

export function decideOrgProposal(
  proposalId: string,
  decision: "approve" | "reject",
  note?: string,
): Promise<DecideOrgProposalResponse> {
  return apiFetch<DecideOrgProposalResponse>(
    `/api/org/proposals/${encodeURIComponent(proposalId)}/decide`,
    {
      method: "POST",
      body: { decision, note: note ?? "" },
    },
  );
}

export function getOrgFinance(): Promise<OrgFinanceResponse> {
  return apiFetch<OrgFinanceResponse>("/api/org/finance");
}

export function addOrgFinanceEntry(
  input: OrgFinanceInput,
): Promise<AddOrgFinanceEntryResponse> {
  return apiFetch<AddOrgFinanceEntryResponse>("/api/org/finance", {
    method: "POST",
    body: input,
  });
}

export function deleteOrgFinanceEntry(
  id: string,
): Promise<DeleteOrgFinanceEntryResponse> {
  return apiFetch<DeleteOrgFinanceEntryResponse>(
    `/api/org/finance/${encodeURIComponent(id)}`,
    { method: "DELETE" },
  );
}

export function addOrgFinanceCategory(
  category: string,
): Promise<AddOrgFinanceCategoryResponse> {
  return apiFetch<AddOrgFinanceCategoryResponse>("/api/org/finance/categories", {
    method: "POST",
    body: { category },
  });
}

export function getOrgPluginsMcp(): Promise<OrgPluginsMcpResponse> {
  return apiFetch<OrgPluginsMcpResponse>("/api/org/plugins-mcp");
}

export function saveOrgPluginsMcp(
  includedIds: readonly string[],
): Promise<OrgPluginsMcpResponse> {
  return apiFetch<OrgPluginsMcpResponse>("/api/org/plugins-mcp", {
    method: "PUT",
    body: { includedIds },
  });
}

export interface OrgRulebookFolderItem {
  readonly nodeId: string;
  readonly title: string;
  readonly employeeName: string;
  readonly tier: string;
  readonly relativePath: string;
  readonly fullPath: string;
}

export interface OrgRulebookResponse {
  readonly ok: boolean;
  readonly configured: boolean;
  readonly workspaceName: string;
  readonly workspacePath: string;
  readonly rootPath: string;
  readonly rulebookPath: string;
  readonly content: string;
  readonly folders: readonly OrgRulebookFolderItem[];
}

export function getOrgRulebook(): Promise<OrgRulebookResponse> {
  return apiFetch<OrgRulebookResponse>("/api/org/rulebook");
}

export function saveOrgRulebook(content: string): Promise<{ readonly ok: boolean; readonly content: string }> {
  return apiFetch<{ readonly ok: boolean; readonly content: string }>("/api/org/rulebook", {
    method: "PUT",
    body: { content },
  });
}

export function getOrgSettings(): Promise<OrgSettingsResponse> {
  return apiFetch<OrgSettingsResponse>("/api/org/settings");
}

export function saveOrgSettings(settings: OrgSettings): Promise<OrgSettingsResponse> {
  return apiFetch<OrgSettingsResponse>("/api/org/settings", {
    method: "PUT",
    body: { settings },
  });
}
