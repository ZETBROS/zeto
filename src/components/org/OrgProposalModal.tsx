import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { AlertTriangle, Check, Loader2, ShieldAlert, X } from "lucide-react";
import type { OrgApprovalCategory, OrgProposalItem } from "../../lib/api/apiOrg";
import { TIER_LABELS, type OrgNode, type OrgTier } from "./orgModel";

export const PROPOSAL_CATEGORY_LABELS: Readonly<Record<OrgApprovalCategory, string>> = {
  agent_addition: "Recruit Employee",
  agent_deletion: "Fire Employee",
  agent_change: "Change Employee",
  payment: "Payment",
  rules_change: "Rules Change",
  promo: "Promo",
  marketing: "Marketing",
};

function strOf(obj: Record<string, unknown>, ...keys: string[]): string {
  for (const k of keys) {
    const v = obj[k];
    if (typeof v === "string" && v.trim()) return v.trim();
  }
  return "";
}

function arrOfStrings(obj: Record<string, unknown>, ...keys: string[]): string[] {
  for (const k of keys) {
    const v = obj[k];
    if (Array.isArray(v)) {
      return v.filter((x): x is string => typeof x === "string" && x.trim().length > 0);
    }
  }
  return [];
}

function resolveNodeLabel(nodes: readonly OrgNode[], nodeId: string): string {
  if (!nodeId) return "—";
  const found = nodes.find((n) => n.id === nodeId);
  if (!found) return nodeId;
  const emp = found.employeeName?.trim();
  return emp ? `${found.title || found.id} (${emp})` : found.title || found.id;
}

export function OrgProposalModal({
  proposal,
  nodes,
  busy,
  error,
  onClose,
  onDecide,
}: {
  readonly proposal: OrgProposalItem | null;
  readonly nodes: readonly OrgNode[];
  readonly busy: boolean;
  readonly error: string | null;
  readonly onClose: () => void;
  readonly onDecide: (id: string, decision: "approve" | "reject", note: string) => Promise<void>;
}) {
  const [note, setNote] = useState("");

  useEffect(() => {
    setNote("");
  }, [proposal?.id]);

  useEffect(() => {
    if (!proposal) return;
    function onKeyDown(e: KeyboardEvent) {
      if (e.key === "Escape" && !busy) onClose();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [proposal, busy, onClose]);

  if (!proposal) return null;

  const isPending = proposal.status === "pending";
  const payload =
    proposal.payload && typeof proposal.payload === "object"
      ? (proposal.payload as Record<string, unknown>)
      : {};
  const recruitNode =
    payload.node && typeof payload.node === "object"
      ? (payload.node as Record<string, unknown>)
      : payload;
  const changePatch =
    payload.patch && typeof payload.patch === "object"
      ? (payload.patch as Record<string, unknown>)
      : payload;
  const targetNodeId = strOf(payload, "nodeId", "id");
  const targetNode = nodes.find((n) => n.id === targetNodeId);
  const pluginMcpIds = arrOfStrings(recruitNode, "pluginMcpIds", "plugin_mcp_ids");

  const rawTier = strOf(recruitNode, "tier") as OrgTier;
  const tierLabel = TIER_LABELS[rawTier] ?? (rawTier || "—");
  const permRaw = strOf(recruitNode, "permissionLevel", "permission_level").toLowerCase();
  const permLabel = permRaw === "sandbox" ? "Sandbox" : permRaw ? "Standard" : "—";

  const patchEntries =
    proposal.category === "agent_change"
      ? Object.entries(changePatch).filter(([k, v]) => k !== "nodeId" && k !== "id" && v !== undefined && v !== null)
      : [];

  const isStructuredOrg =
    proposal.category === "agent_addition" ||
    proposal.category === "agent_change" ||
    proposal.category === "agent_deletion";

  const modal = (
    <div
      className="zbOrgModalBackdrop"
      role="presentation"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !busy) onClose();
      }}
    >
      <div
        className="zbOrgProposalModal"
        role="dialog"
        aria-modal="true"
        aria-label={proposal.title}
      >
        <header className="zbOrgPropModalHead">
          <div className="zbOrgPropModalTitleWrap">
            <div className="zbOrgPropBadges">
              <span className={`zbWgoCatBadge zbWgoCatBadge--${proposal.category}`}>
                {PROPOSAL_CATEGORY_LABELS[proposal.category] ?? proposal.category}
              </span>
              <span
                className={`zbBadge${
                  proposal.status === "approved"
                    ? " zbBadge--ok"
                    : proposal.status === "rejected"
                      ? ""
                      : ""
                }`}
              >
                {proposal.status}
              </span>
            </div>
            <h3 className="zbCardTitle zbOrgPropModalTitle">{proposal.title}</h3>
            <div className="zbMuted" style={{ fontSize: 12 }}>
              Requested by {proposal.requestedBy} · {proposal.createdAt}
              {proposal.estimatedCost ? ` · Cost: ${proposal.estimatedCost}` : ""}
            </div>
          </div>
          <button
            type="button"
            className="zbMiniIconBtn"
            disabled={busy}
            aria-label="Close approval popup"
            onClick={onClose}
          >
            <X size={16} />
          </button>
        </header>

        <div className="zbOrgPropModalBody">
          {proposal.category === "agent_addition" ? (
            <section className="zbOrgPropSection">
              <div className="zbOrgPropSectionLabel">Proposed Employee Details</div>
              <div className="zbOrgPropGrid">
                <div className="zbOrgPropField">
                  <span className="zbOrgPropKey">Employee Name</span>
                  <span className="zbOrgPropVal">{strOf(recruitNode, "employeeName", "employee_name") || "Not specified"}</span>
                </div>
                <div className="zbOrgPropField">
                  <span className="zbOrgPropKey">Title</span>
                  <span className="zbOrgPropVal">{strOf(recruitNode, "title") || "Not specified"}</span>
                </div>
                <div className="zbOrgPropField">
                  <span className="zbOrgPropKey">Role</span>
                  <span className="zbOrgPropVal">{strOf(recruitNode, "role") || "Not specified"}</span>
                </div>
                <div className="zbOrgPropField">
                  <span className="zbOrgPropKey">Tier</span>
                  <span className="zbOrgPropVal">{tierLabel}</span>
                </div>
                <div className="zbOrgPropField">
                  <span className="zbOrgPropKey">Reports To</span>
                  <span className="zbOrgPropVal">
                    {resolveNodeLabel(nodes, strOf(recruitNode, "parentId", "parent_id") || strOf(payload, "parentId", "parent_id"))}
                  </span>
                </div>
                <div className="zbOrgPropField">
                  <span className="zbOrgPropKey">Permission</span>
                  <span className="zbOrgPropVal">{permLabel}</span>
                </div>
                <div className="zbOrgPropField">
                  <span className="zbOrgPropKey">Selected Model</span>
                  <span className="zbOrgPropVal zbWgoMono">
                    {strOf(recruitNode, "modelId", "model_id") || "Not specified"}
                  </span>
                </div>
                <div className="zbOrgPropField">
                  <span className="zbOrgPropKey">Reasoning Effort</span>
                  <span className="zbOrgPropVal">{strOf(recruitNode, "reasoning", "reasoning_effort") || "default"}</span>
                </div>
              </div>

              <div className="zbOrgPropBlock">
                <span className="zbOrgPropKey">Responsibilities</span>
                <div className="zbOrgPropText">
                  {strOf(recruitNode, "responsibilities") || "No responsibilities provided."}
                </div>
              </div>

              {pluginMcpIds.length > 0 ? (
                <div className="zbOrgPropBlock">
                  <span className="zbOrgPropKey">Requested Plugins / MCP Access</span>
                  <div className="zbOrgPropChips">
                    {pluginMcpIds.map((id) => (
                      <span key={id} className="zbOrgModelChip">{id}</span>
                    ))}
                  </div>
                </div>
              ) : null}

              {payload.report && typeof payload.report === "object" ? (
                <div className="zbOrgPropBlock">
                  <span className="zbOrgPropKey">
                    Manager Report{strOf(payload, "importance") ? ` · ${strOf(payload, "importance").toUpperCase()} importance` : ""}
                  </span>
                  <div className="zbOrgPropGrid" style={{ marginTop: 6 }}>
                    <div className="zbOrgPropField">
                      <span className="zbOrgPropKey">Current Workload</span>
                      <span className="zbOrgPropVal">{strOf(payload.report as Record<string, unknown>, "currentWorkload") || "—"}</span>
                    </div>
                    <div className="zbOrgPropField">
                      <span className="zbOrgPropKey">Expected Deliverables</span>
                      <span className="zbOrgPropVal">{strOf(payload.report as Record<string, unknown>, "expectedDeliverables") || "—"}</span>
                    </div>
                    <div className="zbOrgPropField">
                      <span className="zbOrgPropKey">Alternatives Considered</span>
                      <span className="zbOrgPropVal">{strOf(payload.report as Record<string, unknown>, "alternativesConsidered") || "—"}</span>
                    </div>
                    <div className="zbOrgPropField">
                      <span className="zbOrgPropKey">Duration</span>
                      <span className="zbOrgPropVal">{strOf(payload.report as Record<string, unknown>, "duration") || "—"}</span>
                    </div>
                  </div>
                  {strOf(payload, "floorReason") ? (
                    <div className="zbMuted" style={{ fontSize: 11.5, marginTop: 6 }}>
                      {strOf(payload, "floorReason")}
                    </div>
                  ) : null}
                  {strOf(payload, "ceoNote") ? (
                    <div className="zbOrgPropText" style={{ marginTop: 6 }}>
                      <strong>CEO Note:</strong> {strOf(payload, "ceoNote")}
                    </div>
                  ) : null}
                </div>
              ) : null}
            </section>
          ) : null}

          {proposal.category === "agent_change" ? (
            <section className="zbOrgPropSection">
              <div className="zbOrgPropSectionLabel">
                Employee Update: {resolveNodeLabel(nodes, targetNodeId)}
              </div>
              {patchEntries.length === 0 ? (
                <div className="zbMuted" style={{ fontSize: 12.5 }}>No field changes specified.</div>
              ) : (
                <div className="zbOrgPropGrid">
                  {patchEntries.map(([k, v]) => (
                    <div key={k} className="zbOrgPropField">
                      <span className="zbOrgPropKey">{k}</span>
                      <span className="zbOrgPropVal">
                        {typeof v === "string" ? v : JSON.stringify(v)}
                      </span>
                    </div>
                  ))}
                </div>
              )}
            </section>
          ) : null}

          {proposal.category === "agent_deletion" ? (
            <section className="zbOrgPropSection">
              <div className="zbOrgPropWarning">
                <AlertTriangle size={14} style={{ flexShrink: 0 }} />
                <span>
                  Removing <strong>{resolveNodeLabel(nodes, targetNodeId)}</strong> will also remove any direct reports underneath them.
                </span>
              </div>
              {targetNode ? (
                <div className="zbOrgPropGrid">
                  <div className="zbOrgPropField">
                    <span className="zbOrgPropKey">Employee Name</span>
                    <span className="zbOrgPropVal">{targetNode.employeeName || "—"}</span>
                  </div>
                  <div className="zbOrgPropField">
                    <span className="zbOrgPropKey">Title / Role</span>
                    <span className="zbOrgPropVal">{targetNode.title} · {targetNode.role}</span>
                  </div>
                  <div className="zbOrgPropField">
                    <span className="zbOrgPropKey">Model</span>
                    <span className="zbOrgPropVal zbWgoMono">{targetNode.modelId || "Default"}</span>
                  </div>
                  <div className="zbOrgPropField">
                    <span className="zbOrgPropKey">Tier</span>
                    <span className="zbOrgPropVal">{TIER_LABELS[targetNode.tier] ?? targetNode.tier}</span>
                  </div>
                </div>
              ) : null}
            </section>
          ) : null}

          <section className="zbOrgPropSection">
            <div className="zbOrgPropSectionLabel">Rationale</div>
            <div className="zbOrgPropText">
              {proposal.rationale || "No rationale provided."}
            </div>
          </section>

          {!isStructuredOrg && Object.keys(payload).length > 0 ? (
            <section className="zbOrgPropSection">
              <div className="zbOrgPropSectionLabel">Details</div>
              <pre className="zbOrgPropJson">{JSON.stringify(payload, null, 2)}</pre>
            </section>
          ) : null}

          {proposal.decisionNote ? (
            <section className="zbOrgPropSection">
              <div className="zbOrgPropSectionLabel">Decision Note</div>
              <div className="zbOrgPropText">{proposal.decisionNote}</div>
            </section>
          ) : null}

          {isPending ? (
            <div className="zbField">
              <label className="zbLabel" htmlFor="org-prop-note">
                Decision note (optional)
              </label>
              <textarea
                id="org-prop-note"
                className="zbTextarea"
                rows={2}
                maxLength={500}
                value={note}
                disabled={busy}
                onChange={(e) => setNote(e.target.value)}
                placeholder="Optional note recorded with your approval or rejection…"
              />
            </div>
          ) : null}

          {error ? <div className="zbOrgBriefError">{error}</div> : null}
        </div>

        <footer className="zbOrgPropModalFoot">
          {isPending ? (
            <>
              <button
                type="button"
                className="zbBtn"
                disabled={busy}
                onClick={onClose}
              >
                Close
              </button>
              <button
                type="button"
                className="zbBtn zbBtn--danger"
                disabled={busy}
                onClick={() => void onDecide(proposal.id, "reject", note.trim())}
              >
                {busy ? <Loader2 size={13} className="zbOrgSpin" /> : <X size={13} />}
                <span>Reject</span>
              </button>
              <button
                type="button"
                className="zbBtn zbBtn--primary"
                disabled={busy}
                onClick={() => void onDecide(proposal.id, "approve", note.trim())}
              >
                {busy ? <Loader2 size={13} className="zbOrgSpin" /> : <Check size={13} />}
                <span>Approve</span>
              </button>
            </>
          ) : (
            <button type="button" className="zbBtn zbBtn--primary" onClick={onClose}>
              <ShieldAlert size={13} />
              <span>Done</span>
            </button>
          )}
        </footer>
      </div>
    </div>
  );

  return typeof document !== "undefined" ? createPortal(modal, document.body) : modal;
}
