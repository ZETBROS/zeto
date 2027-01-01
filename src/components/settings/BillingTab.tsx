import { useCallback, useEffect, useState } from "react";
import {
  AlertCircle,
  Check,
  CreditCard,
  ExternalLink,
  Loader2,
  ShieldCheck,
  Wallet,
  Zap,
} from "lucide-react";
import {
  billingApi,
  DASHBOARD_CREDITS_URL,
  DEFAULT_ACCOUNT_ORIGIN,
  openExternalUrl,
  type AccountBillingResponse,
} from "../../lib/api/apiBilling";
import "../../styles/billing.css";

function fmtCredits(val: number | null | undefined): string {
  if (typeof val !== "number" || !Number.isFinite(val)) return "—";
  return `${val.toLocaleString("en-US", { maximumFractionDigits: 2 })} credits`;
}

export function BillingTab({
  backendOnline,
  signedIn,
  onGoToAccount,
}: {
  readonly backendOnline: boolean;
  readonly signedIn: boolean;
  readonly onGoToAccount: () => void;
  readonly onNotify?: (msg: string) => void;
}) {
  const [data, setData] = useState<AccountBillingResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  const [autoEnabled, setAutoEnabled] = useState(false);
  const [thresholdDraft, setThresholdDraft] = useState("5");
  const [amountDraft, setAmountDraft] = useState("25");
  const [monthlyCapDraft, setMonthlyCapDraft] = useState("100");
  const [savingTopUp, setSavingTopUp] = useState(false);
  const [topUpStatus, setTopUpStatus] = useState<{
    readonly ok: boolean;
    readonly message: string;
  } | null>(null);

  const loadBilling = useCallback(async () => {
    if (!backendOnline) return;
    setLoading(true);
    try {
      const res = await billingApi.getBilling();
      setData(res);
      setAutoEnabled(Boolean(res.autoTopUp.enabled));
      setThresholdDraft(String(res.autoTopUp.thresholdUsd));
      setAmountDraft(String(res.autoTopUp.amountUsd));
      setMonthlyCapDraft(
        res.autoTopUp.monthlyCapUsd === null ? "" : String(res.autoTopUp.monthlyCapUsd),
      );
    } catch {
      // show clean fallback state
    } finally {
      setLoading(false);
    }
  }, [backendOnline]);

  useEffect(() => {
    void loadBilling();
  }, [loadBilling, signedIn]);

  useEffect(() => {
    function onAuthEvent(ev: Event) {
      const detail = (ev as CustomEvent<{ readonly billing?: AccountBillingResponse }>).detail;
      if (detail?.billing) {
        setData(detail.billing);
      } else {
        void loadBilling();
      }
    }
    window.addEventListener("zeto-account-auth-changed", onAuthEvent);
    return () => window.removeEventListener("zeto-account-auth-changed", onAuthEvent);
  }, [loadBilling]);

  const isLinked = signedIn || Boolean(data?.linked);
  const packs = data?.creditPacks ?? [];
  const orders = data?.orders ?? [];
  const buyUrl = data?.buyCreditsUrl?.trim() || DASHBOARD_CREDITS_URL;
  const originHost = (() => {
    try {
      return new URL(data?.accountOrigin || DEFAULT_ACCOUNT_ORIGIN).host;
    } catch {
      return "zeto.zetbros.com";
    }
  })();

  function handleOpenBuyCredits() {
    setNotice(null);
    openExternalUrl(buyUrl);
  }

  async function handleSaveAutoTopUp(e: React.FormEvent) {
    e.preventDefault();
    if (!backendOnline) {
      setTopUpStatus({ ok: false, message: "Backend is offline. Start Zeto to save settings." });
      return;
    }
    const thresholdUsd = Number(thresholdDraft);
    const amountUsd = Number(amountDraft);
    const capRaw = monthlyCapDraft.trim();
    const monthlyCapUsd = capRaw === "" ? null : Number(capRaw);

    if (!Number.isFinite(thresholdUsd) || thresholdUsd < 1 || thresholdUsd > 10_000) {
      setTopUpStatus({ ok: false, message: "Trigger threshold must be between $1 and $10,000." });
      return;
    }
    if (!Number.isFinite(amountUsd) || amountUsd < 5 || amountUsd > 10_000) {
      setTopUpStatus({ ok: false, message: "Top-up amount must be between $5 and $10,000." });
      return;
    }
    if (
      monthlyCapUsd !== null &&
      (!Number.isFinite(monthlyCapUsd) || monthlyCapUsd < amountUsd || monthlyCapUsd > 50_000)
    ) {
      setTopUpStatus({
        ok: false,
        message: `Monthly cap must be between $${Math.round(amountUsd)} and $50,000.`,
      });
      return;
    }

    setSavingTopUp(true);
    setTopUpStatus(null);
    try {
      const res = await billingApi.updateAutoTopUp({
        enabled: autoEnabled,
        thresholdUsd,
        amountUsd,
        monthlyCapUsd,
      });
      setData((prev) => (prev ? { ...prev, autoTopUp: res.autoTopUp } : prev));
      setTopUpStatus({
        ok: true,
        message: "Automatic top-up preferences saved locally.",
      });
    } catch (err) {
      setTopUpStatus({
        ok: false,
        message: err instanceof Error ? err.message : "Could not save automatic top-up settings.",
      });
    } finally {
      setSavingTopUp(false);
    }
  }

  return (
    <div className="zbBillingRoot">
      {/* Credits balance hero */}
      <div className="zbCard">
        <div className="zbBillingHero">
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
              <Wallet size={16} style={{ color: "var(--accent)" }} />
              <span style={{ fontSize: 12.5, fontWeight: 500, color: "var(--ink-secondary)" }}>
                Credits Balance
              </span>
              <span className={`zbAcctOriginBadge${isLinked ? " zbAcctOriginBadge--ok" : ""}`}>
                {isLinked ? originHost : "Not linked"}
              </span>
              {isLinked && data?.stripeEnabled ? (
                <span className="zbBadge">Stripe active</span>
              ) : null}
            </div>
            <div className="zbBillingBalance">
              {loading && !data ? "Loading…" : isLinked ? fmtCredits(data?.credits.balanceCredits) : "—"}
            </div>
            <div className="zbMuted" style={{ fontSize: 12 }}>
              {isLinked
                ? data?.lastSyncAt
                  ? `Auto-synced at ${data.lastSyncAt}`
                  : `Linked to ${originHost} · syncing automatically`
                : `Sign in to your ${originHost} account to view live credits and packs.`}
            </div>
          </div>

          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            {!isLinked ? (
              <button type="button" className="zbBtn zbBtn--primary" onClick={onGoToAccount}>
                <span>Link Account</span>
              </button>
            ) : null}
            <button type="button" className="zbBtn zbBtn--primary" onClick={handleOpenBuyCredits}>
              <CreditCard size={14} />
              <span>Buy Credits</span>
              <ExternalLink size={12} />
            </button>
          </div>
        </div>
      </div>

      {notice ? (
        <div className="zbBillingNotice zbBillingNotice--warn" role="status">
          <AlertCircle size={15} style={{ flexShrink: 0, marginTop: 1 }} />
          <span>{notice}</span>
        </div>
      ) : null}

      {/* Buy Credits */}
      <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: 10 }}>
          <div>
            <strong style={{ fontSize: 14, color: "var(--ink)" }}>Buy Credits</strong>
            <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
              Stripe checkout opens in your browser at {originHost}/dashboard?tab=credits.
            </div>
          </div>
        </div>

        {packs.length > 0 ? (
          <div className="zbBillingPackGrid">
            {packs.map((pack) => (
              <button
                key={pack.id}
                type="button"
                className={`zbBillingPackBtn${pack.popular ? " zbBillingPackBtn--popular" : ""}`}
                onClick={handleOpenBuyCredits}
              >
                {(pack.bonusPct ?? 0) > 0 ? (
                  <span className="zbBillingPackBadge">+{pack.bonusPct}% bonus</span>
                ) : pack.popular ? (
                  <span className="zbBillingPackBadge">Popular</span>
                ) : null}
                <span className="zbBillingPackAmount">US${pack.priceUsd}</span>
                <span className="zbBillingPackSub">
                  {pack.credits.toLocaleString("en-US")} credits · {pack.label}
                </span>
                <span className="zbBillingPackAction">
                  <span>{data?.stripeEnabled ? "Buy credits" : "View on web"}</span>
                  <ExternalLink size={11} />
                </span>
              </button>
            ))}
          </div>
        ) : (
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap", padding: "12px 14px", borderRadius: 10, border: "1px solid var(--border)", background: "var(--bg-surface-2)" }}>
            <span className="zbMuted" style={{ fontSize: 12.5 }}>
              {isLinked
                ? "Open the credits page in your browser to view available packs and complete checkout."
                : "Sign in to load your live credit packs, or open the credits dashboard directly in your browser."}
            </span>
            <button type="button" className="zbBtn zbBtn--primary" onClick={handleOpenBuyCredits}>
              <ExternalLink size={13} />
              <span>Open Credits Page</span>
            </button>
          </div>
        )}

        {orders.length > 0 ? (
          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            <span className="zbMuted" style={{ fontSize: 11.5, fontWeight: 600 }}>
              Recent orders
            </span>
            {orders.slice(0, 5).map((o, i) => (
              <div
                key={o.id ?? i}
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  padding: "7px 10px",
                  borderRadius: 8,
                  border: "1px solid var(--border)",
                  background: "var(--bg-surface-2)",
                  fontSize: 12,
                }}
              >
                <strong style={{ color: "var(--ink)" }}>
                  {Number(o.credits ?? 0).toLocaleString("en-US")} credits · US${o.priceUsd ?? 0}
                </strong>
                <span className="zbMuted">
                  {(o.status || "pending").toUpperCase()}
                  {o.createdAt ? ` · ${new Date(o.createdAt).toLocaleDateString()}` : ""}
                </span>
              </div>
            ))}
          </div>
        ) : null}
      </div>

      {/* Automatic Top-Up */}
      <form
        className="zbCard"
        onSubmit={(e) => void handleSaveAutoTopUp(e)}
        style={{ display: "flex", flexDirection: "column", gap: 14 }}
      >
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 14 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <Zap size={17} style={{ color: "var(--accent)", flexShrink: 0 }} />
            <div>
              <strong style={{ fontSize: 14, color: "var(--ink)" }}>Automatic Top-Up</strong>
              <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
                Save your preferred balance threshold and top-up rules.
              </div>
            </div>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={autoEnabled}
            aria-label="Toggle automatic top-up"
            className={`zbSwitch${autoEnabled ? " zbSwitch--on" : ""}`}
            onClick={() => {
              setAutoEnabled((v) => !v);
              setTopUpStatus(null);
            }}
          >
            <span className="zbSwitchThumb" />
          </button>
        </div>

        <div className="zbBillingTopUpGrid">
          <div className="zbBillingField">
            <label htmlFor="billing-topup-threshold">When balance drops below</label>
            <div className="zbBillingCurrencyWrap">
              <span className="zbBillingCurrencyPrefix">$</span>
              <input
                id="billing-topup-threshold"
                type="number"
                min={1}
                max={10000}
                step={1}
                className="zbInput"
                value={thresholdDraft}
                onChange={(e) => {
                  setThresholdDraft(e.target.value);
                  setTopUpStatus(null);
                }}
              />
            </div>
          </div>

          <div className="zbBillingField">
            <label htmlFor="billing-topup-amount">Automatically add</label>
            <div className="zbBillingCurrencyWrap">
              <span className="zbBillingCurrencyPrefix">$</span>
              <input
                id="billing-topup-amount"
                type="number"
                min={5}
                max={10000}
                step={1}
                className="zbInput"
                value={amountDraft}
                onChange={(e) => {
                  setAmountDraft(e.target.value);
                  setTopUpStatus(null);
                }}
              />
            </div>
          </div>

          <div className="zbBillingField">
            <label htmlFor="billing-topup-cap">Monthly safety cap (optional)</label>
            <div className="zbBillingCurrencyWrap">
              <span className="zbBillingCurrencyPrefix">$</span>
              <input
                id="billing-topup-cap"
                type="number"
                min={5}
                max={50000}
                step={1}
                className="zbInput"
                placeholder="No cap"
                value={monthlyCapDraft}
                onChange={(e) => {
                  setMonthlyCapDraft(e.target.value);
                  setTopUpStatus(null);
                }}
              />
            </div>
          </div>
        </div>

        <div className="zbBillingNotice">
          <ShieldCheck size={14} style={{ flexShrink: 0, marginTop: 2 }} />
          <span>
            Automatic top-up preferences are saved locally; billing and Stripe checkout happen on{" "}
            <strong>{originHost}/dashboard?tab=credits</strong>.
          </span>
        </div>

        <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
          <button
            type="submit"
            className="zbBtn zbBtn--primary"
            disabled={savingTopUp || !backendOnline}
          >
            {savingTopUp ? <Loader2 size={14} className="zbSpin" /> : <Check size={14} />}
            <span>Save automatic top-up</span>
          </button>
          <button type="button" className="zbBtn" onClick={handleOpenBuyCredits}>
            <ExternalLink size={13} />
            <span>Open credits dashboard</span>
          </button>
        </div>

        {topUpStatus ? (
          <div
            style={{
              fontSize: 12,
              color: topUpStatus.ok ? "var(--ok)" : "var(--err)",
              display: "flex",
              alignItems: "center",
              gap: 6,
            }}
          >
            {topUpStatus.ok ? <Check size={13} /> : <AlertCircle size={13} />}
            <span>{topUpStatus.message}</span>
          </div>
        ) : null}
      </form>
    </div>
  );
}
