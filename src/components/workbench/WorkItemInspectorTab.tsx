import { useState } from "react";
import {
  CalendarClock,
  Check,
  CheckCircle2,
  Circle,
  Clock,
  ListChecks,
  Loader2,
  Pause,
  Play,
  Send,
  Target,
  Trash2,
  AlertCircle,
} from "lucide-react";
import type {
  AutomationItem,
  GoalItem,
  PlanItem,
  TaskItem,
  WorkItemInspectorRequest,
} from "../../types";

export function WorkItemInspectorTab({
  itemRef,
  goals,
  plans,
  tasks,
  automations,
  onSelectItem,
  onUpdateGoal,
  onDeleteGoal,
  onUpdatePlan,
  onApprovePlan,
  onRequestPlanChanges,
  onDeletePlan,
  onUpdateTask,
  onDeleteTask,
  onToggleAutomation,
  onDeleteAutomation,
}: {
  readonly itemRef: { readonly kind: WorkItemInspectorRequest["kind"]; readonly id: string };
  readonly goals: readonly GoalItem[];
  readonly plans: readonly PlanItem[];
  readonly tasks: readonly TaskItem[];
  readonly automations: readonly AutomationItem[];
  readonly onSelectItem: (kind: WorkItemInspectorRequest["kind"], id: string) => void;
  readonly onUpdateGoal?: (
    id: string,
    patch: Partial<Pick<GoalItem, "title" | "description" | "status" | "targetDate">>,
  ) => void;
  readonly onDeleteGoal?: (id: string) => void;
  readonly onUpdatePlan?: (
    id: string,
    patch: Partial<Pick<PlanItem, "title" | "summary" | "status" | "steps">>,
  ) => void;
  readonly onApprovePlan?: (plan: PlanItem) => void;
  readonly onRequestPlanChanges?: (plan: PlanItem, feedback: string) => void;
  readonly onDeletePlan?: (id: string) => void;
  readonly onUpdateTask?: (
    id: string,
    patch: Partial<Pick<TaskItem, "title" | "description" | "status" | "priority" | "dueDate">>,
  ) => void;
  readonly onDeleteTask?: (id: string) => void;
  readonly onToggleAutomation?: (id: string) => void;
  readonly onDeleteAutomation?: (id: string) => void;
}) {
  const [planFeedback, setPlanFeedback] = useState("");
  if (itemRef.kind === "goal") {
    const goal = goals.find((g) => g.id === itemRef.id);
    if (!goal) {
      return (
        <div className="zbWorkInspEmpty">
          <Target size={20} />
          <p>This goal was deleted or is no longer available.</p>
        </div>
      );
    }
    const linkedPlans = plans.filter((p) => p.goalId === goal.id);
    const linkedTasks = tasks.filter((t) => t.goalId === goal.id);
    const doneTasks = linkedTasks.filter((t) => t.status === "done").length;

    return (
      <div className="zbWorkInsp">
        <div className="zbWorkInspHead">
          <span className="zbWorkInspKind zbWorkInspKind--goal">
            <Target size={13} /> Goal
          </span>
          <select
            className="zbWorkInspSelect"
            aria-label="Goal status"
            value={goal.status}
            onChange={(e) =>
              onUpdateGoal?.(goal.id, { status: e.target.value as GoalItem["status"] })
            }
          >
            <option value="active">Active</option>
            <option value="paused">Paused</option>
            <option value="completed">Completed</option>
          </select>
        </div>
        <h3 className="zbWorkInspTitle">{goal.title}</h3>
        {goal.maxIterations ? (
          <div className="zbWorkInspProgress">
            <div className="zbWorkInspProgressTrack">
              <div
                className="zbWorkInspProgressFill"
                style={{
                  width: `${Math.min(100, Math.round(((goal.iteration ?? 1) / goal.maxIterations) * 100))}%`,
                  background: "var(--accent)",
                }}
              />
            </div>
            <span>
              Round {goal.iteration ?? 1}/{goal.maxIterations}
            </span>
          </div>
        ) : null}
        {goal.status !== "completed" && onUpdateGoal ? (
          <div className="zbWorkInspMetaRow">
            <button
              type="button"
              className="zbBtn zbBtn--ghost"
              onClick={() =>
                onUpdateGoal(goal.id, {
                  status: goal.status === "paused" ? "active" : "paused",
                })
              }
            >
              {goal.status === "paused" ? <Play size={13} /> : <Pause size={13} />}
              {goal.status === "paused" ? "Resume goal" : "Pause goal"}
            </button>
            <button
              type="button"
              className="zbBtn zbBtn--primary"
              onClick={() => onUpdateGoal(goal.id, { status: "completed" })}
            >
              <Check size={13} /> Mark completed
            </button>
          </div>
        ) : null}
        {goal.verificationNote ? (
          <div className="zbWorkInspSection">
            <div className="zbWorkInspSectionTitle">
              {goal.status === "completed" ? "Verification" : "Status note"}
            </div>
            <p className="zbWorkInspBody">{goal.verificationNote}</p>
          </div>
        ) : null}
        {goal.targetDate ? (
          <div className="zbWorkInspMeta">
            <Clock size={12} /> Target: {goal.targetDate}
          </div>
        ) : null}
        {goal.description ? (
          <p className="zbWorkInspBody">{goal.description}</p>
        ) : (
          <p className="zbWorkInspMuted">No detailed description added yet.</p>
        )}

        {linkedPlans.length > 0 ? (
          <div className="zbWorkInspSection">
            <div className="zbWorkInspSectionTitle">Linked Plans ({linkedPlans.length})</div>
            <div className="zbWorkInspList">
              {linkedPlans.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  className="zbWorkInspLinkRow"
                  onClick={() => onSelectItem("plan", p.id)}
                >
                  <ListChecks size={13} />
                  <span>{p.title}</span>
                  <span className="zbWorkInspPill">{p.status.replace("_", " ")}</span>
                </button>
              ))}
            </div>
          </div>
        ) : null}

        {linkedTasks.length > 0 ? (
          <div className="zbWorkInspSection">
            <div className="zbWorkInspSectionTitle">
              Linked Tasks ({doneTasks}/{linkedTasks.length} done)
            </div>
            <div className="zbWorkInspList">
              {linkedTasks.map((t) => (
                <button
                  key={t.id}
                  type="button"
                  className="zbWorkInspLinkRow"
                  onClick={() => onSelectItem("task", t.id)}
                >
                  {t.status === "done" ? (
                    <CheckCircle2 size={13} style={{ color: "var(--ok)" }} />
                  ) : t.status === "in_progress" ? (
                    <Loader2 size={13} className="zbSpin" style={{ color: "var(--accent)" }} />
                  ) : (
                    <Circle size={13} style={{ color: "var(--ink-muted)" }} />
                  )}
                  <span>{t.title}</span>
                  <span className="zbWorkInspPill">{t.status.replace("_", " ")}</span>
                </button>
              ))}
            </div>
          </div>
        ) : null}

        {onDeleteGoal ? (
          <div className="zbWorkInspActions">
            <button
              type="button"
              className="zbBtn zbBtn--ghost"
              style={{ color: "var(--err, #ef4444)" }}
              onClick={() => onDeleteGoal(goal.id)}
            >
              <Trash2 size={13} /> Delete goal
            </button>
          </div>
        ) : null}
      </div>
    );
  }

  if (itemRef.kind === "plan") {
    const plan = plans.find((p) => p.id === itemRef.id);
    if (!plan) {
      return (
        <div className="zbWorkInspEmpty">
          <ListChecks size={20} />
          <p>This plan was deleted or is no longer available.</p>
        </div>
      );
    }
    const submitChanges = () => {
      const trimmed = planFeedback.trim();
      if (!trimmed || !onRequestPlanChanges) return;
      onRequestPlanChanges(plan, trimmed);
      setPlanFeedback("");
    };
    return (
      <div className="zbWorkInsp">
        <div className="zbWorkInspHead">
          <span className="zbWorkInspKind zbWorkInspKind--plan">
            <ListChecks size={13} /> Plan
          </span>
          <select
            className="zbWorkInspSelect"
            aria-label="Plan status"
            value={plan.status}
            onChange={(e) =>
              onUpdatePlan?.(plan.id, { status: e.target.value as PlanItem["status"] })
            }
          >
            <option value="draft">Draft (awaiting approval)</option>
            <option value="approved">Approved</option>
            <option value="in_progress">In progress</option>
            <option value="completed">Completed</option>
          </select>
        </div>
        <h3 className="zbWorkInspTitle">{plan.title}</h3>
        {plan.summary ? (
          <div className="zbWorkInspSection">
            <div className="zbWorkInspSectionTitle">Approach</div>
            <p className="zbWorkInspBody" style={{ margin: 0 }}>{plan.summary}</p>
          </div>
        ) : null}

        {plan.steps.length > 0 ? (
          <div className="zbWorkInspSection">
            <div className="zbWorkInspSectionTitle">Plan Outline ({plan.steps.length})</div>
            <ol style={{ margin: 0, paddingLeft: 20, display: "flex", flexDirection: "column", gap: 8 }}>
              {plan.steps.map((s) => (
                <li
                  key={s.id}
                  style={{
                    fontSize: 13,
                    lineHeight: 1.5,
                    color: s.status === "done" ? "var(--ink-muted)" : "var(--ink)",
                  }}
                >
                  {s.title}
                </li>
              ))}
            </ol>
          </div>
        ) : null}

        {plan.status === "draft" && (onApprovePlan || onRequestPlanChanges) ? (
          <div className="zbWorkInspApproveBox" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <span>Approve to start, or type what to change in this plan.</span>
            {onRequestPlanChanges ? (
              <div style={{ display: "flex", gap: 6 }}>
                <input
                  type="text"
                  className="zbInput"
                  style={{ flex: 1, fontSize: 12.5, padding: "6px 9px" }}
                  value={planFeedback}
                  placeholder="Request changes to this plan…"
                  onChange={(e) => setPlanFeedback(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && !e.shiftKey) {
                      e.preventDefault();
                      submitChanges();
                    }
                  }}
                />
                <button
                  type="button"
                  className="zbBtn zbBtn--ghost"
                  style={{ padding: "5px 10px", fontSize: 12, display: "inline-flex", alignItems: "center", gap: 4 }}
                  disabled={!planFeedback.trim()}
                  onClick={submitChanges}
                >
                  <Send size={12} /> Send
                </button>
              </div>
            ) : null}
            {onApprovePlan ? (
              <button
                type="button"
                className="zbBtn zbBtn--primary"
                onClick={() => onApprovePlan(plan)}
              >
                <Check size={13} /> Approve &amp; Execute
              </button>
            ) : null}
          </div>
        ) : null}

        {onDeletePlan ? (
          <div className="zbWorkInspActions">
            <button
              type="button"
              className="zbBtn zbBtn--ghost"
              style={{ color: "var(--err, #ef4444)" }}
              onClick={() => onDeletePlan(plan.id)}
            >
              <Trash2 size={13} /> Delete plan
            </button>
          </div>
        ) : null}
      </div>
    );
  }

  if (itemRef.kind === "task") {
    const task = tasks.find((t) => t.id === itemRef.id);
    if (!task) {
      return (
        <div className="zbWorkInspEmpty">
          <CheckCircle2 size={20} />
          <p>This task was deleted or is no longer available.</p>
        </div>
      );
    }
    return (
      <div className="zbWorkInsp">
        <div className="zbWorkInspHead">
          <span className="zbWorkInspKind zbWorkInspKind--task">
            {task.status === "blocked" ? (
              <AlertCircle size={13} />
            ) : task.status === "in_progress" ? (
              <Loader2 size={13} className="zbSpin" />
            ) : (
              <CheckCircle2 size={13} />
            )}
            Task
          </span>
          <select
            className="zbWorkInspSelect"
            aria-label="Task status"
            value={task.status}
            onChange={(e) =>
              onUpdateTask?.(task.id, { status: e.target.value as TaskItem["status"] })
            }
          >
            <option value="todo">To do</option>
            <option value="in_progress">In progress</option>
            <option value="blocked">Blocked</option>
            <option value="done">Done</option>
          </select>
        </div>
        <h3 className="zbWorkInspTitle">{task.title}</h3>
        <div className="zbWorkInspMetaRow">
          <span className="zbWorkInspPill">Priority: {task.priority}</span>
          {task.dueDate ? (
            <span className="zbWorkInspMeta">
              <Clock size={12} /> Due: {task.dueDate}
            </span>
          ) : null}
        </div>
        {task.description ? (
          <p className="zbWorkInspBody">{task.description}</p>
        ) : (
          <p className="zbWorkInspMuted">No task notes yet.</p>
        )}
        {onDeleteTask ? (
          <div className="zbWorkInspActions">
            <button
              type="button"
              className="zbBtn zbBtn--ghost"
              style={{ color: "var(--err, #ef4444)" }}
              onClick={() => onDeleteTask(task.id)}
            >
              <Trash2 size={13} /> Delete task
            </button>
          </div>
        ) : null}
      </div>
    );
  }

  const sched = automations.find((a) => a.id === itemRef.id);
  if (!sched) {
    return (
      <div className="zbWorkInspEmpty">
        <CalendarClock size={20} />
        <p>This schedule or timer was deleted or is no longer available.</p>
      </div>
    );
  }
  return (
    <div className="zbWorkInsp">
      <div className="zbWorkInspHead">
        <span className="zbWorkInspKind zbWorkInspKind--schedule">
          <CalendarClock size={13} /> {sched.kind === "timer" ? "Timer" : "Schedule"}
        </span>
        <span className="zbWorkInspPill">{sched.enabled ? "Active" : sched.status || "Paused"}</span>
      </div>
      <h3 className="zbWorkInspTitle">{sched.name}</h3>
      <div className="zbWorkInspMeta">
        <Clock size={12} /> {sched.schedule}
      </div>
      {sched.prompt || sched.alertMessage ? (
        <div className="zbWorkInspSection">
          <div className="zbWorkInspSectionTitle">Prompt</div>
          <p className="zbWorkInspBody">{sched.prompt || sched.alertMessage}</p>
        </div>
      ) : null}
      <div className="zbWorkInspActions">
        {onToggleAutomation ? (
          <button
            type="button"
            className="zbBtn zbBtn--ghost"
            onClick={() => onToggleAutomation(sched.id)}
          >
            {sched.enabled ? <Pause size={13} /> : <Play size={13} />}
            {sched.enabled ? "Pause" : "Enable"}
          </button>
        ) : null}
        {onDeleteAutomation ? (
          <button
            type="button"
            className="zbBtn zbBtn--ghost"
            style={{ color: "var(--err, #ef4444)" }}
            onClick={() => onDeleteAutomation(sched.id)}
          >
            <Trash2 size={13} /> Delete
          </button>
        ) : null}
      </div>
    </div>
  );
}
