import { useState } from "react";
import {
  Check,
  CheckSquare,
  Clock,
  Bell,
  ListChecks,
  Play,
  Plus,
  Target,
  Trash2,
  Workflow,
  X,
} from "lucide-react";
import type { AutomationItem, GoalItem, GroupieProject, PlanItem, TaskItem } from "../types";

export type PlannerTab = "schedules" | "goals" | "plans" | "tasks";

export function PlannerView({
  automations,
  goals,
  plans,
  tasks,
  groupies,
  activeTab,
  onChangeTab,
  onToggleAutomation,
  onRunAutomation,
  onCreateAutomation,
  onDeleteAutomation,
  onCreateGoal,
  onUpdateGoal,
  onDeleteGoal,
  onCreatePlan,
  onUpdatePlan,
  onDeletePlan,
  onCreateTask,
  onUpdateTask,
  onDeleteTask,
}: {
  readonly automations: readonly AutomationItem[];
  readonly goals: readonly GoalItem[];
  readonly plans: readonly PlanItem[];
  readonly tasks: readonly TaskItem[];
  readonly groupies: readonly GroupieProject[];
  readonly activeTab: PlannerTab;
  readonly onChangeTab: (tab: PlannerTab) => void;
  readonly onToggleAutomation: (id: string) => void;
  readonly onRunAutomation: (id: string) => void;
  readonly onCreateAutomation: (payload: {
    readonly name: string;
    readonly schedule: string;
    readonly prompt: string;
    readonly targetGroupie: string;
  }) => Promise<void>;
  readonly onDeleteAutomation: (id: string) => void;
  readonly onCreateGoal: (payload: {
    readonly title: string;
    readonly description: string;
    readonly targetDate: string;
  }) => Promise<void>;
  readonly onUpdateGoal: (id: string, patch: Partial<GoalItem>) => void;
  readonly onDeleteGoal: (id: string) => void;
  readonly onCreatePlan: (payload: {
    readonly title: string;
    readonly summary: string;
    readonly steps: PlanItem["steps"];
  }) => Promise<void>;
  readonly onUpdatePlan: (id: string, patch: Partial<PlanItem>) => void;
  readonly onDeletePlan: (id: string) => void;
  readonly onCreateTask: (payload: {
    readonly title: string;
    readonly description: string;
    readonly priority: TaskItem["priority"];
    readonly dueDate: string;
  }) => Promise<void>;
  readonly onUpdateTask: (id: string, patch: Partial<TaskItem>) => void;
  readonly onDeleteTask: (id: string) => void;
}) {
  const [composerOpen, setComposerOpen] = useState(false);

  // Schedule form
  const [schedName, setSchedName] = useState("");
  const [schedExpr, setSchedExpr] = useState("Daily at 09:00");
  const [schedPrompt, setSchedPrompt] = useState("");
  const [schedGroupie, setSchedGroupie] = useState(groupies[0]?.name ?? "My Workspace");

  // Goal form
  const [goalTitle, setGoalTitle] = useState("");
  const [goalDesc, setGoalDesc] = useState("");
  const [goalDate, setGoalDate] = useState("");

  // Plan form
  const [planTitle, setPlanTitle] = useState("");
  const [planSummary, setPlanSummary] = useState("");
  const [planStepsText, setPlanStepsText] = useState("");

  // Task form
  const [taskTitle, setTaskTitle] = useState("");
  const [taskDesc, setTaskDesc] = useState("");
  const [taskPriority, setTaskPriority] = useState<TaskItem["priority"]>("medium");
  const [taskDue, setTaskDue] = useState("");
  const [visibleTasksCount, setVisibleTasksCount] = useState(10);

  const addLabel =
    activeTab === "schedules"
      ? "New schedule"
      : activeTab === "goals"
        ? "New goal"
        : activeTab === "plans"
          ? "New plan"
          : "New task";

  async function submitCreate(e: React.FormEvent) {
    e.preventDefault();
    if (activeTab === "schedules") {
      if (!schedName.trim() || !schedExpr.trim()) return;
      await onCreateAutomation({
        name: schedName.trim(),
        schedule: schedExpr.trim(),
        prompt: schedPrompt.trim(),
        targetGroupie: schedGroupie || groupies[0]?.name || "My Workspace",
      });
      setSchedName("");
      setSchedPrompt("");
      setComposerOpen(false);
    } else if (activeTab === "goals") {
      if (!goalTitle.trim()) return;
      await onCreateGoal({
        title: goalTitle.trim(),
        description: goalDesc.trim(),
        targetDate: goalDate.trim(),
      });
      setGoalTitle("");
      setGoalDesc("");
      setGoalDate("");
      setComposerOpen(false);
    } else if (activeTab === "plans") {
      if (!planTitle.trim()) return;
      const steps = planStepsText
        .split(/\r?\n/)
        .map((line) => line.replace(/^[-*\d.)\s]+/, "").trim())
        .filter(Boolean)
        .map((title, idx) => ({ id: `ps-${idx + 1}`, title, status: "pending" as const }));
      await onCreatePlan({
        title: planTitle.trim(),
        summary: planSummary.trim(),
        steps,
      });
      setPlanTitle("");
      setPlanSummary("");
      setPlanStepsText("");
      setComposerOpen(false);
    } else {
      if (!taskTitle.trim()) return;
      await onCreateTask({
        title: taskTitle.trim(),
        description: taskDesc.trim(),
        priority: taskPriority,
        dueDate: taskDue.trim(),
      });
      setTaskTitle("");
      setTaskDesc("");
      setTaskPriority("medium");
      setTaskDue("");
      setComposerOpen(false);
    }
  }

  return (
    <div
      className="zbMiddleBody"
      onScroll={(e) => {
        if (activeTab !== "tasks" || visibleTasksCount >= tasks.length) return;
        const el = e.currentTarget;
        if (el.scrollHeight - el.scrollTop - el.clientHeight <= 80) {
          setVisibleTasksCount((c) => Math.min(tasks.length, c + 10));
        }
      }}
    >
      <div
        style={{
          width: "100%",
          maxWidth: 920,
          margin: "0 auto",
          display: "flex",
          flexDirection: "column",
          gap: 14,
        }}
      >
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 10,
            flexWrap: "wrap",
          }}
        >
          <div className="zbSubTabBar" role="tablist" aria-label="Planner and schedules tabs">
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "schedules"}
              className={`zbSubTab${activeTab === "schedules" ? " zbSubTab--active" : ""}`}
              onClick={() => {
                onChangeTab("schedules");
                setComposerOpen(false);
              }}
            >
              <Clock size={14} />
              <span>Schedules ({automations.length})</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "goals"}
              className={`zbSubTab${activeTab === "goals" ? " zbSubTab--active" : ""}`}
              onClick={() => {
                onChangeTab("goals");
                setComposerOpen(false);
              }}
            >
              <Target size={14} />
              <span>Goals ({goals.length})</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "plans"}
              className={`zbSubTab${activeTab === "plans" ? " zbSubTab--active" : ""}`}
              onClick={() => {
                onChangeTab("plans");
                setComposerOpen(false);
              }}
            >
              <ListChecks size={14} />
              <span>Plans ({plans.length})</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "tasks"}
              className={`zbSubTab${activeTab === "tasks" ? " zbSubTab--active" : ""}`}
              onClick={() => {
                onChangeTab("tasks");
                setComposerOpen(false);
              }}
            >
              <CheckSquare size={14} />
              <span>Tasks ({tasks.length})</span>
            </button>
          </div>

          <button
            type="button"
            className="zbBtn zbBtn--primary"
            onClick={() => setComposerOpen((v) => !v)}
          >
            {composerOpen ? <X size={13} /> : <Plus size={13} />}
            <span>{composerOpen ? "Cancel" : addLabel}</span>
          </button>
        </div>

        {composerOpen ? (
          <form
            className="zbCard"
            onSubmit={(e) => {
              void submitCreate(e);
            }}
            style={{ display: "flex", flexDirection: "column", gap: 10 }}
          >
            {activeTab === "schedules" ? (
              <>
                <div className="zbGrid2">
                  <input
                    className="zbInput"
                    placeholder="Schedule name (e.g. Morning repo check)"
                    value={schedName}
                    onChange={(e) => setSchedName(e.target.value)}
                    required
                  />
                  <input
                    className="zbInput"
                    placeholder="Cron or readable (e.g. 0 9 * * *, Daily at 09:00, Every 30 minutes)"
                    value={schedExpr}
                    onChange={(e) => setSchedExpr(e.target.value)}
                    required
                  />
                </div>
                <textarea
                  className="zbInput"
                  rows={2}
                  placeholder="Instruction the agent should run when triggered…"
                  value={schedPrompt}
                  onChange={(e) => setSchedPrompt(e.target.value)}
                  style={{ resize: "vertical" }}
                />
                {groupies.length > 0 ? (
                  <select
                    className="zbInput"
                    value={schedGroupie}
                    onChange={(e) => setSchedGroupie(e.target.value)}
                    style={{ maxWidth: 280 }}
                  >
                    {groupies.map((g) => (
                      <option key={g.id} value={g.name}>
                        {g.name}
                      </option>
                    ))}
                  </select>
                ) : null}
              </>
            ) : activeTab === "goals" ? (
              <>
                <div className="zbGrid2">
                  <input
                    className="zbInput"
                    placeholder="Goal title"
                    value={goalTitle}
                    onChange={(e) => setGoalTitle(e.target.value)}
                    required
                  />
                  <input
                    className="zbInput"
                    placeholder="Target date (optional, YYYY-MM-DD)"
                    value={goalDate}
                    onChange={(e) => setGoalDate(e.target.value)}
                  />
                </div>
                <textarea
                  className="zbInput"
                  rows={2}
                  placeholder="Outcome or notes (optional)"
                  value={goalDesc}
                  onChange={(e) => setGoalDesc(e.target.value)}
                  style={{ resize: "vertical" }}
                />
              </>
            ) : activeTab === "plans" ? (
              <>
                <input
                  className="zbInput"
                  placeholder="Plan title"
                  value={planTitle}
                  onChange={(e) => setPlanTitle(e.target.value)}
                  required
                />
                <input
                  className="zbInput"
                  placeholder="Short summary (optional)"
                  value={planSummary}
                  onChange={(e) => setPlanSummary(e.target.value)}
                />
                <textarea
                  className="zbInput"
                  rows={4}
                  placeholder="Steps (one per line)"
                  value={planStepsText}
                  onChange={(e) => setPlanStepsText(e.target.value)}
                  style={{ resize: "vertical" }}
                />
              </>
            ) : (
              <>
                <div className="zbGrid2">
                  <input
                    className="zbInput"
                    placeholder="Task title"
                    value={taskTitle}
                    onChange={(e) => setTaskTitle(e.target.value)}
                    required
                  />
                  <div style={{ display: "flex", gap: 8 }}>
                    <select
                      className="zbInput"
                      value={taskPriority}
                      onChange={(e) => setTaskPriority(e.target.value as TaskItem["priority"])}
                    >
                      <option value="low">Low priority</option>
                      <option value="medium">Medium priority</option>
                      <option value="high">High priority</option>
                    </select>
                    <input
                      className="zbInput"
                      placeholder="Due (optional)"
                      value={taskDue}
                      onChange={(e) => setTaskDue(e.target.value)}
                    />
                  </div>
                </div>
                <textarea
                  className="zbInput"
                  rows={2}
                  placeholder="Notes (optional)"
                  value={taskDesc}
                  onChange={(e) => setTaskDesc(e.target.value)}
                  style={{ resize: "vertical" }}
                />
              </>
            )}
            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
              <button type="button" className="zbBtn" onClick={() => setComposerOpen(false)}>
                Cancel
              </button>
              <button type="submit" className="zbBtn zbBtn--primary">
                Save
              </button>
            </div>
          </form>
        ) : null}

        {activeTab === "schedules" ? (
          automations.length === 0 ? (
            <div className="zbCard zbMuted" style={{ textAlign: "center", padding: "32px 16px" }}>
              No schedules yet. Click <strong>New schedule</strong> or ask an agent in chat (Standard or Full access) to add one.
            </div>
          ) : (
            <div className="zbGrid2">
              {automations.map((auto) => (
                <article
                  key={auto.id}
                  className="zbCard"
                  style={{ display: "flex", flexDirection: "column", gap: 10 }}
                >
                  <div className="zbCardHead" style={{ marginBottom: 0 }}>
                    <div style={{ minWidth: 0 }}>
                      <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
                        {auto.kind === "timer" ? (
                          <Bell size={14} style={{ color: "var(--orange, #f97316)", flexShrink: 0 }} />
                        ) : (
                          <Workflow size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
                        )}
                        <h3 className="zbCardTitle">{auto.name}</h3>
                        {auto.kind === "timer" ? (
                          <span className={`zbBadge${auto.status === "fired" ? "" : " zbBadge--ok"}`}>
                            {auto.status === "fired" ? "Fired" : "Timer"}
                          </span>
                        ) : null}
                      </div>
                      <div className="zbMuted" style={{ fontSize: 12, marginTop: 3 }}>
                        {auto.schedule} · Groupie: <strong>{auto.targetGroupie}</strong>
                      </div>
                    </div>
                    <button
                      type="button"
                      role="switch"
                      aria-checked={auto.enabled}
                      aria-label={`Toggle ${auto.name}`}
                      className={`zbSwitch${auto.enabled ? " zbSwitch--on" : ""}`}
                      onClick={() => onToggleAutomation(auto.id)}
                    >
                      <span className="zbSwitchThumb" />
                    </button>
                  </div>
                  <p className="zbMuted" style={{ margin: 0 }}>
                    {auto.prompt || auto.summary || "No instruction configured."}
                  </p>
                  <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                    <span className="zbBadge">{auto.lastRun || "Never"}</span>
                    <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      <button
                        type="button"
                        className="zbBtn"
                        title="Delete schedule"
                        aria-label={`Delete ${auto.name}`}
                        onClick={() => onDeleteAutomation(auto.id)}
                        style={{ padding: "5px 7px" }}
                      >
                        <Trash2 size={12} />
                      </button>
                      <button
                        type="button"
                        className="zbBtn"
                        onClick={() => onRunAutomation(auto.id)}
                      >
                        <Play size={12} /> Run Now
                      </button>
                    </div>
                  </div>
                </article>
              ))}
            </div>
          )
        ) : null}

        {activeTab === "goals" ? (
          goals.length === 0 ? (
            <div className="zbCard zbMuted" style={{ textAlign: "center", padding: "32px 16px" }}>
              No goals yet. Click <strong>New goal</strong> or ask an agent in chat to create one.
            </div>
          ) : (
            <div className="zbGrid2">
              {goals.map((g) => (
                <article
                  key={g.id}
                  className="zbCard"
                  style={{ display: "flex", flexDirection: "column", gap: 10 }}
                >
                  <div className="zbCardHead" style={{ marginBottom: 0 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 7, minWidth: 0 }}>
                      <Target size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
                      <h3 className="zbCardTitle">{g.title}</h3>
                    </div>
                    <button
                      type="button"
                      className="zbBtn"
                      title="Delete goal"
                      aria-label={`Delete ${g.title}`}
                      onClick={() => onDeleteGoal(g.id)}
                      style={{ padding: "4px 6px" }}
                    >
                      <Trash2 size={12} />
                    </button>
                  </div>
                  {g.description ? (
                    <p className="zbMuted" style={{ margin: 0 }}>
                      {g.description}
                    </p>
                  ) : null}
                  <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                    <select
                      className="zbInput"
                      aria-label={`Status for ${g.title}`}
                      value={g.status}
                      onChange={(e) =>
                        onUpdateGoal(g.id, { status: e.target.value as GoalItem["status"] })
                      }
                      style={{ width: "auto", padding: "3px 8px", fontSize: 12 }}
                    >
                      <option value="active">Active</option>
                      <option value="paused">Paused</option>
                      <option value="completed">Completed</option>
                    </select>
                    {g.targetDate ? <span className="zbBadge">Due {g.targetDate}</span> : null}
                  </div>
                </article>
              ))}
            </div>
          )
        ) : null}

        {activeTab === "plans" ? (
          plans.length === 0 ? (
            <div className="zbCard zbMuted" style={{ textAlign: "center", padding: "32px 16px" }}>
              No plans yet. Click <strong>New plan</strong> or ask an agent in chat to create a plan.
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              {plans.map((p) => {
                const steps = Array.isArray(p.steps) ? p.steps : [];
                const doneCount = steps.filter((s) => s.status === "done").length;
                return (
                  <article
                    key={p.id}
                    className="zbCard"
                    style={{ display: "flex", flexDirection: "column", gap: 10 }}
                  >
                    <div className="zbCardHead" style={{ marginBottom: 0 }}>
                      <div style={{ minWidth: 0 }}>
                        <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
                          <ListChecks size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
                          <h3 className="zbCardTitle">{p.title}</h3>
                          <span className="zbBadge">
                            {doneCount}/{steps.length} done
                          </span>
                        </div>
                        {p.summary ? (
                          <div className="zbMuted" style={{ fontSize: 13, marginTop: 4 }}>
                            {p.summary}
                          </div>
                        ) : null}
                      </div>
                      <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                        <select
                          className="zbInput"
                          aria-label={`Status for ${p.title}`}
                          value={p.status}
                          onChange={(e) =>
                            onUpdatePlan(p.id, { status: e.target.value as PlanItem["status"] })
                          }
                          style={{ width: "auto", padding: "3px 8px", fontSize: 12 }}
                        >
                          <option value="draft">Draft</option>
                          <option value="approved">Approved</option>
                          <option value="in_progress">In progress</option>
                          <option value="completed">Completed</option>
                        </select>
                        <button
                          type="button"
                          className="zbBtn"
                          title="Delete plan"
                          aria-label={`Delete ${p.title}`}
                          onClick={() => onDeletePlan(p.id)}
                          style={{ padding: "4px 6px" }}
                        >
                          <Trash2 size={12} />
                        </button>
                      </div>
                    </div>
                    {steps.length > 0 ? (
                      <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                        {steps.map((st, idx) => {
                          const isDone = st.status === "done";
                          return (
                            <button
                              key={st.id || idx}
                              type="button"
                              className={`zbPlannerCheckRow${isDone ? " zbPlannerCheckRow--done" : ""}`}
                              onClick={() => {
                                const nextSteps = steps.map((item, i) =>
                                  i === idx
                                    ? { ...item, status: (isDone ? "pending" : "done") as "pending" | "done" }
                                    : item,
                                );
                                onUpdatePlan(p.id, { steps: nextSteps });
                              }}
                            >
                              <span className={`zbPlannerBox${isDone ? " zbPlannerBox--done" : ""}`}>
                                {isDone ? <Check size={11} /> : null}
                              </span>
                              <span>{st.title}</span>
                            </button>
                          );
                        })}
                      </div>
                    ) : null}
                  </article>
                );
              })}
            </div>
          )
        ) : null}

        {activeTab === "tasks" ? (
          tasks.length === 0 ? (
            <div className="zbCard zbMuted" style={{ textAlign: "center", padding: "32px 16px" }}>
              No tasks yet. Click <strong>New task</strong> or ask an agent in chat to add tasks.
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              {tasks.slice(0, visibleTasksCount).map((t) => {
                const isDone = t.status === "done";
                return (
                  <article
                    key={t.id}
                    className="zbCard"
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 12,
                      padding: "10px 14px",
                    }}
                  >
                    <div style={{ display: "flex", alignItems: "flex-start", gap: 10, minWidth: 0, flex: 1 }}>
                      <button
                        type="button"
                        aria-label={`Toggle ${t.title}`}
                        className={`zbPlannerBox${isDone ? " zbPlannerBox--done" : ""}`}
                        style={{ marginTop: 3 }}
                        onClick={() =>
                          onUpdateTask(t.id, { status: isDone ? "todo" : "done" })
                        }
                      >
                        {isDone ? <Check size={11} /> : null}
                      </button>
                      <div style={{ minWidth: 0 }}>
                        <div
                          style={{
                            fontWeight: 500,
                            textDecoration: isDone ? "line-through" : "none",
                            opacity: isDone ? 0.65 : 1,
                          }}
                        >
                          {t.title}
                        </div>
                        {t.description ? (
                          <div className="zbMuted" style={{ fontSize: 13, marginTop: 2 }}>
                            {t.description}
                          </div>
                        ) : null}
                      </div>
                    </div>
                    <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
                      <span className="zbBadge">{t.priority}</span>
                      {t.dueDate ? <span className="zbBadge">{t.dueDate}</span> : null}
                      <select
                        className="zbInput"
                        aria-label={`Status for ${t.title}`}
                        value={t.status}
                        onChange={(e) =>
                          onUpdateTask(t.id, { status: e.target.value as TaskItem["status"] })
                        }
                        style={{ width: "auto", padding: "3px 8px", fontSize: 12 }}
                      >
                        <option value="todo">To do</option>
                        <option value="in_progress">In progress</option>
                        <option value="done">Done</option>
                        <option value="blocked">Blocked</option>
                      </select>
                      <button
                        type="button"
                        className="zbBtn"
                        title="Delete task"
                        aria-label={`Delete ${t.title}`}
                        onClick={() => onDeleteTask(t.id)}
                        style={{ padding: "4px 6px" }}
                      >
                        <Trash2 size={12} />
                      </button>
                    </div>
                  </article>
                );
              })}
              {visibleTasksCount < tasks.length ? (
                <button
                  type="button"
                  className="zbTaskPopupMore"
                  onClick={() => setVisibleTasksCount((c) => Math.min(tasks.length, c + 10))}
                >
                  Showing {visibleTasksCount} of {tasks.length} · Scroll for more
                </button>
              ) : null}
            </div>
          )
        ) : null}
      </div>
    </div>
  );
}
