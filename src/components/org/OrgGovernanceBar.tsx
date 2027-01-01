import {
  Activity,
  ArrowRight,
  Lock,
  Megaphone,
  PieChart,
  Radar,
  Scale,
  ShieldCheck,
  TrendingUp,
} from "lucide-react";
import type { ComponentType } from "react";
import type { OrgSettings } from "../../lib/api/apiOrg";
import { CEO_OVERSIGHT_PILLARS, ORG_APPROVAL_RULES } from "./orgModel";

const PILLAR_ICONS: Readonly<Record<string, ComponentType<{ size?: number; className?: string }>>> = {
  "Law / Legal": Scale,
  Competitors: Radar,
  Marketing: Megaphone,
  Progress: Activity,
  Revenue: TrendingUp,
  Profit: PieChart,
};

const GATE_TOGGLE_KEYS: Readonly<Record<string, "autoApproveRecruit" | "autoApproveFire">> = {
  agent_addition: "autoApproveRecruit",
  agent_deletion: "autoApproveFire",
};

export function OrgGovernanceBar({
  pendingCount,
  orgSettings,
  onUpdateSettings,
  onOpenWgo,
}: {
  readonly pendingCount: number;
  readonly orgSettings: OrgSettings;
  readonly onUpdateSettings: (next: OrgSettings) => void;
  readonly onOpenWgo: () => void;
}) {
  return (
    <div className="zbOrgRulesStack">
      <section className="zbOrgConnCard zbOrgRuleSectionCard" aria-label="CEO oversight mandate">
        <div className="zbOrgConnHead">
          <div className="zbOrgRuleCardTitle">
            <ShieldCheck size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
            <h3 className="zbCardTitle" style={{ margin: 0 }}>
              CEO Oversight Mandate
            </h3>
          </div>
          {pendingCount > 0 ? (
            <button
              type="button"
              className="zbBtn zbBtn--primary zbOrgGovPendingBtn"
              onClick={onOpenWgo}
            >
              <span>
                {pendingCount} pending {pendingCount === 1 ? "approval" : "approvals"}
              </span>
              <ArrowRight size={12.5} />
            </button>
          ) : (
            <span className="zbOrgRuleMetaBadge">
              <span className="zbWgoLiveDot" />
              Active
            </span>
          )}
        </div>

        <div className="zbOrgPillarGrid">
          {CEO_OVERSIGHT_PILLARS.map((pillar) => {
            const Icon = PILLAR_ICONS[pillar] ?? ShieldCheck;
            return (
              <div key={pillar} className="zbOrgPillarTile">
                <span className="zbOrgPillarIcon">
                  <Icon size={14} />
                </span>
                <span className="zbOrgPillarName">{pillar}</span>
                <span className="zbOrgPillarDot" title="Monitored by CEO" />
              </div>
            );
          })}
        </div>
      </section>

      <section className="zbOrgConnCard zbOrgRuleSectionCard" aria-label="Approval gates">
        <div className="zbOrgConnHead">
          <div className="zbOrgRuleCardTitle">
            <Lock size={14} style={{ color: "var(--accent)", flexShrink: 0 }} />
            <h3 className="zbCardTitle" style={{ margin: 0 }}>
              Approval Gates
            </h3>
          </div>
          <span className="zbOrgModelChip">CEO → You</span>
        </div>

        <div className="zbOrgGateGrid">
          {ORG_APPROVAL_RULES.map((rule) => {
            const toggleKey = GATE_TOGGLE_KEYS[rule.key];
            const isAuto = toggleKey ? Boolean(orgSettings[toggleKey]) : false;
            const badgeText = toggleKey
              ? isAuto
                ? "Auto"
                : rule.key === "agent_addition"
                  ? "Low/Med: CEO · High/Crit: You"
                  : "Ask You"
              : "Ask You";

            return (
              <div
                key={rule.key}
                className={`zbOrgGateRow${isAuto ? " zbOrgGateRow--auto" : ""}`}
              >
                <span className="zbOrgGateName">{rule.label}</span>
                <div className="zbOrgGateRight">
                  <span
                    className={`zbOrgGateBadge${
                      isAuto
                        ? " zbOrgGateBadge--auto"
                        : rule.key === "agent_addition"
                          ? " zbOrgGateBadge--tiered"
                          : ""
                    }`}
                  >
                    {badgeText}
                  </span>
                  {toggleKey ? (
                    <button
                      type="button"
                      className={`zbSwitch${isAuto ? " zbSwitch--on" : ""}`}
                      role="switch"
                      aria-checked={isAuto}
                      aria-label={`Auto-approve ${rule.label}`}
                      title={`Toggle auto-approve for ${rule.label}`}
                      onClick={() =>
                        onUpdateSettings({
                          ...orgSettings,
                          [toggleKey]: !isAuto,
                        })
                      }
                    >
                      <span className="zbSwitchThumb" />
                    </button>
                  ) : null}
                </div>
              </div>
            );
          })}
        </div>
      </section>
    </div>
  );
}
