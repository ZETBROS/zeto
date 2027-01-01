import { useEffect, useMemo, useRef, useState } from "react";
import {
  Archive,
  Bot,
  Brain,
  CalendarClock,
  CalendarDays,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Circle,
  CircleDot,
  Clock,
  Eraser,
  LayoutGrid,
  ListTodo,
  Loader2,
  PanelRightClose,
  Pencil,
  PictureInPicture2,
  Settings,
  Trash2,
  X,
} from "lucide-react";
import type {
  AssistantProfile,
  AutomationItem,
  ChatItem,
  GoalItem,
  HeadStateCard,
  MemoryEntry,
  SubAgentRecord,
  TaskItem,
} from "../types";
import { computeMaOrbStatus } from "../lib/maOrb";

type FocusFilter = "all" | "schedules" | "agents" | "tasks" | "memory";
type CoreMemoryTier = "user_profile" | "preference" | "episodic";

const MEMORY_TIER_META: readonly (readonly [CoreMemoryTier, string, string])[] = [
  [
    "user_profile",
    "Profile",
    "Identity & background: name, pronouns, location, timezone, languages, role, company, family/pets, devices, and long-term skills. Shared with new chats by default.",
  ],
  [
    "preference",
    "Preference",
    "How you like things & likes/dislikes: tone, formatting, coding stack, workflow rules, standing always/never rules, and food/media/hobby preferences. Shared with new chats by default.",
  ],
  [
    "episodic",
    "Episodic",
    "Time-bound context: ongoing projects, events, milestones, decisions, trips, deadlines, and notable past experiences. Belongs strictly to the Main Assistant (never shared with chats or Groupies).",
  ],
];

interface AgentPanelEntry {
  readonly id: string;
  readonly name: string;
  readonly emoji: string;
  readonly status: "running" | "done" | "stopped" | "error";
  readonly modelId: string;
  readonly summary: string;
  readonly timeLabel: string;
  readonly chatId: string | null;
  readonly isBuiltin: boolean;
}

function formatScheduleWhen(fireAtMs: number | undefined, nowMs: number, fallback: string): string {
  if (!fireAtMs || !Number.isFinite(fireAtMs)) return fallback;
  const diffSec = Math.round((fireAtMs - nowMs) / 1000);
  if (diffSec <= 0) return "Now";
  if (diffSec < 60) return `in ${diffSec}s`;
  const diffMin = Math.round(diffSec / 60);
  if (diffMin < 60) return `in ${diffMin} min`;
  const target = new Date(fireAtMs);
  const now = new Date(nowMs);
  const sameDay =
    target.getFullYear() === now.getFullYear() &&
    target.getMonth() === now.getMonth() &&
    target.getDate() === now.getDate();
  const t = target.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  if (sameDay) return `Today ${t}`;
  const tomorrow = new Date(nowMs + 86_400_000);
  const isTomorrow =
    target.getFullYear() === tomorrow.getFullYear() &&
    target.getMonth() === tomorrow.getMonth() &&
    target.getDate() === tomorrow.getDate();
  if (isTomorrow) return `Tomorrow ${t}`;
  return `${target.toLocaleDateString([], { month: "short", day: "numeric" })} ${t}`;
}

export function AssistantRightPanel({
  width,
  assistant,
  backendOnline,
  assistantSending,
  voiceListening = false,
  automations,
  chats,
  tasks,
  goals,
  headState,
  hasHeadState = false,
  memories,
  onClose,
  onOpenSettings,
  onUpdateAssistant,
  onRequestEraseAssistantContext,
  onOpenAgentChat,
  onPopoutAgentChat,
  onArchiveAgentChat,
  onOpenAutomations,
  onDeleteMemory,
  onEditMemory,
}: {
  readonly width: number;
  readonly assistant: AssistantProfile;
  readonly backendOnline: boolean;
  readonly assistantSending: boolean;
  readonly voiceListening?: boolean;
  readonly automations: readonly AutomationItem[];
  readonly chats: readonly ChatItem[];
  readonly tasks: readonly TaskItem[];
  readonly goals: readonly GoalItem[];
  readonly headState: HeadStateCard;
  readonly hasHeadState?: boolean;
  readonly memories: readonly MemoryEntry[];
  readonly onClose: () => void;
  readonly onOpenSettings: () => void;
  readonly onUpdateAssistant?: (patch: Partial<Omit<AssistantProfile, "messages">>) => void;
  readonly onRequestEraseAssistantContext?: () => void;
  readonly onOpenAgentChat: (subAgentId: string, name: string, chatId?: string | null) => void;
  readonly onPopoutAgentChat: (chatId: string, name: string, emoji?: string) => void;
  readonly onArchiveAgentChat: (chatId: string) => void;
  readonly onOpenAutomations: () => void;
  readonly onDeleteMemory: (memoryId: string) => void;
  readonly onEditMemory: (tier: CoreMemoryTier, instruction: string) => Promise<string>;
}) {
  const [filter, setFilter] = useState<FocusFilter>("all");
  const [schedulesOpen, setSchedulesOpen] = useState(true);
  const [showAllSchedules, setShowAllSchedules] = useState(false);
  const [agentsOpen, setAgentsOpen] = useState(true);
  const [tasksOpen, setTasksOpen] = useState(true);
  const [memoryOpen, setMemoryOpen] = useState(true);
  const [activeMemTier, setActiveMemTier] = useState<CoreMemoryTier | null>(null);
  const [editMemOpen, setEditMemOpen] = useState(false);
  const [editMemTier, setEditMemTier] = useState<CoreMemoryTier | null>(null);
  const [editMemInstruction, setEditMemInstruction] = useState("");
  const [editMemBusy, setEditMemBusy] = useState(false);
  const [editMemNotice, setEditMemNotice] = useState<string | null>(null);
  const [editingName, setEditingName] = useState(false);
  const [nameDraft, setNameDraft] = useState(assistant.name || "Zeto");
  const nameInputRef = useRef<HTMLInputElement>(null);
  const [nowMs, setNowMs] = useState(() => Date.now());

  useEffect(() => {
    if (!editingName) {
      setNameDraft(assistant.name || "Zeto");
    }
  }, [assistant.name, editingName]);

  useEffect(() => {
    if (editingName) {
      nameInputRef.current?.focus();
      nameInputRef.current?.select();
    }
  }, [editingName]);

  function commitNameEdit() {
    const cleaned = nameDraft.trim();
    if (cleaned && cleaned !== (assistant.name || "Zeto")) {
      onUpdateAssistant?.({ name: cleaned });
    } else {
      setNameDraft(assistant.name || "Zeto");
    }
    setEditingName(false);
  }

  const activeSchedules = useMemo(() => {
    return automations
      .filter((a) => {
        if (!a.enabled) return false;
        if ((a.kind === "timer" || a.oneShot) && a.status === "fired") return false;
        return true;
      })
      .sort((a, b) => {
        const af = a.fireAtMs ?? Number.MAX_SAFE_INTEGER;
        const bf = b.fireAtMs ?? Number.MAX_SAFE_INTEGER;
        if (af !== bf) return af - bf;
        return a.name.localeCompare(b.name);
      });
  }, [automations]);

  const hasLiveTimer = useMemo(
    () => activeSchedules.some((a) => typeof a.fireAtMs === "number" && a.fireAtMs > 0),
    [activeSchedules],
  );

  useEffect(() => {
    if (!hasLiveTimer) return;
    setNowMs(Date.now());
    const id = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [hasLiveTimer]);

  const agentEntries = useMemo<readonly AgentPanelEntry[]>(() => {
    const subByChatId = new Map<string, SubAgentRecord>();
    const subByAgentId = new Map<string, SubAgentRecord>();
    for (const m of assistant.messages) {
      for (const sa of m.subAgents ?? []) {
        if (sa.chatId) subByChatId.set(sa.chatId, sa);
        subByAgentId.set(sa.id.toLowerCase(), sa);
      }
    }
    const entries: AgentPanelEntry[] = [];
    for (const c of chats) {
      if (!(c.isAgentChat || c.id.startsWith("agent-")) || c.archived) continue;
      const sa =
        subByChatId.get(c.id) ??
        (c.agentId ? subByAgentId.get(c.agentId.toLowerCase()) : undefined);
      const isRunning = c.status === "running" || (sa?.status === "running" && sa.chatId === c.id);
      const status: AgentPanelEntry["status"] = isRunning
        ? "running"
        : sa?.status === "error"
          ? "error"
          : sa?.status === "stopped"
            ? "stopped"
            : "done";
      const lastReply =
        [...c.messages]
          .reverse()
          .find((m) => m.role !== "user" && m.text.trim())
          ?.text.trim() || c.lastMessagePreview?.trim();
      const summary = isRunning
        ? "Working on task…"
        : sa?.compactSummary?.summary?.trim() ||
          (status === "error"
            ? sa?.error?.trim() || "Failed"
            : status === "stopped"
              ? "Stopped"
              : lastReply?.slice(0, 140) || sa?.reply?.trim().slice(0, 140) || "Ready");
      entries.push({
        id: c.agentId || sa?.id || c.id,
        name: c.title || c.agentName || sa?.name || c.id,
        emoji: c.agentEmoji?.trim() || sa?.emoji?.trim() || "",
        status,
        modelId: c.modelId || sa?.modelId || "",
        summary,
        timeLabel: sa?.finishedAt || sa?.startedAt || c.updatedAgo || "",
        chatId: c.id,
        isBuiltin: Boolean(c.isBuiltinAgent),
      });
    }
    return entries.sort((a, b) => {
      if (a.status === "running" && b.status !== "running") return -1;
      if (b.status === "running" && a.status !== "running") return 1;
      return 0;
    });
  }, [assistant.messages, chats]);

  const taskRows = useMemo(() => {
    const rows: {
      readonly key: string;
      readonly title: string;
      readonly note: string;
      readonly tag: string;
      readonly state: "done" | "active" | "pending";
    }[] = [];

    for (let i = 0; i < headState.checklist.length; i++) {
      const item = headState.checklist[i];
      if (!item.text.trim()) continue;
      rows.push({
        key: `chk-${i}`,
        title: item.text.trim(),
        note: "",
        tag: item.status === "active" ? "In progress" : item.status === "done" ? "Done" : "",
        state: item.status,
      });
    }
    for (const t of tasks) {
      rows.push({
        key: `task-${t.id}`,
        title: t.title,
        note: t.description?.trim() || "",
        tag: t.dueDate || (t.priority === "high" ? "High priority" : ""),
        state: t.status === "done" ? "done" : t.status === "in_progress" ? "active" : "pending",
      });
    }
    for (const g of goals) {
      if (g.status === "completed") continue;
      rows.push({
        key: `goal-${g.id}`,
        title: g.title,
        note: g.description?.trim() || "",
        tag: g.targetDate || "Goal",
        state: g.status === "active" ? "active" : "pending",
      });
    }
    return rows;
  }, [headState, tasks, goals]);

  const runningCount = agentEntries.filter((a) => a.status === "running").length;
  const openTasksCount = taskRows.filter((t) => t.state !== "done").length;

  const orb = useMemo(
    () =>
      computeMaOrbStatus({
        assistant,
        chats,
        backendOnline,
        assistantSending,
        voiceListening,
      }),
    [assistant, chats, backendOnline, assistantSending, voiceListening],
  );

  const showSchedules = filter === "all" || filter === "schedules";
  const showAgents = filter === "all" || filter === "agents";
  const showTasks = filter === "all" || filter === "tasks";
  const showMemory = filter === "all" || filter === "memory";

  const activeTierMemories = useMemo(
    () => (activeMemTier ? memories.filter((m) => m.tier === activeMemTier) : []),
    [activeMemTier, memories],
  );

  function handleSelectMemoryTab() {
    setFilter((cur) => {
      if (cur === "memory") return "all";
      if (!activeMemTier) {
        const firstPopulated =
          MEMORY_TIER_META.find(([id]) => memories.some((m) => m.tier === id))?.[0] ??
          "user_profile";
        setActiveMemTier(firstPopulated);
      }
      setMemoryOpen(true);
      return "memory";
    });
  }

  async function submitMemoryEdit() {
    if (!editMemTier || !editMemInstruction.trim() || editMemBusy) return;
    setEditMemBusy(true);
    try {
      const msg = await onEditMemory(editMemTier, editMemInstruction.trim());
      setActiveMemTier(editMemTier);
      setEditMemNotice(msg);
      setEditMemInstruction("");
      setEditMemOpen(false);
    } finally {
      setEditMemBusy(false);
    }
  }

  const visibleSchedules =
    filter === "schedules" || showAllSchedules ? activeSchedules : activeSchedules.slice(0, 3);

  const canErase = !assistantSending && (assistant.messages.length > 0 || hasHeadState);

  return (
    <aside
      className="zbRightPane zbPaPane"
      style={{ width }}
      aria-label={`${assistant.name || "Zeto"} overview`}
    >
      {/* Borderless top-right quiet utility icons (Settings, Edit/Erase, Collapse) */}
      <div className="zbPaHeaderRow">
        <button
          type="button"
          className="zbPaCloseBtn"
          title="Assistant settings (Name, Instructions, Model, Reasoning)"
          aria-label="Assistant settings"
          onClick={onOpenSettings}
        >
          <Settings size={14.5} />
        </button>
        {onRequestEraseAssistantContext ? (
          <button
            type="button"
            className="zbPaCloseBtn"
            title="Erase assistant context (keeps memories)"
            aria-label="Erase assistant context"
            disabled={!canErase}
            onClick={onRequestEraseAssistantContext}
          >
            <Eraser size={14} />
          </button>
        ) : null}
        <button
          type="button"
          className="zbPaCloseBtn"
          title="Collapse panel (Ctrl+J)"
          aria-label="Collapse right panel"
          onClick={onClose}
        >
          <PanelRightClose size={15} />
        </button>
      </div>

      {/* Frameless Zeto MA mirror (reflects main Zeto's live state & animation, larger) */}
      <div className={`zbPaIdentity zbMaOrbStage--${orb.state}`}>
        <div className="zbPaOrbMirror" aria-hidden="true">
          <span className="zbMaOrbHalo" />
          <span className="zbMaOrbPulseRing" />
          <span className="zbMaOrbRing">
            <span className="zbMaOrbGlyph" />
          </span>
        </div>
        {editingName ? (
          <div className="zbPaNameEdit">
            <input
              ref={nameInputRef}
              type="text"
              className="zbPaNameInput"
              value={nameDraft}
              maxLength={40}
              aria-label="Assistant name"
              onChange={(e) => setNameDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  commitNameEdit();
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  setNameDraft(assistant.name || "Zeto");
                  setEditingName(false);
                }
              }}
            />
            <button
              type="button"
              className="zbPaNameEditBtn"
              title="Save name"
              aria-label="Save name"
              onClick={commitNameEdit}
            >
              <Check size={13} />
            </button>
            <button
              type="button"
              className="zbPaNameEditBtn"
              title="Cancel"
              aria-label="Cancel rename"
              onClick={() => {
                setNameDraft(assistant.name || "Zeto");
                setEditingName(false);
              }}
            >
              <X size={13} />
            </button>
          </div>
        ) : (
          <div className="zbPaNameRow">
            <span className="zbPaName">{assistant.name || "Zeto"}</span>
            {onUpdateAssistant ? (
              <button
                type="button"
                className="zbPaEditBtn"
                title="Edit assistant name"
                aria-label="Edit assistant name"
                onClick={() => setEditingName(true)}
              >
                <Pencil size={12.5} />
              </button>
            ) : null}
          </div>
        )}
        <div className="zbPaStatus" role="status" aria-live="polite">
          <span className="zbPaStatusDot" aria-hidden="true" />
          <span className="zbPaStatusLabel">{orb.panelStatusLabel}</span>
        </div>
      </div>

      {/* Wide uniform-accent 5-icon filter strip (All, Schedules, Agents, Tasks, Memory) */}
      <div className="zbPaTopStrip zbPaTopStrip--center">
        <nav className="zbPaTabs" aria-label="Filter assistant sections">
          <button
            type="button"
            className={`zbPaTab${filter === "all" ? " zbPaTab--active" : ""}`}
            aria-current={filter === "all" ? "page" : undefined}
            title="All"
            aria-label="Show all"
            onClick={() => setFilter("all")}
          >
            <LayoutGrid size={18} />
          </button>
          <button
            type="button"
            className={`zbPaTab${filter === "schedules" ? " zbPaTab--active" : ""}`}
            aria-current={filter === "schedules" ? "page" : undefined}
            title={`Schedules (${activeSchedules.length})`}
            aria-label={`Schedules (${activeSchedules.length})`}
            onClick={() => setFilter((c) => (c === "schedules" ? "all" : "schedules"))}
          >
            <CalendarClock size={18} />
            {activeSchedules.length > 0 ? (
              <span className="zbPaTabCount">{activeSchedules.length}</span>
            ) : null}
          </button>
          <button
            type="button"
            className={`zbPaTab${filter === "agents" ? " zbPaTab--active" : ""}`}
            aria-current={filter === "agents" ? "page" : undefined}
            title={`Agents (${agentEntries.length})`}
            aria-label={`Agents (${agentEntries.length})`}
            onClick={() => setFilter((c) => (c === "agents" ? "all" : "agents"))}
          >
            <Bot size={18} />
            {agentEntries.length > 0 ? (
              <span className={`zbPaTabCount${runningCount > 0 ? " zbPaTabCount--live" : ""}`}>
                {agentEntries.length}
              </span>
            ) : null}
          </button>
          <button
            type="button"
            className={`zbPaTab${filter === "tasks" ? " zbPaTab--active" : ""}`}
            aria-current={filter === "tasks" ? "page" : undefined}
            title={`Tasks (${openTasksCount})`}
            aria-label={`Tasks (${openTasksCount})`}
            onClick={() => setFilter((c) => (c === "tasks" ? "all" : "tasks"))}
          >
            <ListTodo size={18} />
            {openTasksCount > 0 ? <span className="zbPaTabCount">{openTasksCount}</span> : null}
          </button>
          <button
            type="button"
            className={`zbPaTab${filter === "memory" ? " zbPaTab--active" : ""}`}
            aria-current={filter === "memory" ? "page" : undefined}
            title={`Memory (${memories.length})`}
            aria-label={`Memory (${memories.length})`}
            onClick={handleSelectMemoryTab}
          >
            <Brain size={18} />
            {memories.length > 0 ? <span className="zbPaTabCount">{memories.length}</span> : null}
          </button>
        </nav>
      </div>

      <div className="zbPaScroll">
        {/* SCHEDULES & TIMERS */}
        {showSchedules ? (
          <section className="zbPaSection" aria-label="Schedules">
            <button
              type="button"
              className="zbPaSecHead"
              aria-expanded={schedulesOpen}
              onClick={() => setSchedulesOpen((v) => !v)}
            >
              <span className="zbPaSecTitle">{activeSchedules.length} scheduled</span>
              <span className="zbPaSecChevron" aria-hidden="true">
                {schedulesOpen ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
              </span>
            </button>

            {schedulesOpen ? (
              activeSchedules.length === 0 ? (
                <div className="zbPaEmpty">No timers or schedules yet</div>
              ) : (
                <div className="zbPaList">
                  {visibleSchedules.map((item) => {
                    const isTimer = item.kind === "timer" || item.oneShot;
                    const when = isTimer
                      ? formatScheduleWhen(item.fireAtMs, nowMs, item.schedule || "Soon")
                      : formatScheduleWhen(item.fireAtMs, nowMs, item.schedule || "Recurring");
                    const meta = isTimer
                      ? "Timer"
                      : item.summary?.trim() || "Recurring";
                    return (
                      <button
                        key={item.id}
                        type="button"
                        className="zbPaRow"
                        title={item.alertMessage?.trim() || item.prompt?.trim() || item.name}
                        onClick={onOpenAutomations}
                      >
                        <span
                          className={`zbPaTile zbPaTile--${isTimer ? "amber" : "teal"}`}
                          aria-hidden="true"
                        >
                          {isTimer ? <Clock size={15} /> : <CalendarDays size={15} />}
                        </span>
                        <span className="zbPaRowText">
                          <span className="zbPaRowTitle">{item.name}</span>
                          <span className="zbPaRowSub">{when}</span>
                          <span className="zbPaRowMeta">{meta}</span>
                        </span>
                      </button>
                    );
                  })}
                  {filter === "all" && activeSchedules.length > 3 ? (
                    <button
                      type="button"
                      className="zbPaMoreBtn"
                      onClick={() => setShowAllSchedules((v) => !v)}
                    >
                      {showAllSchedules ? "Show less" : `Show all (${activeSchedules.length})`}
                    </button>
                  ) : null}
                </div>
              )
            ) : null}
          </section>
        ) : null}

        {/* AGENTS */}
        {showAgents ? (
          <section className="zbPaSection" aria-label="Agents">
            <button
              type="button"
              className="zbPaSecHead"
              aria-expanded={agentsOpen}
              onClick={() => setAgentsOpen((v) => !v)}
            >
              <span className="zbPaSecTitleWrap">
                <span className="zbPaSecTitle">Agents</span>
                {runningCount > 0 ? (
                  <span className="zbPaSecLive">
                    <span className="zbPaSecLiveDot" aria-hidden="true" />
                    {runningCount} working
                  </span>
                ) : null}
              </span>
              <span className="zbPaSecChevron" aria-hidden="true">
                {agentsOpen ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
              </span>
            </button>

            {agentsOpen ? (
              agentEntries.length === 0 ? (
                <div className="zbPaEmpty">No agents yet</div>
              ) : (
                <div className="zbPaList">
                  {agentEntries.map((ag) => {
                    const isRunning = ag.status === "running";
                    const tileTone =
                      ag.status === "error"
                        ? "rose"
                        : ag.status === "stopped"
                          ? "muted"
                          : isRunning
                            ? "violet zbPaTile--pulse"
                            : "violet";
                    const meta = [ag.modelId, ag.timeLabel].filter(Boolean).join(" · ");
                    return (
                      <div
                        key={ag.id}
                        className="zbPaRowWrap"
                        onContextMenu={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                        }}
                      >
                        <button
                          type="button"
                          className="zbPaRow"
                          title={ag.chatId ? `Open ${ag.name} chat` : ag.id}
                          onContextMenu={(e) => {
                            e.preventDefault();
                            e.stopPropagation();
                          }}
                          onClick={() => onOpenAgentChat(ag.id, ag.name, ag.chatId)}
                        >
                          <span
                            className={`zbPaTile${ag.emoji ? " zbPaTile--emoji" : ` zbPaTile--${tileTone}`}`}
                            aria-hidden="true"
                          >
                            {ag.emoji ? (
                              <span className="zbAgentEmoji zbAgentEmoji--tile">{ag.emoji}</span>
                            ) : isRunning ? (
                              <Loader2 size={15} className="zbSpin" />
                            ) : (
                              <Bot size={15} />
                            )}
                          </span>
                          <span className="zbPaRowText">
                            <span className="zbPaRowTitle">{ag.name}</span>
                            <span className="zbPaRowSub zbPaRowSub--clamp">{ag.summary}</span>
                            {meta ? <span className="zbPaRowMeta">{meta}</span> : null}
                          </span>
                        </button>
                        {ag.chatId ? (
                          <div
                            className="zbPaHoverActions"
                            onContextMenu={(e) => {
                              e.preventDefault();
                              e.stopPropagation();
                            }}
                          >
                            <button
                              type="button"
                              className="zbPaPopoutBtn"
                              title={`Pop out ${ag.name}`}
                              aria-label={`Pop out ${ag.name}`}
                              onContextMenu={(e) => {
                                e.preventDefault();
                                e.stopPropagation();
                              }}
                              onClick={(e) => {
                                e.stopPropagation();
                                onPopoutAgentChat(ag.chatId!, ag.name, ag.emoji);
                              }}
                            >
                              <PictureInPicture2 size={13} />
                            </button>
                            {!ag.isBuiltin ? (
                              <button
                                type="button"
                                className="zbPaPopoutBtn"
                                title={`Archive ${ag.name}`}
                                aria-label={`Archive ${ag.name}`}
                                onContextMenu={(e) => {
                                  e.preventDefault();
                                  e.stopPropagation();
                                }}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  onArchiveAgentChat(ag.chatId!);
                                }}
                              >
                                <Archive size={13} />
                              </button>
                            ) : null}
                          </div>
                        ) : null}
                      </div>
                    );
                  })}
                </div>
              )
            ) : null}
          </section>
        ) : null}

        {/* TASKS */}
        {showTasks ? (
          <section className="zbPaSection" aria-label="Tasks">
            <button
              type="button"
              className="zbPaSecHead"
              aria-expanded={tasksOpen}
              onClick={() => setTasksOpen((v) => !v)}
            >
              <span className="zbPaSecTitle">Tasks</span>
              <span className="zbPaSecChevron" aria-hidden="true">
                {tasksOpen ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
              </span>
            </button>

            {tasksOpen ? (
              <>
                {headState.northStar.trim() ? (
                  <p className="zbPaNorthStar">{headState.northStar.trim()}</p>
                ) : null}
                {taskRows.length === 0 ? (
                  <div className="zbPaEmpty">No tracked tasks</div>
                ) : (
                  <div className="zbPaList">
                    {taskRows.map((row) => {
                      const tileTone =
                        row.state === "done"
                          ? "emerald"
                          : row.state === "active"
                            ? "teal"
                            : "muted";
                      return (
                        <button
                          key={row.key}
                          type="button"
                          className={`zbPaRow${row.state === "done" ? " zbPaRow--done" : ""}`}
                          onClick={onOpenAutomations}
                        >
                          <span className={`zbPaTile zbPaTile--${tileTone}`} aria-hidden="true">
                            {row.state === "done" ? (
                              <CheckCircle2 size={15} />
                            ) : row.state === "active" ? (
                              <CircleDot size={15} />
                            ) : (
                              <Circle size={15} />
                            )}
                          </span>
                          <span className="zbPaRowText">
                            <span className="zbPaRowTitle">{row.title}</span>
                            {row.note ? (
                              <span className="zbPaRowSub zbPaRowSub--clamp">{row.note}</span>
                            ) : null}
                            {row.tag ? <span className="zbPaRowMeta">{row.tag}</span> : null}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </>
            ) : null}
          </section>
        ) : null}

        {/* MEMORY */}
        {showMemory ? (
          <section className="zbPaSection" aria-label="Memory">
            <button
              type="button"
              className="zbPaSecHead"
              aria-expanded={filter === "memory" || memoryOpen}
              onClick={() => {
                if (filter === "memory") return;
                setMemoryOpen((v) => !v);
              }}
            >
              <span className="zbPaSecTitle">
                {memories.length > 0 ? `Memory (${memories.length})` : "Memory"}
              </span>
              {filter !== "memory" ? (
                <span className="zbPaSecChevron" aria-hidden="true">
                  {memoryOpen ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
                </span>
              ) : null}
            </button>

            {filter === "memory" || memoryOpen ? (
              <div className="zbPaMemWrap">
                <div className="zbMemTierGrid zbPaMemTierGrid" role="group" aria-label="Memory categories">
                  {MEMORY_TIER_META.map(([id, label, tip]) => {
                    const isOpen = activeMemTier === id;
                    const count = memories.filter((m) => m.tier === id).length;
                    return (
                      <button
                        key={id}
                        type="button"
                        title={tip}
                        aria-expanded={isOpen}
                        className={`zbMemTierBtn${isOpen ? " zbMemTierBtn--active" : ""}`}
                        onClick={() => setActiveMemTier((prev) => (prev === id ? null : id))}
                      >
                        <span>{count > 0 ? `${label} (${count})` : label}</span>
                      </button>
                    );
                  })}
                </div>

                <p className="zbPaMemHelp">
                  Profile &amp; Preference are shared with normal chats &amp; default Groupies. Episodic belongs only to the Main Assistant (each Groupie starts its own fresh Episodic). Sub-agents never receive memory.
                </p>

                {activeMemTier ? (
                  <div
                    className={`zbWholeMemoryBox zbPaWholeMemoryBox${filter === "memory" ? " zbPaWholeMemoryBox--full" : ""}`}
                    aria-label="Full memory view"
                  >
                    <p className="zbMemTierDesc">
                      {MEMORY_TIER_META.find(([id]) => id === activeMemTier)?.[2]}
                    </p>
                    {activeTierMemories.length === 0 ? (
                      <p className="zbMuted" style={{ margin: 0, fontSize: 12 }}>
                        No{" "}
                        {MEMORY_TIER_META.find(([id]) => id === activeMemTier)?.[1]}{" "}
                        memory recorded yet.
                      </p>
                    ) : (
                      activeTierMemories.map((m) => (
                        <div key={m.id} className="zbWholeMemoryEntry">
                          <div className="zbWholeMemoryEntryHead">
                            <strong>{m.title}</strong>
                            <button
                              type="button"
                              className="zbRowActionBtn"
                              style={{ width: 22, height: 22 }}
                              title="Delete memory"
                              aria-label={`Delete memory ${m.title}`}
                              onClick={() => onDeleteMemory(m.id)}
                            >
                              <Trash2 size={11.5} />
                            </button>
                          </div>
                          <p>{m.content}</p>
                        </div>
                      ))
                    )}
                  </div>
                ) : null}

                {editMemNotice ? <div className="zbMemEditNotice">{editMemNotice}</div> : null}

                {!editMemOpen ? (
                  <div className="zbPaMemActions">
                    <button
                      type="button"
                      className="zbBtn"
                      style={{ fontSize: 12, padding: "5px 10px" }}
                      onClick={() => {
                        setEditMemOpen(true);
                        setEditMemTier(activeMemTier ?? "preference");
                        setEditMemInstruction("");
                        setEditMemNotice(null);
                      }}
                    >
                      <Pencil size={12.5} />
                      <span>Edit memory</span>
                    </button>
                  </div>
                ) : (
                  <div className="zbAgentMemEditor">
                    <div className="zbAgentMemStepLabel">1. Select memory tier</div>
                    <div
                      className="zbMemTierGrid zbPaMemTierGrid"
                      role="radiogroup"
                      aria-label="Select memory to edit"
                    >
                      {MEMORY_TIER_META.map(([id, label]) => (
                        <button
                          key={id}
                          type="button"
                          role="radio"
                          aria-checked={editMemTier === id}
                          className={`zbMemTierBtn${editMemTier === id ? " zbMemTierBtn--active" : ""}`}
                          onClick={() => setEditMemTier(id)}
                        >
                          <span>{label}</span>
                        </button>
                      ))}
                    </div>

                    {editMemTier ? (
                      <>
                        <div className="zbAgentMemStepLabel">
                          2. Tell {assistant.name || "Zeto"} what to change
                        </div>
                        <textarea
                          className="zbEditGroupieTextarea"
                          style={{ minHeight: 64, fontSize: 12.5 }}
                          autoFocus
                          placeholder="e.g., Remember I prefer concise TypeScript, or remove dark mode note…"
                          value={editMemInstruction}
                          onChange={(e) => setEditMemInstruction(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter" && !e.shiftKey) {
                              e.preventDefault();
                              void submitMemoryEdit();
                            }
                          }}
                        />
                      </>
                    ) : null}

                    <div style={{ display: "flex", justifyContent: "flex-end", gap: 6 }}>
                      <button
                        type="button"
                        className="zbBtn"
                        style={{ fontSize: 12, padding: "4px 9px" }}
                        onClick={() => {
                          setEditMemOpen(false);
                          setEditMemInstruction("");
                        }}
                      >
                        Cancel
                      </button>
                      <button
                        type="button"
                        className="zbBtn zbBtn--primary"
                        style={{ fontSize: 12, padding: "4px 9px" }}
                        disabled={!editMemTier || !editMemInstruction.trim() || editMemBusy}
                        onClick={() => {
                          void submitMemoryEdit();
                        }}
                      >
                        {editMemBusy ? <Loader2 size={12} className="zbSpinIcon" /> : null}
                        <span>Apply edit</span>
                      </button>
                    </div>
                  </div>
                )}
              </div>
            ) : null}
          </section>
        ) : null}
      </div>
    </aside>
  );
}
