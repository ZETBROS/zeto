import { useEffect, useRef, useState } from "react";
import {
  AlertCircle,
  CalendarClock,
  Check,
  CheckCircle2,
  Circle,
  ListChecks,
  Loader2,
  Send,
  Target,
} from "lucide-react";
import type {
  AutomationItem,
  ExecutionMode,
  GoalItem,
  PlanItem,
  TaskItem,
  WorkItemInspectorRequest,
} from "../../types";

export function ChatAboveWorkBars({
  chatMode,
  goals,
  plans,
  tasks,
  automations,
  onOpenWorkItem,
  onApprovePlan,
  onRequestPlanChanges,
}: {
  readonly chatMode?: ExecutionMode;
  readonly goals: readonly GoalItem[];
  readonly plans: readonly PlanItem[];
  readonly tasks: readonly TaskItem[];
  readonly automations: readonly AutomationItem[];
  readonly onOpenWorkItem?: (kind: WorkItemInspectorRequest["kind"], id: string) => void;
  readonly onApprovePlan?: (plan: PlanItem) => void;
  readonly onRequestPlanChanges?: (plan: PlanItem, feedback: string) => void;
}) {
  const [tasksOpen, setTasksOpen] = useState(false);
  const [visibleTasksCount, setVisibleTasksCount] = useState(10);
  const [planDrafts, setPlanDrafts] = useState<Record<string, string>>({});
  const popupRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!tasksOpen) setVisibleTasksCount(10);
  }, [tasksOpen]);

  useEffect(() => {
    if (!tasksOpen) return;
    function onDown(e: MouseEvent) {
      if (popupRef.current && !popupRef.current.contains(e.target as Node)) {
        setTasksOpen(false);
      }
    }
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") setTasksOpen(false);
    }
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [tasksOpen]);

  const totalTasks = tasks.length;
  const doneTasks = tasks.filter((t) => t.status === "done").length;
  const showTaskPill = totalTasks > 0 && doneTasks < totalTasks;
  useEffect(() => {
    if (!showTaskPill && tasksOpen) setTasksOpen(false);
  }, [showTaskPill, tasksOpen]);
  const showGoalArmed = chatMode === "goal" && goals.length === 0;
  const showPlanArmed = chatMode === "plan" && plans.length === 0;
  if (
    !showGoalArmed &&
    !showPlanArmed &&
    goals.length === 0 &&
    plans.length === 0 &&
    !showTaskPill &&
    automations.length === 0
  ) {
    return null;
  }

  const ringR = 6.5;
  const ringC = 2 * Math.PI * ringR;
  const ringFrac = totalTasks > 0 ? Math.min(1, doneTasks / totalTasks) : 0;
  const ringOffset = ringC * (1 - ringFrac);

  const leadingTaskNum = (title: string): number | null => {
    const m = /^\s*(?:task\s+)?(\d+)\s*[:.)\-–—]/i.exec(title);
    return m ? Number(m[1]) : null;
  };
  const sortedTasks = [...tasks].sort((a, b) => {
    const aDone = a.status === "done" ? 1 : 0;
    const bDone = b.status === "done" ? 1 : 0;
    if (aDone !== bDone) return aDone - bDone;
    const na = leadingTaskNum(a.title);
    const nb = leadingTaskNum(b.title);
    if (na !== null && nb !== null) return na !== nb ? na - nb : a.title.localeCompare(b.title);
    if (na !== null) return -1;
    if (nb !== null) return 1;
    const ca = a.createdAt || "";
    const cb = b.createdAt || "";
    if (ca && cb && ca !== cb) return ca.localeCompare(cb);
    return a.title.localeCompare(b.title);
  });

  return (
    <div className="zbChatWorkBar" aria-label="Active chat goals, tasks, plans, and schedules">
      {showGoalArmed ? (
        <div
          className="zbChatWorkChip zbChatWorkChip--goal zbChatWorkChip--armed"
          title="Goal mode is on — sending your message will create and track this goal"
        >
          <Target size={13} className="zbChatWorkChipIcon" />
          <span className="zbChatWorkChipLabel">Goal · On</span>
          <span className="zbChatWorkChipMeta">Send to start tracking</span>
        </div>
      ) : null}

      {showPlanArmed ? (
        <div
          className="zbChatWorkChip zbChatWorkChip--plan zbChatWorkChip--armed"
          title="Plan mode is on — edits and commands are blocked until you approve the draft plan"
        >
          <ListChecks size={13} className="zbChatWorkChipIcon" />
          <span className="zbChatWorkChipLabel">Plan · On</span>
          <span className="zbChatWorkChipMeta">Read-only until approved</span>
        </div>
      ) : null}

      {goals.map((g) => (
        <button
          key={g.id}
          type="button"
          className="zbChatWorkChip zbChatWorkChip--goal"
          title={`Open goal "${g.title}" in right panel`}
          onClick={() => onOpenWorkItem?.("goal", g.id)}
        >
          <Target size={13} className="zbChatWorkChipIcon" />
          <span className="zbChatWorkChipLabel">
            {g.status === "paused"
              ? "Goal · Paused"
              : g.iteration && g.maxIterations
                ? `Goal · ${g.iteration}/${g.maxIterations}`
                : "Goal · On"}
          </span>
          <span className="zbChatWorkChipTitle">{g.title}</span>
          {g.targetDate ? <span className="zbChatWorkChipMeta">{g.targetDate}</span> : null}
        </button>
      ))}

      {showTaskPill ? (
        <div className="zbTaskPillWrap" ref={popupRef}>
          <button
            type="button"
            className="zbChatWorkChip zbChatWorkChip--task"
            aria-expanded={tasksOpen}
            title={`${doneTasks} of ${totalTasks} done — click to view tasks`}
            onClick={() => setTasksOpen((v) => !v)}
          >
            <svg className="zbTaskRing" width="16" height="16" viewBox="0 0 18 18" aria-hidden="true">
              <circle className="zbTaskRingTrack" cx="9" cy="9" r={ringR} strokeWidth="2" fill="none" />
              <circle
                className="zbTaskRingFill"
                cx="9"
                cy="9"
                r={ringR}
                strokeWidth="2"
                fill="none"
                strokeDasharray={ringC}
                strokeDashoffset={ringOffset}
                strokeLinecap="round"
                transform="rotate(-90 9 9)"
              />
            </svg>
            <span className="zbChatWorkChipLabel">
              Tasks · {doneTasks}/{totalTasks}
            </span>
          </button>

          {tasksOpen ? (
            <div className="zbTaskPopup" role="dialog" aria-label="Chat tasks">
              <div className="zbTaskPopupHead" style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <svg className="zbTaskRing" width="14" height="14" viewBox="0 0 18 18" aria-hidden="true">
                  <circle className="zbTaskRingTrack" cx="9" cy="9" r={ringR} strokeWidth="2" fill="none" />
                  <circle
                    className="zbTaskRingFill"
                    cx="9"
                    cy="9"
                    r={ringR}
                    strokeWidth="2"
                    fill="none"
                    strokeDasharray={ringC}
                    strokeDashoffset={ringOffset}
                    strokeLinecap="round"
                    transform="rotate(-90 9 9)"
                  />
                </svg>
                <span>
                  Tasks · {doneTasks}/{totalTasks} done
                </span>
              </div>
              <div
                className="zbTaskPopupList"
                onScroll={(e) => {
                  const el = e.currentTarget;
                  if (
                    visibleTasksCount < sortedTasks.length &&
                    el.scrollHeight - el.scrollTop - el.clientHeight <= 48
                  ) {
                    setVisibleTasksCount((c) => Math.min(sortedTasks.length, c + 10));
                  }
                }}
              >
                {sortedTasks.slice(0, visibleTasksCount).map((t) => (
                  <button
                    key={t.id}
                    type="button"
                    className={`zbTaskPopupRow zbTaskPopupRow--${t.status}`}
                    onClick={() => {
                      setTasksOpen(false);
                      onOpenWorkItem?.("task", t.id);
                    }}
                  >
                    {t.status === "done" ? (
                      <CheckCircle2 size={13} style={{ color: "var(--ok)", flexShrink: 0 }} />
                    ) : t.status === "in_progress" ? (
                      <Loader2
                        size={13}
                        className="zbSpin"
                        style={{ color: "var(--accent)", flexShrink: 0 }}
                      />
                    ) : t.status === "blocked" ? (
                      <AlertCircle
                        size={13}
                        style={{ color: "var(--err, #ef4444)", flexShrink: 0 }}
                      />
                    ) : (
                      <Circle size={13} style={{ color: "var(--ink-muted)", flexShrink: 0 }} />
                    )}
                    <span className="zbTaskPopupTitle">{t.title}</span>
                    <span className="zbTaskPopupStatus">
                      {t.status === "done"
                        ? "Completed"
                        : t.status === "in_progress"
                          ? "Active"
                          : t.status === "blocked"
                            ? "Blocked"
                            : "To do"}
                    </span>
                  </button>
                ))}
                {visibleTasksCount < sortedTasks.length ? (
                  <button
                    type="button"
                    className="zbTaskPopupMore"
                    onClick={() => setVisibleTasksCount((c) => Math.min(sortedTasks.length, c + 10))}
                  >
                    Showing {visibleTasksCount} of {sortedTasks.length} · Scroll for more
                  </button>
                ) : null}
              </div>
            </div>
          ) : null}
        </div>
      ) : null}

      {automations.map((a) => (
        <button
          key={a.id}
          type="button"
          className="zbChatWorkChip zbChatWorkChip--schedule"
          title={`Open ${a.kind === "timer" ? "timer" : "schedule"} "${a.name}" in right panel`}
          onClick={() => onOpenWorkItem?.("schedule", a.id)}
        >
          <CalendarClock size={13} className="zbChatWorkChipIcon" />
          <span className="zbChatWorkChipLabel">{a.kind === "timer" ? "Timer" : "Schedule"}</span>
          <span className="zbChatWorkChipTitle">{a.name}</span>
          <span className="zbChatWorkChipMeta">{a.schedule}</span>
        </button>
      ))}

      {plans.map((p) => {
        const draftFeedback = planDrafts[p.id] ?? "";
        const sendFeedback = () => {
          const t = draftFeedback.trim();
          if (!t || !onRequestPlanChanges) return;
          onRequestPlanChanges(p, t);
          setPlanDrafts((prev) => ({ ...prev, [p.id]: "" }));
        };
        return (
          <div
            key={p.id}
            className={`zbChatPlanCard${p.status === "draft" ? " zbChatPlanCard--draft" : ""}`}
            style={p.status === "draft" ? { flexDirection: "column", alignItems: "stretch", gap: 6 } : undefined}
          >
            <div style={{ display: "flex", alignItems: "center", gap: 6, width: "100%" }}>
              <button
                type="button"
                className="zbChatPlanCardMain"
                title={`Open plan "${p.title}" in right panel`}
                onClick={() => onOpenWorkItem?.("plan", p.id)}
              >
                <ListChecks size={13} className="zbChatWorkChipIcon" />
                <span className="zbChatWorkChipLabel">
                  {p.status === "draft" ? "Plan · Approval" : "Plan"}
                </span>
                <span className="zbChatWorkChipTitle">{p.title}</span>
              </button>
              {p.status === "draft" && onApprovePlan ? (
                <button
                  type="button"
                  className="zbChatPlanApproveBtn"
                  onClick={() => onApprovePlan(p)}
                >
                  <Check size={12} /> Approve
                </button>
              ) : null}
            </div>
            {p.status === "draft" && onRequestPlanChanges ? (
              <div style={{ display: "flex", gap: 6, width: "100%" }}>
                <input
                  type="text"
                  className="zbInput"
                  style={{ flex: 1, fontSize: 12, padding: "4px 8px", height: 28 }}
                  value={draftFeedback}
                  placeholder="Type what to change in this plan…"
                  onChange={(e) =>
                    setPlanDrafts((prev) => ({ ...prev, [p.id]: e.target.value }))
                  }
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && !e.shiftKey) {
                      e.preventDefault();
                      sendFeedback();
                    }
                  }}
                />
                <button
                  type="button"
                  className="zbBtn zbBtn--ghost"
                  style={{ padding: "3px 8px", fontSize: 11.5, display: "inline-flex", alignItems: "center", gap: 4, height: 28 }}
                  disabled={!draftFeedback.trim()}
                  onClick={sendFeedback}
                >
                  <Send size={11} /> Send
                </button>
              </div>
            ) : null}
          </div>
        );
      })}
    </div>
  );
}
