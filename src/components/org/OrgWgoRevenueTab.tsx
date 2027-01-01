import { useState, type FormEvent } from "react";
import { Loader2, Plus, Trash2 } from "lucide-react";
import type {
  OrgEmployeeItem,
  OrgFinanceInput,
  OrgFinanceSummary,
} from "../../lib/api/apiOrg";
import {
  CategorySpendChart,
  formatUsd,
  RevenueProfitChart,
} from "./OrgWgoCharts";

type PeriodMode = "weekly" | "monthly";

function todayIsoDate(): string {
  const d = new Date();
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export function OrgWgoRevenueTab({
  finance,
  employees,
  employeeMap,
  period,
  onChangePeriod,
  financeBusy,
  financeError,
  onAddFinanceEntry,
  onDeleteFinanceEntry,
  onAddFinanceCategory,
}: {
  readonly finance: OrgFinanceSummary | undefined;
  readonly employees: readonly OrgEmployeeItem[];
  readonly employeeMap: ReadonlyMap<string, string>;
  readonly period: PeriodMode;
  readonly onChangePeriod: (next: PeriodMode) => void;
  readonly financeBusy: boolean;
  readonly financeError: string | null;
  readonly onAddFinanceEntry: (input: OrgFinanceInput) => Promise<boolean>;
  readonly onDeleteFinanceEntry: (id: string) => Promise<void>;
  readonly onAddFinanceCategory: (category: string) => Promise<string | null>;
}) {
  const [finKind, setFinKind] = useState<"revenue" | "spend">("spend");
  const [finCategory, setFinCategory] = useState<string>("Marketing");
  const [finAmount, setFinAmount] = useState<string>("");
  const [finEmployeeId, setFinEmployeeId] = useState<string>("");
  const [finDate, setFinDate] = useState<string>(todayIsoDate);
  const [finDesc, setFinDesc] = useState<string>("");
  const [newCategoryDraft, setNewCategoryDraft] = useState<string>("");
  const [localFormErr, setLocalFormErr] = useState<string | null>(null);

  const categories = finance?.categories ?? [
    "API / Compute",
    "Payroll / Salaries",
    "Marketing",
    "Promo",
    "Software / Tools",
    "Operations",
    "Legal",
    "Client Revenue",
    "Product Revenue",
    "Other",
  ];

  const activePeriod = period === "weekly" ? finance?.weekly : finance?.monthly;
  const revTotal = activePeriod?.revenue ?? 0;
  const spendTotal = activePeriod?.totalSpend ?? 0;
  const apiSpendTotal = activePeriod?.apiSpend ?? 0;
  const manualSpendTotal = activePeriod?.manualSpend ?? 0;
  const profitLoss = activePeriod?.profitLoss ?? 0;
  const rawMarginPct = revTotal > 0 ? (profitLoss / revTotal) * 100 : null;
  const marginLabel =
    rawMarginPct === null
      ? "—"
      : rawMarginPct < -999
        ? "<-999%"
        : rawMarginPct > 999
          ? ">999%"
          : `${rawMarginPct.toFixed(1)}%`;

  async function handleSubmitEntry(e: FormEvent) {
    e.preventDefault();
    setLocalFormErr(null);
    const parsedAmt = Number(finAmount);
    if (!Number.isFinite(parsedAmt) || parsedAmt <= 0) {
      setLocalFormErr("Enter a positive USD amount.");
      return;
    }
    const cat = finCategory.trim();
    if (!cat) {
      setLocalFormErr("Choose or add a category.");
      return;
    }
    const ok = await onAddFinanceEntry({
      kind: finKind,
      category: cat,
      amountUsd: parsedAmt,
      description: finDesc.trim(),
      employeeId: finKind === "spend" && finEmployeeId ? finEmployeeId : null,
      date: finDate || todayIsoDate(),
    });
    if (ok) {
      setFinAmount("");
      setFinDesc("");
      setFinEmployeeId("");
    }
  }

  async function handleAddCat() {
    const clean = newCategoryDraft.trim();
    if (!clean) return;
    setLocalFormErr(null);
    const canonical = await onAddFinanceCategory(clean);
    if (canonical) {
      setFinCategory(canonical);
      setNewCategoryDraft("");
    }
  }

  return (
    <div className="zbWgoPane">
      <div className="zbWgoControlsRow">
        <div className="zbSegmentBar zbWgoPeriodToggle" role="tablist" aria-label="Revenue period">
          <button
            type="button"
            role="tab"
            aria-selected={period === "weekly"}
            className={`zbSegmentBtn${period === "weekly" ? " zbSegmentBtn--active" : ""}`}
            onClick={() => onChangePeriod("weekly")}
          >
            Weekly
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={period === "monthly"}
            className={`zbSegmentBtn${period === "monthly" ? " zbSegmentBtn--active" : ""}`}
            onClick={() => onChangePeriod("monthly")}
          >
            Monthly
          </button>
        </div>
        <span className="zbMuted" style={{ fontSize: 12 }}>
          Maintained by Accountant employee &amp; operator. Custom categories appear directly in the spend chart.
        </span>
      </div>

      <div className="zbWgoKpiGrid">
        <div className="zbWgoKpiCard">
          <span className="zbWgoKpiLabel">Revenue ({period === "weekly" ? "7d" : "Month"})</span>
          <strong className="zbWgoKpiValue zbWgoValProfit">{formatUsd(revTotal)}</strong>
        </div>
        <div className="zbWgoKpiCard">
          <span className="zbWgoKpiLabel">Total Spend</span>
          <strong className="zbWgoKpiValue zbWgoValSpend">{formatUsd(spendTotal)}</strong>
          <span className="zbWgoKpiSub">
            Manual {formatUsd(manualSpendTotal)} · API {formatUsd(apiSpendTotal)}
          </span>
        </div>
        <div className="zbWgoKpiCard">
          <span className="zbWgoKpiLabel">Net Profit / Loss</span>
          <strong className={`zbWgoKpiValue${profitLoss < 0 ? " zbWgoValSpend" : profitLoss > 0 ? " zbWgoValProfit" : ""}`}>
            {profitLoss > 0 ? `+${formatUsd(profitLoss)}` : formatUsd(profitLoss)}
          </strong>
        </div>
        <div className="zbWgoKpiCard">
          <span className="zbWgoKpiLabel">Margin</span>
          <strong className="zbWgoKpiValue">{marginLabel}</strong>
        </div>
      </div>

      <div className="zbWgoChartsGrid">
        <RevenueProfitChart buckets={activePeriod?.buckets ?? []} period={period} />
        <CategorySpendChart categories={activePeriod?.categories ?? []} period={period} />
      </div>

      <section className="zbWgoLedgerCard" aria-label="Accountant finance ledger">
        <div className="zbWgoSectionHead">
          <div className="zbWgoSectionTitleWrap">
            <h3 className="zbCardTitle" style={{ margin: 0 }}>
              Accountant Ledger
            </h3>
            <span className="zbBadge">{finance?.entries.length ?? 0} entries</span>
          </div>

          <div className="zbWgoNewCatInline">
            <input
              className="zbInput zbWgoCompactInput"
              value={newCategoryDraft}
              maxLength={64}
              placeholder="New spend category…"
              onChange={(e) => setNewCategoryDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  void handleAddCat();
                }
              }}
            />
            <button
              type="button"
              className="zbBtn"
              disabled={financeBusy || !newCategoryDraft.trim()}
              onClick={() => void handleAddCat()}
            >
              <Plus size={13} />
              <span>Add category</span>
            </button>
          </div>
        </div>

        {localFormErr || financeError ? (
          <div className="zbOrgBriefError">{localFormErr || financeError}</div>
        ) : null}

        <form className="zbWgoLedgerForm" onSubmit={(e) => void handleSubmitEntry(e)}>
          <div className="zbWgoFormField">
            <label className="zbLabel" htmlFor="fin-kind">
              Type
            </label>
            <select
              id="fin-kind"
              className="zbInput"
              value={finKind}
              onChange={(e) => {
                const nextKind = e.target.value === "revenue" ? "revenue" : "spend";
                setFinKind(nextKind);
                if (nextKind === "revenue" && !/revenue/i.test(finCategory)) {
                  const revCat = categories.find((c) => /revenue/i.test(c));
                  if (revCat) setFinCategory(revCat);
                } else if (nextKind === "spend" && /revenue/i.test(finCategory)) {
                  const spCat = categories.find((c) => !/revenue/i.test(c));
                  if (spCat) setFinCategory(spCat);
                }
              }}
            >
              <option value="spend">Spend</option>
              <option value="revenue">Revenue</option>
            </select>
          </div>

          <div className="zbWgoFormField">
            <label className="zbLabel" htmlFor="fin-category">
              Category
            </label>
            <select
              id="fin-category"
              className="zbInput"
              value={finCategory}
              onChange={(e) => setFinCategory(e.target.value)}
            >
              {categories.map((cat) => (
                <option key={cat} value={cat}>
                  {cat}
                </option>
              ))}
            </select>
          </div>

          <div className="zbWgoFormField">
            <label className="zbLabel" htmlFor="fin-amount">
              Amount (USD)
            </label>
            <input
              id="fin-amount"
              type="number"
              step="0.01"
              min="0.01"
              className="zbInput"
              value={finAmount}
              onChange={(e) => setFinAmount(e.target.value)}
              placeholder="0.00"
              required
            />
          </div>

          <div className="zbWgoFormField">
            <label className="zbLabel" htmlFor="fin-date">
              Date
            </label>
            <input
              id="fin-date"
              type="date"
              className="zbInput"
              value={finDate}
              onChange={(e) => setFinDate(e.target.value)}
            />
          </div>

          {finKind === "spend" ? (
            <div className="zbWgoFormField">
              <label className="zbLabel" htmlFor="fin-employee">
                Employee (optional)
              </label>
              <select
                id="fin-employee"
                className="zbInput"
                value={finEmployeeId}
                onChange={(e) => setFinEmployeeId(e.target.value)}
              >
                <option value="">General / Company</option>
                {employees.map((emp) => (
                  <option key={emp.id} value={emp.id}>
                    {emp.employeeName?.trim()
                      ? `${emp.employeeName.trim()} (${emp.title})`
                      : emp.title}
                  </option>
                ))}
              </select>
            </div>
          ) : null}

          <div className="zbWgoFormField zbWgoFormField--wide">
            <label className="zbLabel" htmlFor="fin-desc">
              Description
            </label>
            <input
              id="fin-desc"
              className="zbInput"
              maxLength={500}
              value={finDesc}
              onChange={(e) => setFinDesc(e.target.value)}
              placeholder="Invoice, campaign, payroll, or tool note…"
            />
          </div>

          <div className="zbWgoFormSubmit">
            <button
              type="submit"
              className="zbBtn zbBtn--primary"
              disabled={financeBusy}
            >
              {financeBusy ? <Loader2 size={13} className="zbOrgSpin" /> : <Plus size={13} />}
              <span>Log {finKind === "revenue" ? "Revenue" : "Spend"}</span>
            </button>
          </div>
        </form>

        {(finance?.entries.length ?? 0) === 0 ? (
          <div className="zbWgoEmptyCard">
            No manual ledger entries yet. Log revenue or spend above (or have the Accountant employee call <code>org_record_finance</code>).
          </div>
        ) : (
          <div className="zbWgoTableWrap">
            <table className="zbWgoTable">
              <thead>
                <tr>
                  <th>Date</th>
                  <th>Type</th>
                  <th>Category</th>
                  <th>Description</th>
                  <th>Employee Name</th>
                  <th>Recorded By</th>
                  <th className="zbWgoNumCol">Amount</th>
                  <th aria-label="Actions" />
                </tr>
              </thead>
              <tbody>
                {(finance?.entries ?? []).slice(0, 100).map((entry) => (
                  <tr key={entry.id}>
                    <td className="zbWgoMono">{entry.date}</td>
                    <td>
                      <span className={`zbBadge${entry.kind === "revenue" ? " zbBadge--ok" : ""}`}>
                        {entry.kind}
                      </span>
                    </td>
                    <td>{entry.category}</td>
                    <td className="zbMuted">{entry.description || "—"}</td>
                    <td className="zbMuted">
                      {entry.employeeId ? employeeMap.get(entry.employeeId) ?? entry.employeeId : "—"}
                    </td>
                    <td className="zbMuted">{entry.recordedBy || "Accountant"}</td>
                    <td className={`zbWgoNumCol zbWgoMono zbWgoStrongCell${entry.kind === "revenue" ? " zbWgoValProfit" : " zbWgoValSpend"}`}>
                      {entry.kind === "revenue" ? "+" : "-"}
                      {formatUsd(entry.amountUsd)}
                    </td>
                    <td style={{ width: 34, textAlign: "right" }}>
                      <button
                        type="button"
                        className="zbMiniIconBtn"
                        disabled={financeBusy}
                        onClick={() => void onDeleteFinanceEntry(entry.id)}
                        title="Delete entry"
                        aria-label="Delete finance entry"
                      >
                        <Trash2 size={13} />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {(finance?.entries.length ?? 0) > 100 ? (
              <div className="zbMuted" style={{ padding: "8px 12px", fontSize: 11.5 }}>
                Showing latest 100 of {finance?.entries.length} entries (totals and graphs include all saved entries).
              </div>
            ) : null}
          </div>
        )}
      </section>
    </div>
  );
}
