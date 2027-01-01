import { useCallback, useEffect, useMemo, useState } from "react";
import {
  AlertCircle,
  Ban,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  LayoutGrid,
  Link2,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  Trash2,
  User,
  X,
} from "lucide-react";
import { apiFetch } from "../../lib/api/apiClient";
import { CustomSelect } from "../CustomSelect";
import "../../styles/kanban.css";

export type KanbanColumnId =
  | "backlog"
  | "todo"
  | "in_progress"
  | "review"
  | "done"
  | "blocked";

export type KanbanPriority = "low" | "medium" | "high" | "critical";

export interface KanbanCardItem {
  readonly id: string;
  readonly title: string;
  readonly description: string;
  readonly column: KanbanColumnId;
  readonly priority: KanbanPriority;
  readonly assigneeNodeId: string | null;
  readonly assigneeLabel: string | null;
  readonly createdBy: string;
  readonly dependsOn: readonly string[];
  readonly orgTaskId: string | null;
  readonly createdAt: string;
  readonly updatedAt: string;
}

export interface KanbanBoardViewProps {
  readonly backendOnline: boolean;
  readonly onNotify?: (message: string, tone?: "info" | "ok" | "warn" | "err") => void;
}

interface ColumnDef {
  readonly id: KanbanColumnId;
  readonly label: string;
  readonly emptyHint: string;
  readonly left?: KanbanColumnId;
  readonly right?: KanbanColumnId;
}

const COLUMNS: readonly ColumnDef[] = [
  {
    id: "backlog",
    label: "Backlog",
    emptyHint: "Future work queued for triage.",
    right: "todo",
  },
  {
    id: "todo",
    label: "Todo",
    emptyHint: "Ready for an employee to pick up.",
    left: "backlog",
    right: "in_progress",
  },
  {
    id: "in_progress",
    label: "In Progress",
    emptyHint: "Currently being worked on.",
    left: "todo",
    right: "review",
  },
  {
    id: "review",
    label: "Review",
    emptyHint: "Awaiting final check.",
    left: "in_progress",
    right: "done",
  },
  {
    id: "done",
    label: "Done",
    emptyHint: "Completed deliverables appear here.",
    left: "review",
  },
  {
    id: "blocked",
    label: "Blocked",
    emptyHint: "No blocked items.",
    left: "todo",
    right: "in_progress",
  },
];

const PRIORITIES: readonly KanbanPriority[] = ["low", "medium", "high", "critical"];

const PRIORITY_LABELS: Record<KanbanPriority, string> = {
  low: "Low",
  medium: "Medium",
  high: "High",
  critical: "Critical",
};

interface KanbanListResponse {
  readonly ok: boolean;
  readonly cards: readonly KanbanCardItem[];
}

interface KanbanCardResponse {
  readonly ok: boolean;
  readonly card: KanbanCardItem;
}

interface OrgEmployeeOption {
  readonly id: string;
  readonly label: string;
}

interface OrgRosterResponse {
  readonly ok: boolean;
  readonly nodes: readonly {
    readonly id?: string;
    readonly employeeName?: string;
    readonly title?: string;
    readonly role?: string;
  }[] | null;
}

export function KanbanBoardView({ backendOnline, onNotify }: KanbanBoardViewProps) {
  const [cards, setCards] = useState<readonly KanbanCardItem[]>([]);
  const [orgEmployees, setOrgEmployees] = useState<readonly OrgEmployeeOption[]>([]);
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const [assigneeFilter, setAssigneeFilter] = useState<string>("all");
  const [priorityFilter, setPriorityFilter] = useState<string>("all");
  const [searchQuery, setSearchQuery] = useState<string>("");

  const [showAddForm, setShowAddForm] = useState(false);
  const [newTitle, setNewTitle] = useState("");
  const [newDesc, setNewDesc] = useState("");
  const [newColumn, setNewColumn] = useState<KanbanColumnId>("todo");
  const [newPriority, setNewPriority] = useState<KanbanPriority>("medium");
  const [newAssigneeId, setNewAssigneeId] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [editingCard, setEditingCard] = useState<KanbanCardItem | null>(null);
  const [editTitle, setEditTitle] = useState("");
  const [editDesc, setEditDesc] = useState("");
  const [editPriority, setEditPriority] = useState<KanbanPriority>("medium");
  const [editAssigneeId, setEditAssigneeId] = useState("");
  const [editDeps, setEditDeps] = useState<string[]>([]);
  const [editError, setEditError] = useState<string | null>(null);
  const [savingEdit, setSavingEdit] = useState(false);

  const loadBoard = useCallback(async () => {
    if (!backendOnline) return;
    setLoading(true);
    try {
      const [res, orgRes] = await Promise.all([
        apiFetch<KanbanListResponse>("/api/kanban"),
        apiFetch<OrgRosterResponse>("/api/org").catch(() => null),
      ]);
      setCards(Array.isArray(res.cards) ? res.cards : []);
      if (orgRes && Array.isArray(orgRes.nodes)) {
        const opts: OrgEmployeeOption[] = orgRes.nodes
          .filter((n) => typeof n.id === "string" && n.id.trim().length > 0)
          .map((n) => {
            const name = n.employeeName?.trim();
            const role = n.title?.trim() || n.role?.trim();
            const label = name && role && name !== role ? `${name} (${role})` : name || role || n.id!;
            return { id: n.id!.trim(), label };
          });
        setOrgEmployees(opts);
      }
      setErrorMsg(null);
    } catch (err) {
      const msg = err instanceof Error ? err.message : "Failed to load Workboard.";
      setErrorMsg(msg);
      onNotify?.(msg, "err");
    } finally {
      setLoading(false);
    }
  }, [backendOnline, onNotify]);

  useEffect(() => {
    void loadBoard();
  }, [loadBoard]);

  useEffect(() => {
    const onKanbanSync = () => {
      void loadBoard();
    };
    window.addEventListener("zeto:kanban_updated", onKanbanSync);
    return () => window.removeEventListener("zeto:kanban_updated", onKanbanSync);
  }, [loadBoard]);

  const openEditCard = (card: KanbanCardItem) => {
    setEditingCard(card);
    setEditTitle(card.title);
    setEditDesc(card.description);
    setEditPriority(card.priority);
    setEditAssigneeId(card.assigneeNodeId ?? "");
    setEditDeps([...card.dependsOn]);
    setEditError(null);
  };

  useEffect(() => {
    if (!editingCard) return;
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key === "Escape") setEditingCard(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [editingCard]);

  const handleSaveEdit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!editingCard || !editTitle.trim() || !backendOnline || savingEdit) return;
    setSavingEdit(true);
    setEditError(null);
    setErrorMsg(null);
    try {
      const pickedEmp = orgEmployees.find((emp) => emp.id === editAssigneeId) ?? null;
      const res = await apiFetch<KanbanCardResponse>(`/api/kanban/${encodeURIComponent(editingCard.id)}`, {
        method: "PATCH",
        body: {
          title: editTitle.trim(),
          description: editDesc.trim(),
          priority: editPriority,
          assigneeNodeId: pickedEmp ? pickedEmp.id : null,
          assigneeLabel: pickedEmp ? pickedEmp.label : null,
          dependsOn: editDeps,
        },
      });
      setCards((prev) => prev.map((c) => (c.id === res.card.id ? res.card : c)));
      setEditingCard(null);
      onNotify?.("Card updated.", "ok");
    } catch (err) {
      const msg = err instanceof Error ? err.message : "Could not update card.";
      setEditError(msg);
      onNotify?.(msg, "err");
    } finally {
      setSavingEdit(false);
    }
  };

  const assigneeOptions = useMemo(() => {
    const labels = new Set<string>();
    for (const card of cards) {
      const lbl = card.assigneeLabel?.trim() || card.assigneeNodeId?.trim();
      if (lbl) labels.add(lbl);
    }
    return Array.from(labels).sort((a, b) => a.localeCompare(b));
  }, [cards]);

  const filteredCards = useMemo(() => {
    const needle = searchQuery.trim().toLowerCase();
    return cards.filter((card) => {
      if (priorityFilter !== "all" && card.priority !== priorityFilter) {
        return false;
      }
      if (assigneeFilter !== "all") {
        const lbl = card.assigneeLabel?.trim() || card.assigneeNodeId?.trim() || "";
        if (assigneeFilter === "__unassigned__") {
          if (lbl) return false;
        } else if (lbl !== assigneeFilter) {
          return false;
        }
      }
      if (needle) {
        const hay = `${card.title} ${card.description} ${card.assigneeLabel ?? ""}`.toLowerCase();
        if (!hay.includes(needle)) return false;
      }
      return true;
    });
  }, [cards, priorityFilter, assigneeFilter, searchQuery]);

  const cardsByColumn = useMemo(() => {
    const grouped: Record<KanbanColumnId, KanbanCardItem[]> = {
      backlog: [],
      todo: [],
      in_progress: [],
      review: [],
      done: [],
      blocked: [],
    };
    for (const card of filteredCards) {
      grouped[card.column]?.push(card);
    }
    return grouped;
  }, [filteredCards]);

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    const title = newTitle.trim();
    if (!title || !backendOnline || submitting) return;
    setSubmitting(true);
    setErrorMsg(null);
    try {
      const pickedEmp = orgEmployees.find((emp) => emp.id === newAssigneeId) ?? null;
      const res = await apiFetch<KanbanCardResponse>("/api/kanban", {
        method: "POST",
        body: {
          title,
          description: newDesc.trim(),
          column: newColumn,
          priority: newPriority,
          assigneeNodeId: pickedEmp ? pickedEmp.id : null,
          assigneeLabel: pickedEmp ? pickedEmp.label : null,
          createdBy: "My Org",
        },
      });
      setCards((prev) => [...prev, res.card]);
      setNewTitle("");
      setNewDesc("");
      setNewAssigneeId("");
      setShowAddForm(false);
      onNotify?.("Card added to Workboard.", "ok");
    } catch (err) {
      const msg = err instanceof Error ? err.message : "Could not create card.";
      setErrorMsg(msg);
      onNotify?.(msg, "err");
    } finally {
      setSubmitting(false);
    }
  };

  const handleMove = async (card: KanbanCardItem, target: KanbanColumnId) => {
    if (!backendOnline || busyId) return;
    setBusyId(card.id);
    setErrorMsg(null);
    try {
      const res = await apiFetch<KanbanCardResponse>(`/api/kanban/${encodeURIComponent(card.id)}/move`, {
        method: "POST",
        body: { column: target },
      });
      setCards((prev) => prev.map((c) => (c.id === res.card.id ? res.card : c)));
    } catch (err) {
      const msg = err instanceof Error ? err.message : "Could not move card.";
      setErrorMsg(msg);
      onNotify?.(msg, "err");
    } finally {
      setBusyId(null);
    }
  };

  const handleDelete = async (card: KanbanCardItem) => {
    if (!backendOnline || busyId) return;
    setBusyId(card.id);
    setErrorMsg(null);
    try {
      await apiFetch(`/api/kanban/${encodeURIComponent(card.id)}`, { method: "DELETE" });
      setCards((prev) => prev.filter((c) => c.id !== card.id));
      onNotify?.("Card removed.", "info");
    } catch (err) {
      const msg = err instanceof Error ? err.message : "Could not delete card.";
      setErrorMsg(msg);
      onNotify?.(msg, "err");
    } finally {
      setBusyId(null);
    }
  };

  const columnLabel = (id: KanbanColumnId): string =>
    COLUMNS.find((c) => c.id === id)?.label ?? id;

  return (
    <section className="zbKbRoot" aria-label="Org Workboard">
      <header className="zbKbHeader">
        <div className="zbKbHeaderLeft">
          <div className="zbKbTitleWrap">
            <LayoutGrid size={17} className="zbKbHeaderIcon" aria-hidden="true" />
            <h2 className="zbKbTitle">Workboard</h2>
            <span className="zbKbOrgBadge">My Org Only</span>
            <span className="zbKbCountPill">
              {filteredCards.length} / {cards.length}
            </span>
          </div>
          {!backendOnline && (
            <span className="zbKbOfflinePill" role="status">
              Offline
            </span>
          )}
        </div>

        <div className="zbKbHeaderActions">
          <label className="zbKbSearchWrap" aria-label="Search cards">
            <Search size={13} className="zbKbSearchIcon" aria-hidden="true" />
            <input
              type="text"
              className="zbKbSearchInput"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Filter cards..."
            />
          </label>

          <CustomSelect
            ariaLabel="Filter by assignee"
            value={assigneeFilter}
            onChange={setAssigneeFilter}
            options={[
              { value: "all", label: "All employees" },
              { value: "__unassigned__", label: "Unassigned" },
              ...assigneeOptions.map((name) => ({ value: name, label: name })),
            ]}
          />

          <CustomSelect
            ariaLabel="Filter by priority"
            value={priorityFilter}
            onChange={setPriorityFilter}
            options={[
              { value: "all", label: "All priorities" },
              ...PRIORITIES.map((p) => ({ value: p, label: PRIORITY_LABELS[p] })),
            ]}
          />

          <button
            type="button"
            className="zbKbBtn"
            onClick={() => void loadBoard()}
            disabled={!backendOnline || loading}
            title="Refresh board"
          >
            <RefreshCw size={14} className={loading ? "zbKbSpin" : undefined} aria-hidden="true" />
            <span>Refresh</span>
          </button>

          <button
            type="button"
            className="zbKbBtn zbKbBtn--primary"
            onClick={() => setShowAddForm((open) => !open)}
            disabled={!backendOnline}
          >
            {showAddForm ? <X size={14} aria-hidden="true" /> : <Plus size={14} aria-hidden="true" />}
            <span>{showAddForm ? "Close" : "Add Card"}</span>
          </button>
        </div>
      </header>

      {errorMsg && (
        <div className="zbKbBanner zbKbBanner--error" role="alert">
          <AlertCircle size={14} aria-hidden="true" />
          <span className="zbKbBannerText">{errorMsg}</span>
          <button
            type="button"
            className="zbKbIconBtn"
            onClick={() => setErrorMsg(null)}
            aria-label="Dismiss error"
          >
            <X size={13} aria-hidden="true" />
          </button>
        </div>
      )}

      {showAddForm && (
        <form className="zbKbAddForm" onSubmit={(e) => void handleCreate(e)}>
          <div className="zbKbAddGrid">
            <input
              type="text"
              className="zbKbInput zbKbInput--title"
              placeholder="Card title..."
              value={newTitle}
              onChange={(e) => setNewTitle(e.target.value)}
              maxLength={240}
              required
              autoFocus
            />
            <CustomSelect
              ariaLabel="Initial column"
              block
              value={newColumn}
              onChange={(v) => setNewColumn(v as KanbanColumnId)}
              options={[
                { value: "backlog", label: "Backlog" },
                { value: "todo", label: "Todo" },
                { value: "blocked", label: "Blocked" },
              ]}
            />
            <CustomSelect
              ariaLabel="Priority"
              block
              value={newPriority}
              onChange={(v) => setNewPriority(v as KanbanPriority)}
              options={PRIORITIES.map((p) => ({ value: p, label: PRIORITY_LABELS[p] }))}
            />
            <CustomSelect
              ariaLabel="Assign Org employee"
              block
              value={newAssigneeId}
              onChange={setNewAssigneeId}
              options={[
                { value: "", label: "Unassigned (My Org)" },
                ...orgEmployees.map((emp) => ({ value: emp.id, label: emp.label })),
              ]}
            />
          </div>
          <div className="zbKbAddBottom">
            <input
              type="text"
              className="zbKbInput zbKbInput--desc"
              placeholder="Optional description or acceptance criteria..."
              value={newDesc}
              onChange={(e) => setNewDesc(e.target.value)}
              maxLength={4000}
            />
            <button
              type="submit"
              className="zbKbBtn zbKbBtn--primary"
              disabled={!newTitle.trim() || submitting}
            >
              <Plus size={14} aria-hidden="true" />
              <span>{submitting ? "Adding..." : "Create"}</span>
            </button>
          </div>
        </form>
      )}

      <div className="zbKbBoardWrap">
        <div className="zbKbColumns">
          {COLUMNS.map((col) => {
            const items = cardsByColumn[col.id];
            return (
              <div
                key={col.id}
                className={`zbKbColumn zbKbColumn--${col.id}`}
                data-column={col.id}
              >
                <div className="zbKbColHeader">
                  <div className="zbKbColTitleRow">
                    {col.id === "done" && (
                      <CheckCircle2 size={13} className="zbKbColIcon zbKbColIcon--done" aria-hidden="true" />
                    )}
                    {col.id === "blocked" && (
                      <Ban size={13} className="zbKbColIcon zbKbColIcon--blocked" aria-hidden="true" />
                    )}
                    <span className="zbKbColTitle">{col.label}</span>
                  </div>
                  <span className="zbKbColCount">{items.length}</span>
                </div>

                <div className="zbKbColBody">
                  {items.length === 0 ? (
                    <div className="zbKbEmpty">
                      <span>{backendOnline ? col.emptyHint : "Connect to backend to view cards."}</span>
                    </div>
                  ) : (
                    items.map((card) => {
                      const isBusy = busyId === card.id;
                      const assignee = card.assigneeLabel || card.assigneeNodeId;
                      return (
                        <article
                          key={card.id}
                          className={`zbKbCard zbKbCard--${card.priority}`}
                        >
                          <div className="zbKbCardTop">
                            <span className={`zbKbPriority zbKbPriority--${card.priority}`}>
                              {PRIORITY_LABELS[card.priority] ?? card.priority}
                            </span>
                            <div className="zbKbCardActions">
                              <button
                                type="button"
                                className="zbKbIconBtn"
                                onClick={() => openEditCard(card)}
                                disabled={isBusy || !backendOnline}
                                title="Edit card & dependencies"
                                aria-label={`Edit ${card.title}`}
                              >
                                <Pencil size={12} aria-hidden="true" />
                              </button>
                              <button
                                type="button"
                                className="zbKbIconBtn zbKbIconBtn--danger"
                                onClick={() => void handleDelete(card)}
                                disabled={isBusy || !backendOnline}
                                title="Delete card"
                                aria-label={`Delete ${card.title}`}
                              >
                                <Trash2 size={12} aria-hidden="true" />
                              </button>
                            </div>
                          </div>

                          <h3 className="zbKbCardTitle">{card.title}</h3>
                          {card.description && (
                            <p className="zbKbCardDesc">{card.description}</p>
                          )}

                          <div className="zbKbMetaRow">
                            {assignee && (
                              <span className="zbKbMetaChip" title={`Assigned to ${assignee}`}>
                                <User size={11} aria-hidden="true" />
                                <span>{assignee}</span>
                              </span>
                            )}
                            {card.dependsOn.length > 0 && (
                              <span
                                className="zbKbMetaChip zbKbMetaChip--dep"
                                title={`Depends on ${card.dependsOn.length} card(s)`}
                              >
                                <Link2 size={11} aria-hidden="true" />
                                <span>{card.dependsOn.length} dep</span>
                              </span>
                            )}
                            {card.orgTaskId && (
                              <span className="zbKbMetaChip zbKbMetaChip--org" title="Linked My Org task">
                                Org
                              </span>
                            )}
                          </div>

                          <div className="zbKbCardFooter">
                            <div className="zbKbMoveGroup">
                              <button
                                type="button"
                                className="zbKbMoveBtn"
                                onClick={() => col.left && void handleMove(card, col.left)}
                                disabled={!col.left || isBusy || !backendOnline}
                                title={col.left ? `Move to ${columnLabel(col.left)}` : "No previous column"}
                                aria-label={
                                  col.left
                                    ? `Move ${card.title} to ${columnLabel(col.left)}`
                                    : "Cannot move left"
                                }
                              >
                                <ChevronLeft size={13} aria-hidden="true" />
                              </button>
                              <button
                                type="button"
                                className="zbKbMoveBtn"
                                onClick={() => col.right && void handleMove(card, col.right)}
                                disabled={!col.right || isBusy || !backendOnline}
                                title={col.right ? `Move to ${columnLabel(col.right)}` : "No next column"}
                                aria-label={
                                  col.right
                                    ? `Move ${card.title} to ${columnLabel(col.right)}`
                                    : "Cannot move right"
                                }
                              >
                                <ChevronRight size={13} aria-hidden="true" />
                              </button>
                            </div>

                            {col.id !== "done" && col.id !== "blocked" && (
                              <button
                                type="button"
                                className="zbKbBlockBtn"
                                onClick={() => void handleMove(card, "blocked")}
                                disabled={isBusy || !backendOnline}
                                title="Mark as Blocked"
                              >
                                Block
                              </button>
                            )}
                          </div>
                        </article>
                      );
                    })
                  )}
                </div>
              </div>
            );
          })}
        </div>
      </div>
      {editingCard && (
        <div
          className="zbKbModalBackdrop"
          role="dialog"
          aria-modal="true"
          aria-label="Edit card"
          onClick={(e) => {
            if (e.target === e.currentTarget) setEditingCard(null);
          }}
        >
          <form className="zbKbModal" onSubmit={(e) => void handleSaveEdit(e)}>
            <div className="zbKbAddHeader">
              <span className="zbKbAddTitle">Edit Card</span>
              <button
                type="button"
                className="zbKbIconBtn"
                onClick={() => setEditingCard(null)}
                aria-label="Close edit dialog"
              >
                <X size={14} aria-hidden="true" />
              </button>
            </div>
            {editError && (
              <div className="zbKbError" role="alert">
                <AlertCircle size={13} aria-hidden="true" />
                <span>{editError}</span>
              </div>
            )}
            <input
              type="text"
              className="zbKbInput"
              value={editTitle}
              onChange={(e) => setEditTitle(e.target.value)}
              placeholder="Card title"
              maxLength={240}
              required
            />
            <textarea
              className="zbKbInput zbKbTextarea"
              value={editDesc}
              onChange={(e) => setEditDesc(e.target.value)}
              placeholder="Description..."
              rows={3}
              maxLength={4000}
            />
            <div className="zbKbEditRow">
              <div className="zbKbEditLabel">
                <span>Priority</span>
                <CustomSelect
                  ariaLabel="Edit card priority"
                  value={editPriority}
                  onChange={(v) => setEditPriority(v as KanbanPriority)}
                  options={PRIORITIES.map((p) => ({ value: p, label: PRIORITY_LABELS[p] }))}
                />
              </div>
              <div className="zbKbEditLabel" style={{ flex: 1 }}>
                <span>Org Employee</span>
                <CustomSelect
                  ariaLabel="Edit assigned Org employee"
                  block
                  value={editAssigneeId}
                  onChange={setEditAssigneeId}
                  options={[
                    { value: "", label: "Unassigned" },
                    ...orgEmployees.map((emp) => ({ value: emp.id, label: emp.label })),
                  ]}
                />
              </div>
            </div>
            {cards.some((c) => c.id !== editingCard.id) && (
              <div className="zbKbDepsWrap">
                <span className="zbKbEditLabel">Depends on (blocks moving to Done until completed)</span>
                <div className="zbKbDepsList">
                  {cards
                    .filter((c) => c.id !== editingCard.id)
                    .map((other) => {
                      const checked = editDeps.includes(other.id);
                      return (
                        <label key={other.id} className="zbKbDepItem">
                          <input
                            type="checkbox"
                            checked={checked}
                            onChange={() =>
                              setEditDeps((prev) =>
                                prev.includes(other.id)
                                  ? prev.filter((id) => id !== other.id)
                                  : [...prev, other.id],
                              )
                            }
                          />
                          <span>{other.title}</span>
                          <span className="zbKbDepCol">{columnLabel(other.column)}</span>
                        </label>
                      );
                    })}
                </div>
              </div>
            )}
            <div className="zbKbModalFooter">
              <button type="button" className="zbKbBtn" onClick={() => setEditingCard(null)}>
                Cancel
              </button>
              <button
                type="submit"
                className="zbKbBtn zbKbBtn--primary"
                disabled={!editTitle.trim() || savingEdit}
              >
                {savingEdit ? "Saving..." : "Save Changes"}
              </button>
            </div>
          </form>
        </div>
      )}
    </section>
  );
}

export default KanbanBoardView;
