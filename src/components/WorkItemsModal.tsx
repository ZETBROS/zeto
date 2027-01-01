import { useState } from "react";
import {
  ClipboardList,
  Plus,
  Trash2,
  X,
} from "lucide-react";
import { api } from "../lib/api";
import type {
  AutomationItem,
  GoalItem,
  PlanItem,
  PlanStepItem,
  TaskItem,
} from "../types";
import { CustomSelect } from "./CustomSelect";
import { PlansTab, SchedulesTab } from "./work/PlansAndSchedulesTabs";

type WorkTab = "tasks" | "goals" | "plans" | "schedules";

function genStepId() {
  return `step-${Math.random().toString(36).slice(2, 8)}`;
}

export function WorkItemsModal({
  goals,
  plans,
  tasks,
  schedules,
  setGoals,
  setPlans,
  setTasks,
  setSchedules,
  onClose,
  onNotify,
}: {
  readonly goals: readonly GoalItem[];
  readonly plans: readonly PlanItem[];
  readonly tasks: readonly TaskItem[];
  readonly schedules: readonly AutomationItem[];
  readonly setGoals: (next: readonly GoalItem[]) => void;
  readonly setPlans: (next: readonly PlanItem[]) => void;
  readonly setTasks: (next: readonly TaskItem[]) => void;
  readonly setSchedules: (next: readonly AutomationItem[]) => void;
  readonly onClose: () => void;
  readonly onNotify?: (msg: string) => void;
}) {
  const [tab, setTab] = useState<WorkTab>("tasks");
  const [visibleTasksCount, setVisibleTasksCount] = useState(10);

  // Task creation & inline edit state
  const [newTaskTitle, setNewTaskTitle] = useState("");
  const [newTaskDesc, setNewTaskDesc] = useState("");
  const [newTaskPriority, setNewTaskPriority] = useState<TaskItem["priority"]>("medium");
  const [newTaskDue, setNewTaskDue] = useState("");
  const [newTaskGoalId, setNewTaskGoalId] = useState("");
  const [editTaskId, setEditTaskId] = useState<string | null>(null);
  const [editTaskDraft, setEditTaskDraft] = useState<Partial<TaskItem>>({});

  // Goal creation & inline edit state
  const [newGoalTitle, setNewGoalTitle] = useState("");
  const [newGoalDesc, setNewGoalDesc] = useState("");
  const [newGoalDate, setNewGoalDate] = useState("");
  const [editGoalId, setEditGoalId] = useState<string | null>(null);
  const [editGoalDraft, setEditGoalDraft] = useState<Partial<GoalItem>>({});

  // Plan creation & step editing state
  const [newPlanTitle, setNewPlanTitle] = useState("");
  const [newPlanSummary, setNewPlanSummary] = useState("");
  const [newPlanGoalId, setNewPlanGoalId] = useState("");
  const [newPlanStepsText, setNewPlanStepsText] = useState("");
  const [expandedPlanId, setExpandedPlanId] = useState<string | null>(null);
  const [stepDraftByPlan, setStepDraftByPlan] = useState<Record<string, string>>({});

  // Schedule creation state
  const [newSchedName, setNewSchedName] = useState("");
  const [newSchedExpr, setNewSchedExpr] = useState("Daily at 09:00");
  const [newSchedPrompt, setNewSchedPrompt] = useState("");
  const [runningSchedId, setRunningSchedId] = useState<string | null>(null);

  const goalOptions = [
    { value: "", label: "No linked goal" },
    ...goals.map((g) => ({ value: g.id, label: g.title })),
  ];

  async function createTask() {
    const title = newTaskTitle.trim();
    if (!title) return;
    try {
      const res = await api.tasks.create({
        title,
        description: newTaskDesc.trim() || undefined,
        priority: newTaskPriority,
        status: "todo",
        dueDate: newTaskDue.trim() || undefined,
        goalId: newTaskGoalId || undefined,
      });
      setTasks(res.tasks);
      setNewTaskTitle("");
      setNewTaskDesc("");
      setNewTaskDue("");
      setNewTaskGoalId("");
      onNotify?.(`Added task "${title}".`);
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to create task.");
    }
  }

  async function saveTaskEdit(id: string) {
    try {
      const res = await api.tasks.update(id, editTaskDraft);
      setTasks(res.tasks);
      setEditTaskId(null);
      setEditTaskDraft({});
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to update task.");
    }
  }

  async function createGoal() {
    const title = newGoalTitle.trim();
    if (!title) return;
    try {
      const res = await api.goals.create({
        title,
        description: newGoalDesc.trim() || undefined,
        status: "active",
        targetDate: newGoalDate.trim() || undefined,
      });
      setGoals(res.goals);
      setNewGoalTitle("");
      setNewGoalDesc("");
      setNewGoalDate("");
      onNotify?.(`Added goal "${title}".`);
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to create goal.");
    }
  }

  async function saveGoalEdit(id: string) {
    try {
      const res = await api.goals.update(id, editGoalDraft);
      setGoals(res.goals);
      setEditGoalId(null);
      setEditGoalDraft({});
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to update goal.");
    }
  }

  async function createPlan() {
    const title = newPlanTitle.trim();
    if (!title) return;
    const steps: PlanStepItem[] = newPlanStepsText
      .split("\n")
      .map((s) => s.trim())
      .filter(Boolean)
      .map((s) => ({ id: genStepId(), title: s, status: "pending" as const }));
    try {
      const res = await api.plans.create({
        title,
        summary: newPlanSummary.trim() || undefined,
        status: "draft",
        goalId: newPlanGoalId || undefined,
        steps,
      });
      setPlans(res.plans);
      setExpandedPlanId(res.plan.id);
      setNewPlanTitle("");
      setNewPlanSummary("");
      setNewPlanGoalId("");
      setNewPlanStepsText("");
      onNotify?.(`Created plan "${title}".`);
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to create plan.");
    }
  }

  async function patchPlanSteps(plan: PlanItem, steps: readonly PlanStepItem[]) {
    try {
      const res = await api.plans.update(plan.id, { steps });
      setPlans(res.plans);
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to update plan steps.");
    }
  }

  async function patchPlanField(planId: string, patch: Partial<PlanItem>) {
    try {
      const res = await api.plans.update(planId, patch);
      setPlans(res.plans);
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to update plan.");
    }
  }

  async function createSchedule() {
    const name = newSchedName.trim();
    if (!name || !newSchedExpr.trim()) return;
    try {
      const res = await api.automations.create({
        name,
        schedule: newSchedExpr.trim(),
        prompt: newSchedPrompt.trim() || name,
        enabled: true,
      });
      setSchedules(res.automations);
      setNewSchedName("");
      setNewSchedPrompt("");
      onNotify?.(`Created schedule "${name}".`);
    } catch (err) {
      onNotify?.(err instanceof Error ? err.message : "Failed to create schedule.");
    }
  }

  return (
    <div
      className="zbFlowModalBackdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Goals, Plans, Tasks & Schedules"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="zbFlowModal" style={{ width: "min(780px, 100%)", maxHeight: "min(86vh, 760px)" }}>
        <div className="zbFlowModalHead">
          <div className="zbFlowModalTitle">
            <ClipboardList size={15} style={{ color: "var(--accent)" }} />
            <span>Goals, Plans, Tasks & Schedules</span>
          </div>
          <button type="button" className="zbFlowMiniIcon" aria-label="Close" onClick={onClose}>
            <X size={15} />
          </button>
        </div>

        <div style={{ padding: "10px 18px 0", display: "flex", gap: 6, flexWrap: "wrap" }}>
          <div className="zbFlowSeg">
            {(
              [
                ["tasks", `Tasks (${tasks.length})`],
                ["goals", `Goals (${goals.length})`],
                ["plans", `Plans (${plans.length})`],
                ["schedules", `Schedules (${schedules.length})`],
              ] as const
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                className={`zbFlowSegBtn${tab === key ? " zbFlowSegBtn--active" : ""}`}
                onClick={() => setTab(key)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        <div
          style={{
            padding: "14px 18px 18px",
            overflowY: "auto",
            flex: "1 1 auto",
            display: "flex",
            flexDirection: "column",
            gap: 10,
          }}
          onScroll={(e) => {
            if (tab !== "tasks" || visibleTasksCount >= tasks.length) return;
            const el = e.currentTarget;
            if (el.scrollHeight - el.scrollTop - el.clientHeight <= 64) {
              setVisibleTasksCount((c) => Math.min(tasks.length, c + 10));
            }
          }}
        >
          {/* ── TASKS TAB ── */}
          {tab === "tasks" ? (
            <>
              <div className="zbFlowCredCard" style={{ gap: 8 }}>
                <div className="zbFlowCopyRow">
                  <input
                    type="text"
                    className="zbFlowInput"
                    placeholder="New task title…"
                    value={newTaskTitle}
                    onChange={(e) => setNewTaskTitle(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void createTask();
                    }}
                  />
                  <button
                    type="button"
                    className="zbBtn zbBtn--primary"
                    disabled={!newTaskTitle.trim()}
                    onClick={() => void createTask()}
                  >
                    <Plus size={13} /> Add task
                  </button>
                </div>
                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 8 }}>
                  <CustomSelect
                    ariaLabel="New task priority"
                    block
                    value={newTaskPriority}
                    options={[
                      { value: "low", label: "Low" },
                      { value: "medium", label: "Medium" },
                      { value: "high", label: "High" },
                    ]}
                    onChange={(v) => setNewTaskPriority(v as TaskItem["priority"])}
                  />
                  <input
                    type="text"
                    className="zbFlowInput"
                    placeholder="Due date (optional)"
                    value={newTaskDue}
                    onChange={(e) => setNewTaskDue(e.target.value)}
                  />
                  <CustomSelect
                    ariaLabel="Link to goal"
                    block
                    value={newTaskGoalId}
                    options={goalOptions}
                    onChange={setNewTaskGoalId}
                  />
                </div>
                <input
                  type="text"
                  className="zbFlowInput"
                  placeholder="Description (optional)"
                  value={newTaskDesc}
                  onChange={(e) => setNewTaskDesc(e.target.value)}
                />
              </div>

              {tasks.length === 0 ? (
                <div className="zbFlowRailEmpty">No tasks yet.</div>
              ) : (
                tasks.slice(0, visibleTasksCount).map((t) => {
                  const editing = editTaskId === t.id;
                  return (
                    <div key={t.id} className="zbFlowCredCard">
                      {editing ? (
                        <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
                          <input
                            type="text"
                            className="zbFlowInput"
                            value={editTaskDraft.title ?? t.title}
                            onChange={(e) => setEditTaskDraft((d) => ({ ...d, title: e.target.value }))}
                          />
                          <textarea
                            className="zbFlowTextarea"
                            rows={2}
                            placeholder="Description"
                            value={editTaskDraft.description ?? t.description ?? ""}
                            onChange={(e) =>
                              setEditTaskDraft((d) => ({ ...d, description: e.target.value }))
                            }
                          />
                          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 8 }}>
                            <CustomSelect
                              ariaLabel="Edit task status"
                              block
                              value={editTaskDraft.status ?? t.status}
                              options={[
                                { value: "todo", label: "To do" },
                                { value: "in_progress", label: "In progress" },
                                { value: "done", label: "Done" },
                                { value: "blocked", label: "Blocked" },
                              ]}
                              onChange={(v) =>
                                setEditTaskDraft((d) => ({ ...d, status: v as TaskItem["status"] }))
                              }
                            />
                            <CustomSelect
                              ariaLabel="Edit task priority"
                              block
                              value={editTaskDraft.priority ?? t.priority}
                              options={[
                                { value: "low", label: "Low" },
                                { value: "medium", label: "Medium" },
                                { value: "high", label: "High" },
                              ]}
                              onChange={(v) =>
                                setEditTaskDraft((d) => ({ ...d, priority: v as TaskItem["priority"] }))
                              }
                            />
                            <input
                              type="text"
                              className="zbFlowInput"
                              placeholder="Due date"
                              value={editTaskDraft.dueDate ?? t.dueDate ?? ""}
                              onChange={(e) =>
                                setEditTaskDraft((d) => ({ ...d, dueDate: e.target.value }))
                              }
                            />
                          </div>
                          <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
                            <button
                              type="button"
                              className="zbBtn"
                              onClick={() => {
                                setEditTaskId(null);
                                setEditTaskDraft({});
                              }}
                            >
                              Cancel
                            </button>
                            <button
                              type="button"
                              className="zbBtn zbBtn--primary"
                              onClick={() => void saveTaskEdit(t.id)}
                            >
                              Save
                            </button>
                          </div>
                        </div>
                      ) : (
                        <div style={{ display: "flex", alignItems: "flex-start", justifyContent: "space-between", gap: 10 }}>
                          <label style={{ display: "flex", alignItems: "flex-start", gap: 8, cursor: "pointer", minWidth: 0, flex: 1 }}>
                            <input
                              type="checkbox"
                              style={{ marginTop: 3 }}
                              checked={t.status === "done"}
                              onChange={(e) =>
                                void api.tasks
                                  .update(t.id, { status: e.target.checked ? "done" : "todo" })
                                  .then((r) => setTasks(r.tasks))
                              }
                            />
                            <div style={{ minWidth: 0 }}>
                              <div
                                className="zbFlowCredName"
                                style={{ textDecoration: t.status === "done" ? "line-through" : "none" }}
                              >
                                {t.title}
                              </div>
                              {t.description ? <div className="zbFlowCredNote">{t.description}</div> : null}
                              <div style={{ display: "flex", gap: 6, marginTop: 4, flexWrap: "wrap" }}>
                                <span className="zbFlowCredKindTag">{t.priority}</span>
                                <span className="zbFlowCredKindTag">{t.status.replace("_", " ")}</span>
                                {t.dueDate ? <span className="zbFlowCredKindTag">Due {t.dueDate}</span> : null}
                              </div>
                            </div>
                          </label>
                          <div style={{ display: "inline-flex", gap: 4 }}>
                            <button
                              type="button"
                              className="zbBtn"
                              style={{ padding: "3px 8px", fontSize: 11 }}
                              onClick={() => {
                                setEditTaskId(t.id);
                                setEditTaskDraft({
                                  title: t.title,
                                  description: t.description,
                                  status: t.status,
                                  priority: t.priority,
                                  dueDate: t.dueDate,
                                });
                              }}
                            >
                              Edit
                            </button>
                            <button
                              type="button"
                              className="zbFlowMiniIcon zbFlowMiniIcon--danger"
                              onClick={() => void api.tasks.delete(t.id).then((r) => setTasks(r.tasks))}
                            >
                              <Trash2 size={12} />
                            </button>
                          </div>
                        </div>
                      )}
                    </div>
                  );
                })
              )}
              {visibleTasksCount < tasks.length ? (
                <button
                  type="button"
                  className="zbTaskPopupMore"
                  onClick={() => setVisibleTasksCount((c) => Math.min(tasks.length, c + 10))}
                >
                  Showing {visibleTasksCount} of {tasks.length} · Scroll for more
                </button>
              ) : null}
            </>
          ) : null}

          {/* ── GOALS TAB ── */}
          {tab === "goals" ? (
            <>
              <div className="zbFlowCredCard" style={{ gap: 8 }}>
                <div className="zbFlowCopyRow">
                  <input
                    type="text"
                    className="zbFlowInput"
                    placeholder="New goal title…"
                    value={newGoalTitle}
                    onChange={(e) => setNewGoalTitle(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void createGoal();
                    }}
                  />
                  <input
                    type="text"
                    className="zbFlowInput"
                    style={{ maxWidth: 160 }}
                    placeholder="Target date"
                    value={newGoalDate}
                    onChange={(e) => setNewGoalDate(e.target.value)}
                  />
                  <button
                    type="button"
                    className="zbBtn zbBtn--primary"
                    disabled={!newGoalTitle.trim()}
                    onClick={() => void createGoal()}
                  >
                    <Plus size={13} /> Add goal
                  </button>
                </div>
                <textarea
                  className="zbFlowTextarea"
                  rows={2}
                  placeholder="Description or success criteria (optional)"
                  value={newGoalDesc}
                  onChange={(e) => setNewGoalDesc(e.target.value)}
                />
              </div>

              {goals.length === 0 ? (
                <div className="zbFlowRailEmpty">No goals yet.</div>
              ) : (
                goals.map((g) => {
                  const editing = editGoalId === g.id;
                  return (
                    <div key={g.id} className="zbFlowCredCard">
                      {editing ? (
                        <div style={{ display: "flex", flexDirection: "column", gap: 7 }}>
                          <input
                            type="text"
                            className="zbFlowInput"
                            value={editGoalDraft.title ?? g.title}
                            onChange={(e) => setEditGoalDraft((d) => ({ ...d, title: e.target.value }))}
                          />
                          <textarea
                            className="zbFlowTextarea"
                            rows={2}
                            value={editGoalDraft.description ?? g.description ?? ""}
                            onChange={(e) =>
                              setEditGoalDraft((d) => ({ ...d, description: e.target.value }))
                            }
                          />
                          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
                            <CustomSelect
                              ariaLabel="Goal status"
                              block
                              value={editGoalDraft.status ?? g.status}
                              options={[
                                { value: "active", label: "Active" },
                                { value: "paused", label: "Paused" },
                                { value: "completed", label: "Completed" },
                              ]}
                              onChange={(v) =>
                                setEditGoalDraft((d) => ({ ...d, status: v as GoalItem["status"] }))
                              }
                            />
                            <input
                              type="text"
                              className="zbFlowInput"
                              placeholder="Target date"
                              value={editGoalDraft.targetDate ?? g.targetDate ?? ""}
                              onChange={(e) =>
                                setEditGoalDraft((d) => ({ ...d, targetDate: e.target.value }))
                              }
                            />
                          </div>
                          <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
                            <button
                              type="button"
                              className="zbBtn"
                              onClick={() => {
                                setEditGoalId(null);
                                setEditGoalDraft({});
                              }}
                            >
                              Cancel
                            </button>
                            <button
                              type="button"
                              className="zbBtn zbBtn--primary"
                              onClick={() => void saveGoalEdit(g.id)}
                            >
                              Save
                            </button>
                          </div>
                        </div>
                      ) : (
                        <>
                          <div className="zbFlowCredCardTop">
                            <span className="zbFlowCredName">{g.title}</span>
                            <div style={{ display: "inline-flex", gap: 6, alignItems: "center" }}>
                              <span className="zbFlowCredKindTag">{g.status}</span>
                              {g.targetDate ? (
                                <span className="zbFlowCredKindTag">Target {g.targetDate}</span>
                              ) : null}
                              <button
                                type="button"
                                className="zbBtn"
                                style={{ padding: "3px 8px", fontSize: 11 }}
                                onClick={() => {
                                  setEditGoalId(g.id);
                                  setEditGoalDraft({
                                    title: g.title,
                                    description: g.description,
                                    status: g.status,
                                    targetDate: g.targetDate,
                                  });
                                }}
                              >
                                Edit
                              </button>
                              <button
                                type="button"
                                className="zbFlowMiniIcon zbFlowMiniIcon--danger"
                                onClick={() =>
                                  void api.goals.delete(g.id).then((r) => setGoals(r.goals))
                                }
                              >
                                <Trash2 size={12} />
                              </button>
                            </div>
                          </div>
                          {g.description ? <div className="zbFlowCredNote">{g.description}</div> : null}
                        </>
                      )}
                    </div>
                  );
                })
              )}
            </>
          ) : null}

          {/* ── PLANS TAB (WITH FULL STEP EDITING) ── */}
          {tab === "plans" ? (
            <PlansTab
              plans={plans}
              goalOptions={goalOptions}
              setPlans={setPlans}
              newPlanTitle={newPlanTitle}
              setNewPlanTitle={setNewPlanTitle}
              newPlanSummary={newPlanSummary}
              setNewPlanSummary={setNewPlanSummary}
              newPlanGoalId={newPlanGoalId}
              setNewPlanGoalId={setNewPlanGoalId}
              newPlanStepsText={newPlanStepsText}
              setNewPlanStepsText={setNewPlanStepsText}
              expandedPlanId={expandedPlanId}
              setExpandedPlanId={setExpandedPlanId}
              stepDraftByPlan={stepDraftByPlan}
              setStepDraftByPlan={setStepDraftByPlan}
              createPlan={createPlan}
              patchPlanSteps={patchPlanSteps}
              patchPlanField={patchPlanField}
            />
          ) : null}

          {/* ── STANDALONE SCHEDULES TAB ── */}
          {tab === "schedules" ? (
            <SchedulesTab
              schedules={schedules}
              setSchedules={setSchedules}
              newSchedName={newSchedName}
              setNewSchedName={setNewSchedName}
              newSchedExpr={newSchedExpr}
              setNewSchedExpr={setNewSchedExpr}
              newSchedPrompt={newSchedPrompt}
              setNewSchedPrompt={setNewSchedPrompt}
              runningSchedId={runningSchedId}
              setRunningSchedId={setRunningSchedId}
              createSchedule={createSchedule}
              onNotify={onNotify}
            />
          ) : null}
        </div>
      </div>
    </div>
  );
}
