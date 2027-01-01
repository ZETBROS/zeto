import { useMemo, useState } from "react";
import {
  Check,
  ExternalLink,
  Loader2,
  MessageSquare,
  ShieldAlert,
  X,
} from "lucide-react";
import type { PrimarySection } from "../../types";
import type {
  OrgApprovalCategory,
  OrgFinanceInput,
  OrgProposalItem,
  OrgWgoResponse,
} from "../../lib/api/apiOrg";
import { TIER_LABELS } from "./orgModel";
import {
  EmployeeSalaryChart,
  formatTokens,
  formatUsd,
} from "./OrgWgoCharts";
import { OrgWgoRevenueTab } from "./OrgWgoRevenueTab";
import { OrgProposalModal, PROPOSAL_CATEGORY_LABELS } from "./OrgProposalModal";
import type { OrgNode } from "./orgModel";

type WgoTab = "activities" | "running" | "employees" | "salary" | "revenue";
type PeriodMode = "weekly" | "monthly";

const CATEGORY_LABELS: Readonly<Record<OrgApprovalCategory, string>> = PROPOSAL_CATEGORY_LABELS;

function summarizePayload(prop: OrgProposalItem): string | null {
  const p = prop.payload;
  if (!p || typeof p !== "object") return null;
  if (prop.category === "agent_addition") {
    const node = (p.node && typeof p.node === "object" ? p.node : p) as Record<string, unknown>;
    const title = String(node.title ?? "New Worker");
    const parentId = String(node.parentId ?? p.parentId ?? "");
    const model = String(node.modelId ?? node.model_id ?? "");
    return `Add "${title}"${parentId ? ` under ${parentId}` : ""}${model ? ` · model: ${model}` : ""}`;
  }
  if (prop.category === "agent_change") {
    const nodeId = String(p.nodeId ?? p.id ?? "");
    const patch = (p.patch && typeof p.patch === "object" ? p.patch : p) as Record<string, unknown>;
    const model = String(patch.modelId ?? patch.model_id ?? "");
    const reasoning = String(patch.reasoning ?? patch.reasoning_effort ?? "");
    return `Update ${nodeId || "employee"}${model ? ` → ${model}` : ""}${reasoning ? ` (${reasoning})` : ""}`;
  }
  if (prop.category === "agent_deletion") {
    const nodeId = String(p.nodeId ?? p.id ?? "");
    return nodeId ? `Remove node "${nodeId}"` : null;
  }
  return null;
}

export function OrgWgoView({
  wgo,
  loading,
  decidingId,
  decisionError,
  financeBusy,
  financeError,
  onDecideProposal,
  onAddFinanceEntry,
  onDeleteFinanceEntry,
  onAddFinanceCategory,
  onSelectSection,
}: {
  readonly wgo: OrgWgoResponse | null;
  readonly loading: boolean;
  readonly decidingId: string | null;
  readonly decisionError: string | null;
  readonly financeBusy: boolean;
  readonly financeError: string | null;
  readonly onDecideProposal: (id: string, decision: "approve" | "reject", note?: string) => Promise<boolean | void>;
  readonly onAddFinanceEntry: (input: OrgFinanceInput) => Promise<boolean>;
  readonly onDeleteFinanceEntry: (id: string) => Promise<void>;
  readonly onAddFinanceCategory: (category: string) => Promise<string | null>;
  readonly onSelectSection: (next: PrimarySection) => void;
}) {
  const [tab, setTab] = useState<WgoTab>("activities");
  const [period, setPeriod] = useState<PeriodMode>("monthly");
  const [showDecided, setShowDecided] = useState<boolean>(false);
  const [selectedProposalId, setSelectedProposalId] = useState<string | null>(null);

  const activities = wgo?.activities ?? wgo?.conversations ?? [];
  const running = wgo?.running ?? wgo?.workingAgents ?? [];
  const employees = wgo?.employees ?? [];
  const proposals = wgo?.proposals ?? [];
  const finance = wgo?.finance;
  const orgNodes = useMemo(
    () => (Array.isArray(wgo?.nodes) ? (wgo.nodes as readonly OrgNode[]) : []),
    [wgo?.nodes],
  );
  const selectedProposal = useMemo(
    () => proposals.find((p) => p.id === selectedProposalId) ?? null,
    [proposals, selectedProposalId],
  );

  const pendingProposals = useMemo(
    () => proposals.filter((p) => p.status === "pending"),
    [proposals],
  );
  const decidedProposals = useMemo(
    () => proposals.filter((p) => p.status !== "pending"),
    [proposals],
  );

  const employeeMap = useMemo(() => {
    const m = new Map<string, string>();
    for (const e of employees) {
      m.set(e.id, e.employeeName?.trim() || e.title || e.id);
    }
    return m;
  }, [employees]);

  const ceoChatIds = useMemo(() => {
    const s = new Set<string>();
    for (const c of activities) {
      if (c.canDirectChat === true && c.isCeo !== false) s.add(c.id);
    }
    return s;
  }, [activities]);

  const ceoChatId = useMemo(() => {
    const ceoThread = activities.find((c) => c.canDirectChat === true && c.isCeo !== false);
    return ceoThread?.id ?? null;
  }, [activities]);

  const salaryTotals = useMemo(() => {
    let api = 0;
    let manual = 0;
    let total = 0;
    let spenders = 0;
    for (const e of employees) {
      const a = period === "weekly" ? e.weeklyApiCostUsd : e.monthlyApiCostUsd;
      const m = period === "weekly" ? e.weeklyManualCostUsd : e.monthlyManualCostUsd;
      const t = period === "weekly" ? e.weeklyCostUsd : e.monthlyCostUsd;
      api += Number.isFinite(a) ? a : 0;
      manual += Number.isFinite(m) ? m : 0;
      total += Number.isFinite(t) ? t : 0;
      if (t > 0) spenders += 1;
    }
    return { api, manual, total, spenders };
  }, [employees, period]);

  function openCeoChat(chatId: string | null) {
    onSelectSection({
      kind: "org",
      tab: "ceo-chat",
      ...(chatId ? { chatId } : {}),
    });
  }

  if (loading && !wgo) {
    return (
      <div className="zbOrgLoading">
        <Loader2 size={16} className="zbOrgSpin" />
        <span>Loading My Org activity…</span>
      </div>
    );
  }

  return (
    <div className="zbWgoRoot">
      {/* PRIMARY 5 MAIN TABS */}
      <nav className="zbWgoTabBar" role="tablist" aria-label="WGO sections">
        {(
          [
            ["activities", "Activities", activities.length + pendingProposals.length],
            ["running", "Running", running.length],
            ["employees", "All Employees", employees.length],
            ["salary", "Salary", null],
            ["revenue", "Revenue", null],
          ] as const
        ).map(([id, label, count]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            className={`zbWgoTabBtn${tab === id ? " zbWgoTabBtn--active" : ""}`}
            onClick={() => setTab(id)}
          >
            <span>{label}</span>
            {count !== null && count > 0 ? (
              <span className="zbWgoTabCount">{count}</span>
            ) : null}
          </button>
        ))}
      </nav>

      {/* 1. ACTIVITIES TAB (MY ORG ONLY + CEO APPROVAL QUEUE) */}
      {tab === "activities" ? (
        <div className="zbWgoPane">
          {pendingProposals.length > 0 || decidedProposals.length > 0 ? (
            <section className="zbWgoSection" aria-label="CEO approval queue">
              <div className="zbWgoSectionHead">
                <div className="zbWgoSectionTitleWrap">
                  <ShieldAlert size={15} style={{ color: "var(--warn, #e5a93c)" }} />
                  <h3 className="zbCardTitle" style={{ margin: 0 }}>
                    CEO Approval Queue
                  </h3>
                  <span className="zbBadge">{pendingProposals.length} pending</span>
                </div>
                {decidedProposals.length > 0 ? (
                  <button
                    type="button"
                    className="zbBtn"
                    onClick={() => setShowDecided((v) => !v)}
                  >
                    {showDecided ? "Hide history" : `History (${decidedProposals.length})`}
                  </button>
                ) : null}
              </div>

              {decisionError ? <div className="zbOrgBriefError">{decisionError}</div> : null}

              {pendingProposals.length === 0 ? (
                <div className="zbWgoEmptyCard">No pending proposals awaiting your approval.</div>
              ) : (
                <div className="zbWgoProposalList">
                  {pendingProposals.map((prop) => {
                    const payloadSummary = summarizePayload(prop);
                    const busy = decidingId === prop.id;
                    return (
                      <div
                        key={prop.id}
                        className="zbWgoProposalCard zbWgoProposalCard--clickable"
                        role="button"
                        tabIndex={0}
                        onClick={() => setSelectedProposalId(prop.id)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" || e.key === " ") {
                            e.preventDefault();
                            setSelectedProposalId(prop.id);
                          }
                        }}
                      >
                        <div className="zbWgoProposalHead">
                          <div className="zbWgoProposalTitleWrap">
                            <span className={`zbWgoCatBadge zbWgoCatBadge--${prop.category}`}>
                              {CATEGORY_LABELS[prop.category] ?? prop.category}
                            </span>
                            <strong className="zbWgoProposalTitle">{prop.title}</strong>
                          </div>
                          <span className="zbMuted" style={{ fontSize: 11.5 }}>
                            Requested by {prop.requestedBy} · {prop.createdAt}
                          </span>
                        </div>
                        {prop.rationale ? (
                          <div className="zbWgoProposalBody">{prop.rationale}</div>
                        ) : null}
                        {payloadSummary || prop.estimatedCost ? (
                          <div className="zbWgoProposalMeta">
                            {payloadSummary ? <span>{payloadSummary}</span> : null}
                            {prop.estimatedCost ? (
                              <span className="zbWgoSpendTag">Cost: {prop.estimatedCost}</span>
                            ) : null}
                          </div>
                        ) : null}
                        <div className="zbWgoProposalActions">
                          <button
                            type="button"
                            className="zbBtn zbBtn--primary"
                            disabled={busy}
                            onClick={(e) => {
                              e.stopPropagation();
                              void onDecideProposal(prop.id, "approve");
                            }}
                          >
                            {busy ? <Loader2 size={12.5} className="zbOrgSpin" /> : <Check size={12.5} />}
                            <span>Approve</span>
                          </button>
                          <button
                            type="button"
                            className="zbBtn zbBtn--danger"
                            disabled={busy}
                            onClick={(e) => {
                              e.stopPropagation();
                              void onDecideProposal(prop.id, "reject");
                            }}
                          >
                            <X size={12.5} />
                            <span>Reject</span>
                          </button>
                          {prop.chatId && ceoChatIds.has(prop.chatId) ? (
                            <button
                              type="button"
                              className="zbBtn"
                              onClick={(e) => {
                                e.stopPropagation();
                                openCeoChat(prop.chatId);
                              }}
                            >
                              <ExternalLink size={12} />
                              <span>Open CEO chat</span>
                            </button>
                          ) : null}
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}

              {showDecided && decidedProposals.length > 0 ? (
                <div className="zbWgoProposalList">
                  {decidedProposals.slice(0, 12).map((prop) => (
                    <div
                      key={prop.id}
                      className="zbWgoProposalCard zbWgoProposalCard--decided zbWgoProposalCard--clickable"
                      role="button"
                      tabIndex={0}
                      onClick={() => setSelectedProposalId(prop.id)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          setSelectedProposalId(prop.id);
                        }
                      }}
                    >
                      <div className="zbWgoProposalHead">
                        <div className="zbWgoProposalTitleWrap">
                          <span className="zbBadge">
                            {CATEGORY_LABELS[prop.category] ?? prop.category}
                          </span>
                          <strong>{prop.title}</strong>
                        </div>
                        <span className={`zbBadge${prop.status === "approved" ? " zbBadge--ok" : ""}`}>
                          {prop.status}
                        </span>
                      </div>
                      {prop.rationale ? (
                        <div className="zbWgoProposalBody">{prop.rationale}</div>
                      ) : null}
                    </div>
                  ))}
                </div>
              ) : null}
            </section>
          ) : null}

          {activities.length === 0 ? (
            <div className="zbWgoEmptyCard">
              No My Org activity yet. Brief the CEO in <strong>My Org</strong> to start company threads.
            </div>
          ) : (
            <div className="zbWgoConvList">
              {activities.map((c) => {
                const canDirect = c.canDirectChat === true && c.isCeo !== false;
                const empLabel = c.employeeName?.trim();
                return (
                  <div
                    key={c.id}
                    className={`zbWgoConvRow${c.status === "running" ? " zbWgoConvRow--running" : ""}`}
                  >
                    <div className="zbWgoConvTop">
                      <div className="zbWgoConvTitleWrap">
                        <span
                          className={`zbWgoStatusDot${c.status === "running" ? " zbWgoStatusDot--live" : ""}`}
                          aria-hidden="true"
                        />
                        {c.agentEmoji ? <span aria-hidden="true">{c.agentEmoji}</span> : null}
                        <strong className="zbWgoConvTitle">{c.title?.trim() || "CEO Chat"}</strong>
                        <span className={`zbOrgTierBadge ${canDirect ? "zbOrgTierBadge--executive" : "zbOrgTierBadge--worker"}`}>
                          {canDirect ? (empLabel ? `${empLabel} · CEO` : "CEO") : empLabel || c.agentName || "Employee"}
                        </span>
                      </div>
                      <div className="zbWgoConvMeta">
                        {c.modelId ? <span className="zbOrgModelChip">{c.modelId}</span> : null}
                        {c.totalTokens > 0 ? (
                          <span className="zbWgoSpendTag">
                            {formatTokens(c.totalTokens)} tok · {formatUsd(c.estimatedCostUsd)}
                          </span>
                        ) : null}
                        <span className="zbMuted" style={{ fontSize: 11 }}>
                          {c.messageCount} msg{c.messageCount === 1 ? "" : "s"}
                        </span>
                        {canDirect ? (
                          <button
                            type="button"
                            className="zbBtn zbWgoOpenBtn"
                            onClick={() => openCeoChat(c.id)}
                          >
                            <MessageSquare size={11.5} />
                            <span>Open</span>
                          </button>
                        ) : (
                          <span className="zbWgoViaCeoTag" title="Direct chat is available only with the CEO">
                            Via CEO
                          </span>
                        )}
                      </div>
                    </div>
                    <div className="zbWgoConvPreview">
                      {c.status === "running" && c.activeWork
                        ? `Working: ${c.activeWork}`
                        : c.lastMessagePreview || "No messages yet."}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      ) : null}

      {/* 2. RUNNING TAB (ORG ONLY) */}
      {tab === "running" ? (
        <div className="zbWgoPane">
          {running.length === 0 ? (
            <div className="zbWgoEmptyCard">
              No My Org employees are actively running right now.
            </div>
          ) : (
            <div className="zbWgoConvList">
              {running.map((item) => {
                const canDirect = item.canDirectChat === true && item.kind === "ceo";
                return (
                  <div
                    key={`${item.kind}-${item.id}-${item.chatId}`}
                    className="zbWgoConvRow zbWgoConvRow--running"
                  >
                    <div className="zbWgoConvTop">
                      <div className="zbWgoConvTitleWrap">
                        <span className="zbWgoLiveDot" aria-hidden="true" />
                        {item.emoji ? <span aria-hidden="true">{item.emoji}</span> : null}
                        <strong className="zbWgoConvTitle">
                          {item.employeeName?.trim()
                            ? `${item.employeeName.trim()} (${item.name})`
                            : item.name}
                        </strong>
                        <span className={`zbOrgTierBadge ${canDirect ? "zbOrgTierBadge--executive" : "zbOrgTierBadge--manager"}`}>
                          {item.kind}
                        </span>
                      </div>
                      <div className="zbWgoConvMeta">
                        {item.modelId ? (
                          <span className="zbOrgModelChip">
                            {item.modelId}
                            {item.reasoningEffort ? ` · ${item.reasoningEffort}` : ""}
                          </span>
                        ) : null}
                        {item.totalTokens > 0 ? (
                          <span className="zbWgoSpendTag">
                            {formatTokens(item.totalTokens)} tok · {formatUsd(item.estimatedCostUsd)}
                          </span>
                        ) : null}
                        {canDirect && item.chatId ? (
                          <button
                            type="button"
                            className="zbBtn zbWgoOpenBtn"
                            onClick={() => openCeoChat(item.chatId)}
                          >
                            <ExternalLink size={11.5} />
                            <span>Open CEO chat</span>
                          </button>
                        ) : item.parentChatId ? (
                          <button
                            type="button"
                            className="zbBtn zbWgoOpenBtn"
                            onClick={() => openCeoChat(item.parentChatId)}
                            title="You cannot chat directly with non-CEO employees; opens the CEO chat"
                          >
                            <ExternalLink size={11.5} />
                            <span>Open CEO thread</span>
                          </button>
                        ) : (
                          <span className="zbWgoViaCeoTag">Managed by CEO</span>
                        )}
                      </div>
                    </div>
                    <div className="zbWgoConvPreview">
                      <strong>{item.workingOn || "Active task"}</strong>
                      {item.currentStep ? ` — ${item.currentStep}` : ""}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      ) : null}

      {/* 3. ALL EMPLOYEES TAB */}
      {tab === "employees" ? (
        <div className="zbWgoPane">
          {employees.length === 0 ? (
            <div className="zbWgoEmptyCard">
              No employees found. Open <strong>My Org</strong> and save your org chart first.
            </div>
          ) : (
            <div className="zbWgoTableWrap">
              <table className="zbWgoTable">
                <thead>
                  <tr>
                    <th>Employee Name</th>
                    <th>Title / Role</th>
                    <th>Tier</th>
                    <th>Reports To</th>
                    <th>Model</th>
                    <th>Status</th>
                    <th className="zbWgoNumCol">Tokens / Cost</th>
                    <th>Chat</th>
                  </tr>
                </thead>
                <tbody>
                  {employees.map((emp) => (
                    <tr key={emp.id}>
                      <td className="zbWgoStrongCell">
                        {emp.employeeName?.trim() || <span className="zbMuted">Unnamed</span>}
                      </td>
                      <td>
                        <div className="zbWgoCellPrimary">{emp.title || "Untitled"}</div>
                        {emp.role ? <div className="zbWgoCellSub">{emp.role}</div> : null}
                      </td>
                      <td>
                        <span className={`zbOrgTierBadge zbOrgTierBadge--${emp.tier}`}>
                          {TIER_LABELS[emp.tier] ?? emp.tier}
                        </span>
                      </td>
                      <td className="zbMuted">{emp.reportsTo}</td>
                      <td>
                        <span className="zbOrgModelChip">
                          {emp.modelId || "Default"}
                          {emp.modelId && emp.reasoning ? ` · ${emp.reasoning}` : ""}
                        </span>
                      </td>
                      <td>
                        <span className="zbWgoStatusCell">
                          <span
                            className={`zbWgoStatusDot${emp.status === "running" ? " zbWgoStatusDot--live" : ""}`}
                            aria-hidden="true"
                          />
                          {emp.status === "running" ? "Running" : "Idle"}
                        </span>
                      </td>
                      <td className="zbWgoNumCol zbWgoMono">
                        <div>{formatUsd(emp.totalCostUsd)}</div>
                        <div className="zbWgoCellSub">{formatTokens(emp.totalTokens)} tok</div>
                      </td>
                      <td>
                        {emp.canDirectChat ? (
                          <button
                            type="button"
                            className="zbBtn zbBtn--primary zbWgoOpenBtn"
                            onClick={() => openCeoChat(ceoChatId)}
                          >
                            <MessageSquare size={11.5} />
                            <span>Chat with CEO</span>
                          </button>
                        ) : (
                          <span className="zbWgoViaCeoTag" title="Direct chat is restricted to the CEO">
                            Via CEO
                          </span>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      ) : null}

      {/* 4. SALARY TAB */}
      {tab === "salary" ? (
        <div className="zbWgoPane">
          <div className="zbWgoControlsRow">
            <div className="zbSegmentBar zbWgoPeriodToggle" role="tablist" aria-label="Salary period">
              <button
                type="button"
                role="tab"
                aria-selected={period === "weekly"}
                className={`zbSegmentBtn${period === "weekly" ? " zbSegmentBtn--active" : ""}`}
                onClick={() => setPeriod("weekly")}
              >
                Weekly
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={period === "monthly"}
                className={`zbSegmentBtn${period === "monthly" ? " zbSegmentBtn--active" : ""}`}
                onClick={() => setPeriod("monthly")}
              >
                Monthly
              </button>
            </div>
            <span className="zbMuted" style={{ fontSize: 12 }}>
              Combines tracked LLM API token cost and Accountant payroll entries per employee.
            </span>
          </div>

          <div className="zbWgoKpiGrid">
            <div className="zbWgoKpiCard">
              <span className="zbWgoKpiLabel">Total {period === "weekly" ? "Weekly" : "Monthly"} Spend</span>
              <strong className="zbWgoKpiValue">{formatUsd(salaryTotals.total)}</strong>
            </div>
            <div className="zbWgoKpiCard">
              <span className="zbWgoKpiLabel">API / Compute</span>
              <strong className="zbWgoKpiValue">{formatUsd(salaryTotals.api)}</strong>
            </div>
            <div className="zbWgoKpiCard">
              <span className="zbWgoKpiLabel">Manual / Payroll</span>
              <strong className="zbWgoKpiValue">{formatUsd(salaryTotals.manual)}</strong>
            </div>
            <div className="zbWgoKpiCard">
              <span className="zbWgoKpiLabel">Active Spenders</span>
              <strong className="zbWgoKpiValue">
                {salaryTotals.spenders} / {employees.length}
              </strong>
            </div>
          </div>

          <EmployeeSalaryChart employees={employees} period={period} />

          {employees.length > 0 ? (
            <div className="zbWgoTableWrap">
              <table className="zbWgoTable">
                <thead>
                  <tr>
                    <th>Employee Name</th>
                    <th>Role</th>
                    <th>Model</th>
                    <th className="zbWgoNumCol">Tokens</th>
                    <th className="zbWgoNumCol">API Cost</th>
                    <th className="zbWgoNumCol">Manual / Salary</th>
                    <th className="zbWgoNumCol">Total Cost</th>
                  </tr>
                </thead>
                <tbody>
                  {[...employees]
                    .sort((a, b) =>
                      period === "weekly"
                        ? b.weeklyCostUsd - a.weeklyCostUsd
                        : b.monthlyCostUsd - a.monthlyCostUsd,
                    )
                    .map((emp) => {
                      const tok = period === "weekly" ? emp.weeklyTokens : emp.monthlyTokens;
                      const api = period === "weekly" ? emp.weeklyApiCostUsd : emp.monthlyApiCostUsd;
                      const man = period === "weekly" ? emp.weeklyManualCostUsd : emp.monthlyManualCostUsd;
                      const tot = period === "weekly" ? emp.weeklyCostUsd : emp.monthlyCostUsd;
                      return (
                        <tr key={emp.id}>
                          <td className="zbWgoStrongCell">
                            {emp.employeeName?.trim() || <span className="zbMuted">Unnamed</span>}
                          </td>
                          <td>
                            <div className="zbWgoCellPrimary">{emp.title || "Untitled"}</div>
                            {emp.role ? <div className="zbWgoCellSub">{emp.role}</div> : null}
                          </td>
                          <td>
                            <span className="zbOrgModelChip">{emp.modelId || "Default"}</span>
                          </td>
                          <td className="zbWgoNumCol zbWgoMono">{formatTokens(tok)}</td>
                          <td className="zbWgoNumCol zbWgoMono">{formatUsd(api)}</td>
                          <td className="zbWgoNumCol zbWgoMono">{formatUsd(man)}</td>
                          <td className="zbWgoNumCol zbWgoMono zbWgoStrongCell">{formatUsd(tot)}</td>
                        </tr>
                      );
                    })}
                </tbody>
              </table>
            </div>
          ) : null}
        </div>
      ) : null}

      {/* 5. REVENUE & PROFIT/LOSS TAB (ACCOUNTANT LEDGER + GRAPHS) */}
      {tab === "revenue" ? (
        <OrgWgoRevenueTab
          finance={finance}
          employees={employees}
          employeeMap={employeeMap}
          period={period}
          onChangePeriod={setPeriod}
          financeBusy={financeBusy}
          financeError={financeError}
          onAddFinanceEntry={onAddFinanceEntry}
          onDeleteFinanceEntry={onDeleteFinanceEntry}
          onAddFinanceCategory={onAddFinanceCategory}
        />
      ) : null}
      <OrgProposalModal
        proposal={selectedProposal}
        nodes={orgNodes}
        busy={selectedProposal !== null && decidingId === selectedProposal.id}
        error={decisionError}
        onClose={() => setSelectedProposalId(null)}
        onDecide={async (id, decision, note) => {
          const ok = await onDecideProposal(id, decision, note);
          if (ok !== false) setSelectedProposalId(null);
        }}
      />
    </div>
  );
}
