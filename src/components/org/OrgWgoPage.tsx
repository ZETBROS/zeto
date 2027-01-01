import { useCallback, useEffect, useRef, useState } from "react";
import { Activity, Network, RefreshCw } from "lucide-react";
import "../../styles/org.css";
import "../../styles/wgo.css";
import type { PrimarySection } from "../../types";
import {
  addOrgFinanceCategory,
  addOrgFinanceEntry,
  decideOrgProposal,
  deleteOrgFinanceEntry,
  getOrgWgo,
  type OrgFinanceInput,
  type OrgWgoResponse,
} from "../../lib/api/apiOrg";
import { OrgWgoView } from "./OrgWgoView";

export function OrgWgoPage({
  backendOnline,
  onSelectSection,
}: {
  readonly backendOnline: boolean;
  readonly onSelectSection: (next: PrimarySection) => void;
}) {
  const [wgo, setWgo] = useState<OrgWgoResponse | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [refreshing, setRefreshing] = useState<boolean>(false);
  const [decidingId, setDecidingId] = useState<string | null>(null);
  const [decisionError, setDecisionError] = useState<string | null>(null);
  const [financeBusy, setFinanceBusy] = useState<boolean>(false);
  const [financeError, setFinanceError] = useState<string | null>(null);

  const mountedRef = useRef<boolean>(true);
  const reqSeqRef = useRef<number>(0);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const refreshWgo = useCallback(
    async (silent = false) => {
      if (!backendOnline) {
        if (mountedRef.current) setLoading(false);
        return;
      }
      const seq = (reqSeqRef.current += 1);
      if (!silent && mountedRef.current) setRefreshing(true);
      try {
        const res = await getOrgWgo();
        if (mountedRef.current && seq === reqSeqRef.current && res.ok) {
          setWgo(res);
        }
      } catch {
        // Ignore transient polling failures
      } finally {
        if (mountedRef.current && seq === reqSeqRef.current) {
          if (!silent) setRefreshing(false);
          setLoading(false);
        }
      }
    },
    [backendOnline],
  );

  useEffect(() => {
    if (!backendOnline) {
      setLoading(false);
      return;
    }
    void refreshWgo(true);
    const id = window.setInterval(() => {
      void refreshWgo(true);
    }, 4000);
    return () => window.clearInterval(id);
  }, [backendOnline, refreshWgo]);

  const handleDecideProposal = useCallback(
    async (proposalId: string, decision: "approve" | "reject", note?: string): Promise<boolean> => {
      setDecidingId(proposalId);
      setDecisionError(null);
      try {
        await decideOrgProposal(proposalId, decision, note);
        await refreshWgo(true);
        return true;
      } catch (err) {
        if (mountedRef.current) {
          setDecisionError(
            err instanceof Error ? err.message : "Failed to apply decision.",
          );
        }
        return false;
      } finally {
        if (mountedRef.current) setDecidingId(null);
      }
    },
    [refreshWgo],
  );

  const handleAddFinanceEntry = useCallback(
    async (input: OrgFinanceInput): Promise<boolean> => {
      setFinanceBusy(true);
      setFinanceError(null);
      try {
        await addOrgFinanceEntry(input);
        await refreshWgo(true);
        return true;
      } catch (err) {
        if (mountedRef.current) {
          setFinanceError(
            err instanceof Error ? err.message : "Failed to save finance entry.",
          );
        }
        return false;
      } finally {
        if (mountedRef.current) setFinanceBusy(false);
      }
    },
    [refreshWgo],
  );

  const handleDeleteFinanceEntry = useCallback(
    async (id: string) => {
      setFinanceBusy(true);
      setFinanceError(null);
      try {
        await deleteOrgFinanceEntry(id);
        await refreshWgo(true);
      } catch (err) {
        if (mountedRef.current) {
          setFinanceError(
            err instanceof Error ? err.message : "Failed to delete entry.",
          );
        }
      } finally {
        if (mountedRef.current) setFinanceBusy(false);
      }
    },
    [refreshWgo],
  );

  const handleAddFinanceCategory = useCallback(
    async (category: string): Promise<string | null> => {
      setFinanceBusy(true);
      setFinanceError(null);
      try {
        const res = await addOrgFinanceCategory(category);
        await refreshWgo(true);
        const match = (res.categories ?? []).find(
          (c) => c.toLowerCase() === category.trim().toLowerCase(),
        );
        return match ?? category.trim();
      } catch (err) {
        if (mountedRef.current) {
          setFinanceError(
            err instanceof Error ? err.message : "Failed to add category.",
          );
        }
        return null;
      } finally {
        if (mountedRef.current) setFinanceBusy(false);
      }
    },
    [refreshWgo],
  );

  const runningCount = wgo?.running?.length ?? 0;
  const pendingCount = (wgo?.proposals ?? []).filter((p) => p.status === "pending").length;

  return (
    <div className="zbOrgRoot">
      <header className="zbOrgHeader">
        <div className="zbOrgHeaderLeft">
          <div className="zbOrgTitleWrap">
            <Activity size={16} className="zbOrgHeaderIcon" />
            <h2 className="zbCardTitle" style={{ fontSize: 15, margin: 0 }}>
              WGO — What&apos;s Going On
            </h2>
            {runningCount > 0 ? (
              <span className="zbBadge zbBadge--ok" style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
                <span className="zbWgoLiveDot" aria-hidden="true" />
                {runningCount} running
              </span>
            ) : null}
            {pendingCount > 0 ? (
              <span className="zbBadge">{pendingCount} pending</span>
            ) : null}
          </div>
          {!backendOnline ? (
            <span className="zbOrgSaveStatus">Offline</span>
          ) : null}
        </div>

        <div className="zbOrgHeaderActions">
          <button
            type="button"
            className="zbBtn"
            onClick={() => onSelectSection({ kind: "org" })}
          >
            <Network size={14} />
            <span>My Org</span>
          </button>
          <button
            type="button"
            className="zbBtn"
            onClick={() => void refreshWgo(false)}
            disabled={refreshing || !backendOnline}
            title="Refresh live org data"
          >
            <RefreshCw size={13} className={refreshing ? "zbOrgSpin" : undefined} />
            <span>Refresh</span>
          </button>
        </div>
      </header>

      <OrgWgoView
        wgo={wgo}
        loading={loading}
        decidingId={decidingId}
        decisionError={decisionError}
        financeBusy={financeBusy}
        financeError={financeError}
        onDecideProposal={handleDecideProposal}
        onAddFinanceEntry={handleAddFinanceEntry}
        onDeleteFinanceEntry={handleDeleteFinanceEntry}
        onAddFinanceCategory={handleAddFinanceCategory}
        onSelectSection={onSelectSection}
      />
    </div>
  );
}
