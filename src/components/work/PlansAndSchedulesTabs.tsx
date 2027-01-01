import { ArrowDown, ArrowUp, Play, Plus, Trash2 } from "lucide-react";
import { api } from "../../lib/api";
import type { AutomationItem, PlanItem, PlanStepItem } from "../../types";
import { CustomSelect } from "../CustomSelect";

function genStepId() {
  return `step-${Math.random().toString(36).slice(2, 8)}`;
}

export function PlansTab({
  plans,
  goalOptions,
  setPlans,
  newPlanTitle,
  setNewPlanTitle,
  newPlanSummary,
  setNewPlanSummary,
  newPlanGoalId,
  setNewPlanGoalId,
  newPlanStepsText,
  setNewPlanStepsText,
  expandedPlanId,
  setExpandedPlanId,
  stepDraftByPlan,
  setStepDraftByPlan,
  createPlan,
  patchPlanSteps,
  patchPlanField,
}: {
  readonly plans: readonly PlanItem[];
  readonly goalOptions: readonly { readonly value: string; readonly label: string }[];
  readonly setPlans: (next: readonly PlanItem[]) => void;
  readonly newPlanTitle: string;
  readonly setNewPlanTitle: (v: string) => void;
  readonly newPlanSummary: string;
  readonly setNewPlanSummary: (v: string) => void;
  readonly newPlanGoalId: string;
  readonly setNewPlanGoalId: (v: string) => void;
  readonly newPlanStepsText: string;
  readonly setNewPlanStepsText: (v: string) => void;
  readonly expandedPlanId: string | null;
  readonly setExpandedPlanId: (id: string | null) => void;
  readonly stepDraftByPlan: Record<string, string>;
  readonly setStepDraftByPlan: (
    updater: (prev: Record<string, string>) => Record<string, string>,
  ) => void;
  readonly createPlan: () => Promise<void>;
  readonly patchPlanSteps: (plan: PlanItem, steps: readonly PlanStepItem[]) => Promise<void>;
  readonly patchPlanField: (planId: string, patch: Partial<PlanItem>) => Promise<void>;
}) {
  return (
    <>
      <div className="zbFlowCredCard" style={{ gap: 8 }}>
        <div className="zbFlowCopyRow">
          <input
            type="text"
            className="zbFlowInput"
            placeholder="New plan title…"
            value={newPlanTitle}
            onChange={(e) => setNewPlanTitle(e.target.value)}
          />
          <button
            type="button"
            className="zbBtn zbBtn--primary"
            disabled={!newPlanTitle.trim()}
            onClick={() => void createPlan()}
          >
            <Plus size={13} /> Add plan
          </button>
        </div>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <input
            type="text"
            className="zbFlowInput"
            placeholder="Summary (optional)"
            value={newPlanSummary}
            onChange={(e) => setNewPlanSummary(e.target.value)}
          />
          <CustomSelect
            ariaLabel="Link plan to goal"
            block
            value={newPlanGoalId}
            options={goalOptions}
            onChange={setNewPlanGoalId}
          />
        </div>
        <textarea
          className="zbFlowTextarea"
          rows={2}
          placeholder="Initial steps (one per line, optional)"
          value={newPlanStepsText}
          onChange={(e) => setNewPlanStepsText(e.target.value)}
        />
      </div>

      {plans.length === 0 ? (
        <div className="zbFlowRailEmpty">No plans yet.</div>
      ) : (
        plans.map((p) => {
          const isOpen = expandedPlanId === p.id;
          const doneCount = p.steps.filter((s) => s.status === "done").length;
          const pct = p.steps.length > 0 ? Math.round((doneCount / p.steps.length) * 100) : 0;
          const stepInput = stepDraftByPlan[p.id] ?? "";
          return (
            <div key={p.id} className="zbFlowCredCard" style={{ gap: 8 }}>
              <div className="zbFlowCredCardTop">
                <div style={{ minWidth: 0, flex: 1 }}>
                  <input
                    type="text"
                    className="zbFlowTitleInput"
                    style={{ width: "100%", maxWidth: "none", paddingLeft: 0 }}
                    defaultValue={p.title}
                    onBlur={(e) => {
                      const next = e.target.value.trim();
                      if (next && next !== p.title) {
                        void patchPlanField(p.id, { title: next });
                      }
                    }}
                  />
                  <div className="zbFlowCredHint">
                    {doneCount}/{p.steps.length} steps done ({pct}%)
                  </div>
                </div>
                <div style={{ display: "inline-flex", gap: 6, alignItems: "center" }}>
                  <div style={{ width: 122 }}>
                    <CustomSelect
                      ariaLabel="Plan status"
                      block
                      value={p.status}
                      options={[
                        { value: "draft", label: "Draft" },
                        { value: "approved", label: "Approved" },
                        { value: "in_progress", label: "In progress" },
                        { value: "completed", label: "Completed" },
                      ]}
                      onChange={(v) =>
                        void patchPlanField(p.id, { status: v as PlanItem["status"] })
                      }
                    />
                  </div>
                  <button
                    type="button"
                    className="zbBtn"
                    style={{ padding: "4px 8px", fontSize: 11 }}
                    onClick={() => setExpandedPlanId(isOpen ? null : p.id)}
                  >
                    {isOpen ? "Hide steps" : "Edit steps"}
                  </button>
                  <button
                    type="button"
                    className="zbFlowMiniIcon zbFlowMiniIcon--danger"
                    onClick={() =>
                      void api.plans.delete(p.id).then((r) => setPlans(r.plans))
                    }
                  >
                    <Trash2 size={12} />
                  </button>
                </div>
              </div>

              <div style={{ height: 4, borderRadius: 99, background: "var(--border)", overflow: "hidden" }}>
                <div style={{ width: `${pct}%`, height: "100%", background: "var(--accent)", transition: "width 180ms ease" }} />
              </div>

              {isOpen ? (
                <div style={{ display: "flex", flexDirection: "column", gap: 6, paddingTop: 4 }}>
                  <textarea
                    className="zbFlowTextarea"
                    rows={2}
                    placeholder="Plan summary"
                    defaultValue={p.summary}
                    onBlur={(e) => {
                      if (e.target.value !== p.summary) {
                        void patchPlanField(p.id, { summary: e.target.value });
                      }
                    }}
                  />
                  {p.steps.map((step, idx) => (
                    <div
                      key={step.id}
                      style={{
                        display: "grid",
                        gridTemplateColumns: "auto minmax(0, 1fr) 112px auto auto auto",
                        gap: 6,
                        alignItems: "center",
                      }}
                    >
                      <input
                        type="checkbox"
                        checked={step.status === "done"}
                        onChange={(e) => {
                          const next = p.steps.map((s) =>
                            s.id === step.id
                              ? { ...s, status: (e.target.checked ? "done" : "pending") as PlanStepItem["status"] }
                              : s,
                          );
                          void patchPlanSteps(p, next);
                        }}
                      />
                      <input
                        type="text"
                        className="zbFlowInput"
                        defaultValue={step.title}
                        style={{
                          textDecoration: step.status === "done" ? "line-through" : "none",
                        }}
                        onBlur={(e) => {
                          const v = e.target.value.trim();
                          if (v && v !== step.title) {
                            const next = p.steps.map((s) =>
                              s.id === step.id ? { ...s, title: v } : s,
                            );
                            void patchPlanSteps(p, next);
                          }
                        }}
                      />
                      <CustomSelect
                        ariaLabel="Step status"
                        block
                        value={step.status}
                        options={[
                          { value: "pending", label: "Pending" },
                          { value: "in_progress", label: "Active" },
                          { value: "done", label: "Done" },
                          { value: "skipped", label: "Skipped" },
                        ]}
                        onChange={(v) => {
                          const next = p.steps.map((s) =>
                            s.id === step.id
                              ? { ...s, status: v as PlanStepItem["status"] }
                              : s,
                          );
                          void patchPlanSteps(p, next);
                        }}
                      />
                      <button
                        type="button"
                        className="zbFlowMiniIcon"
                        disabled={idx === 0}
                        title="Move step up"
                        onClick={() => {
                          const next = [...p.steps];
                          [next[idx - 1], next[idx]] = [next[idx], next[idx - 1]];
                          void patchPlanSteps(p, next);
                        }}
                      >
                        <ArrowUp size={12} />
                      </button>
                      <button
                        type="button"
                        className="zbFlowMiniIcon"
                        disabled={idx === p.steps.length - 1}
                        title="Move step down"
                        onClick={() => {
                          const next = [...p.steps];
                          [next[idx], next[idx + 1]] = [next[idx + 1], next[idx]];
                          void patchPlanSteps(p, next);
                        }}
                      >
                        <ArrowDown size={12} />
                      </button>
                      <button
                        type="button"
                        className="zbFlowMiniIcon zbFlowMiniIcon--danger"
                        title="Remove step"
                        onClick={() =>
                          void patchPlanSteps(
                            p,
                            p.steps.filter((s) => s.id !== step.id),
                          )
                        }
                      >
                        <Trash2 size={12} />
                      </button>
                    </div>
                  ))}
                  <div className="zbFlowCopyRow">
                    <input
                      type="text"
                      className="zbFlowInput"
                      placeholder="Add step…"
                      value={stepInput}
                      onChange={(e) =>
                        setStepDraftByPlan((prev) => ({ ...prev, [p.id]: e.target.value }))
                      }
                      onKeyDown={(e) => {
                        if (e.key === "Enter" && stepInput.trim()) {
                          const next = [
                            ...p.steps,
                            { id: genStepId(), title: stepInput.trim(), status: "pending" as const },
                          ];
                          setStepDraftByPlan((prev) => ({ ...prev, [p.id]: "" }));
                          void patchPlanSteps(p, next);
                        }
                      }}
                    />
                    <button
                      type="button"
                      className="zbBtn"
                      disabled={!stepInput.trim()}
                      onClick={() => {
                        const next = [
                          ...p.steps,
                          { id: genStepId(), title: stepInput.trim(), status: "pending" as const },
                        ];
                        setStepDraftByPlan((prev) => ({ ...prev, [p.id]: "" }));
                        void patchPlanSteps(p, next);
                      }}
                    >
                      <Plus size={12} /> Add step
                    </button>
                  </div>
                </div>
              ) : null}
            </div>
          );
        })
      )}
    </>
  );
}

export function SchedulesTab({
  schedules,
  setSchedules,
  newSchedName,
  setNewSchedName,
  newSchedExpr,
  setNewSchedExpr,
  newSchedPrompt,
  setNewSchedPrompt,
  runningSchedId,
  setRunningSchedId,
  createSchedule,
  onNotify,
}: {
  readonly schedules: readonly AutomationItem[];
  readonly setSchedules: (next: readonly AutomationItem[]) => void;
  readonly newSchedName: string;
  readonly setNewSchedName: (v: string) => void;
  readonly newSchedExpr: string;
  readonly setNewSchedExpr: (v: string) => void;
  readonly newSchedPrompt: string;
  readonly setNewSchedPrompt: (v: string) => void;
  readonly runningSchedId: string | null;
  readonly setRunningSchedId: (id: string | null) => void;
  readonly createSchedule: () => Promise<void>;
  readonly onNotify?: (msg: string) => void;
}) {
  return (
    <>
      <div className="zbFlowCredCard" style={{ gap: 8 }}>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr auto", gap: 8 }}>
          <input
            type="text"
            className="zbFlowInput"
            placeholder="Schedule name"
            value={newSchedName}
            onChange={(e) => setNewSchedName(e.target.value)}
          />
          <input
            type="text"
            className="zbFlowInput"
            placeholder="Daily at 09:00 or */30 * * * *"
            value={newSchedExpr}
            onChange={(e) => setNewSchedExpr(e.target.value)}
          />
          <button
            type="button"
            className="zbBtn zbBtn--primary"
            disabled={!newSchedName.trim() || !newSchedExpr.trim()}
            onClick={() => void createSchedule()}
          >
            <Plus size={13} /> Add
          </button>
        </div>
        <input
          type="text"
          className="zbFlowInput"
          placeholder="Prompt to run when fired"
          value={newSchedPrompt}
          onChange={(e) => setNewSchedPrompt(e.target.value)}
        />
      </div>

      {schedules.length === 0 ? (
        <div className="zbFlowRailEmpty">No standalone timers or schedules.</div>
      ) : (
        schedules.map((a) => (
          <div
            key={a.id}
            className="zbFlowCredCard"
            style={{
              flexDirection: "row",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 10,
            }}
          >
            <div style={{ minWidth: 0, flex: 1 }}>
              <div className="zbFlowCredName">{a.name}</div>
              <div className="zbFlowCredHint">
                {a.schedule} · Last: {a.lastRun || "Never"}
              </div>
            </div>
            <div style={{ display: "inline-flex", gap: 6, alignItems: "center" }}>
              <button
                type="button"
                role="switch"
                aria-checked={a.enabled}
                className={`zbFlowSwitch${a.enabled ? " zbFlowSwitch--on" : ""}`}
                onClick={() =>
                  void api.automations
                    .update(a.id, { enabled: !a.enabled })
                    .then((r) => {
                      if (r.automations) setSchedules(r.automations);
                      else {
                        setSchedules(
                          schedules.map((s) => (s.id === a.id ? r.automation : s)),
                        );
                      }
                    })
                }
              >
                <span className="zbFlowSwitchThumb" />
                <span>{a.enabled ? "On" : "Off"}</span>
              </button>
              <button
                type="button"
                className="zbBtn"
                style={{ padding: "3px 8px", fontSize: 11 }}
                disabled={runningSchedId === a.id}
                onClick={() => {
                  setRunningSchedId(a.id);
                  void api.automations
                    .run(a.id)
                    .then((r) => {
                      setSchedules(
                        schedules.map((s) => (s.id === a.id ? r.automation : s)),
                      );
                      onNotify?.(`Triggered "${a.name}".`);
                    })
                    .finally(() => setRunningSchedId(null));
                }}
              >
                <Play size={11} /> Run
              </button>
              <button
                type="button"
                className="zbFlowMiniIcon zbFlowMiniIcon--danger"
                onClick={() =>
                  void api.automations
                    .delete(a.id)
                    .then((r) => setSchedules(r.automations))
                }
              >
                <Trash2 size={12} />
              </button>
            </div>
          </div>
        ))
      )}
    </>
  );
}
