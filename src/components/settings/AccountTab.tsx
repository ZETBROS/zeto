import { useCallback, useEffect, useState } from "react";
import {
  AlertCircle,
  Check,
  CreditCard,
  ExternalLink,
  Globe,
  Loader2,
  LogOut,
  Mail,
  Trash2,
  User,
  X,
} from "lucide-react";
import {
  billingApi,
  DEFAULT_ACCOUNT_ORIGIN,
  openExternalUrl,
  type AccountBillingResponse,
} from "../../lib/api/apiBilling";
import type { OAuthConnectionItem } from "../../types";
import { pickFolderFromSystem } from "../center/helpers";
import "../../styles/billing.css";

function fmtCredits(val: number | null | undefined): string {
  if (typeof val !== "number" || !Number.isFinite(val)) return "—";
  return val.toLocaleString("en-US", { maximumFractionDigits: 2 });
}

function fmtCompactCount(v: number | null | undefined): string {
  if (typeof v !== "number" || !Number.isFinite(v)) return "—";
  if (v >= 1_000_000) return `${(v / 1_000_000).toFixed(2)}M`;
  if (v >= 1_000) return `${(v / 1_000).toFixed(1)}k`;
  return String(Math.round(v));
}

function fmtExpiry(iso: string): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleDateString("en-US", { month: "short", day: "numeric", year: "numeric" });
}

export function AccountTab({
  signedIn,
  email,
  nickname,
  defaultChatFolder,
  backendOnline,
  onSaveNickname,
  onAccountSynced,
  onLogout,
  onDeleteAccount,
  onChangeDefaultChatFolder,
  onGoToBilling,
  onNotify,
}: {
  readonly signedIn: boolean;
  readonly email: string;
  readonly nickname: string;
  readonly defaultChatFolder: string;
  readonly backendOnline: boolean;
  readonly oauthConnections?: readonly OAuthConnectionItem[];
  readonly onSaveNickname: (
    next: string,
  ) => Promise<{ readonly ok: boolean; readonly error?: string }>;
  readonly onStartOAuth?: (id: string) => Promise<unknown>;
  readonly onRefreshOAuth?: () => Promise<void>;
  readonly onAccountSynced?: (payload: {
    readonly signedIn: boolean;
    readonly email: string;
    readonly connections?: readonly OAuthConnectionItem[];
  }) => void;
  readonly onLogout: () => void;
  readonly onDeleteAccount: () => void;
  readonly onChangeDefaultChatFolder?: (folder: string) => void;
  readonly onGoToBilling: () => void;
  readonly onNotify?: (msg: string) => void;
}) {
  const [nameDraft, setNameDraft] = useState(nickname);
  const [nameStatus, setNameStatus] = useState<
    | { readonly kind: "idle" }
    | { readonly kind: "saved"; readonly message: string }
    | { readonly kind: "error"; readonly message: string }
  >({ kind: "idle" });
  const [savingName, setSavingName] = useState(false);

  const [defaultFolderDraft, setDefaultFolderDraft] = useState(defaultChatFolder);

  const [billing, setBilling] = useState<AccountBillingResponse | null>(null);
  const [syncFeedback, setSyncFeedback] = useState<{
    readonly ok: boolean;
    readonly message: string;
  } | null>(null);

  const [flowPhase, setFlowPhase] = useState<"idle" | "waiting" | "exchanging">("idle");
  const [connectUrl, setConnectUrl] = useState("");
  const [startingSignIn, setStartingSignIn] = useState(false);

  const isLinked = signedIn || Boolean(billing?.linked);
  const displayOrigin = (() => {
    try {
      return new URL(billing?.accountOrigin || DEFAULT_ACCOUNT_ORIGIN).host;
    } catch {
      return "zeto.zetbros.com";
    }
  })();

  useEffect(() => {
    setNameDraft(nickname);
  }, [nickname]);

  useEffect(() => {
    setDefaultFolderDraft(defaultChatFolder);
  }, [defaultChatFolder]);

  const loadBilling = useCallback(async () => {
    if (!backendOnline) return;
    try {
      const res = await billingApi.getBilling();
      setBilling(res);
      if (res.signedIn !== signedIn) {
        onAccountSynced?.({ signedIn: res.signedIn, email: res.email });
      }
    } catch {
      // stay honest with empty state
    }
  }, [backendOnline, signedIn, onAccountSynced]);

  useEffect(() => {
    void loadBilling();
  }, [loadBilling]);

  // Listen to SSE-forwarded auth events from useBootstrapAndEvents.
  useEffect(() => {
    function onAuthEvent(ev: Event) {
      const detail = (ev as CustomEvent<{
        readonly signedIn?: boolean;
        readonly email?: string;
        readonly flowState?: string;
        readonly error?: string;
        readonly billing?: AccountBillingResponse;
      }>).detail;
      if (detail?.billing) setBilling(detail.billing);
      if (detail?.flowState === "connected") {
        setFlowPhase("idle");
        setConnectUrl("");
        setSyncFeedback({ ok: true, message: `Connected to ${displayOrigin}.` });
        onNotify?.(`Connected to ${displayOrigin}`);
      } else if (detail?.flowState === "expired" || detail?.flowState === "error") {
        setFlowPhase("idle");
        setConnectUrl("");
        if (detail.error) {
          setSyncFeedback({ ok: false, message: detail.error });
        }
      } else if (detail?.signedIn === false) {
        setFlowPhase("idle");
      }
    }
    window.addEventListener("zeto-account-auth-changed", onAuthEvent);
    return () => window.removeEventListener("zeto-account-auth-changed", onAuthEvent);
  }, [displayOrigin, onNotify]);

  // Poll loopback sign-in status while waiting/exchanging as a reliable fallback.
  useEffect(() => {
    if (!backendOnline || flowPhase === "idle") return;
    let stopped = false;
    const timer = window.setInterval(() => {
      void billingApi
        .getDesktopLoginStatus()
        .then((res) => {
          if (stopped) return;
          if (res.billing) setBilling(res.billing);
          if (res.state === "waiting" || res.state === "exchanging") {
            setFlowPhase(res.state);
            return;
          }
          setFlowPhase("idle");
          setConnectUrl("");
          if (res.state === "connected" || res.signedIn) {
            onAccountSynced?.({ signedIn: true, email: res.email || res.billing.email });
            setSyncFeedback({ ok: true, message: `Connected to ${displayOrigin}.` });
          } else if (res.error) {
            setSyncFeedback({ ok: false, message: res.error });
          }
        })
        .catch(() => undefined);
    }, 1200);
    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  }, [backendOnline, flowPhase, displayOrigin, onAccountSynced]);

  async function handleSubmitName(e: React.FormEvent) {
    e.preventDefault();
    const trimmed = nameDraft.trim();
    if (!trimmed) {
      setNameStatus({ kind: "error", message: "Preferred name cannot be empty." });
      return;
    }
    setSavingName(true);
    try {
      const res = await onSaveNickname(trimmed);
      if (res.ok) {
        setNameStatus({ kind: "saved", message: "Preferred name saved." });
      } else {
        setNameStatus({ kind: "error", message: res.error || "Could not save preferred name." });
      }
    } finally {
      setSavingName(false);
    }
  }

  async function handleStartSignIn() {
    if (!backendOnline) {
      setSyncFeedback({ ok: false, message: "Backend is offline. Start Zeto and try again." });
      return;
    }
    setStartingSignIn(true);
    setSyncFeedback(null);
    try {
      const res = await billingApi.startDesktopLogin();
      setConnectUrl(res.connectUrl);
      setFlowPhase("waiting");
      openExternalUrl(res.connectUrl);
      setSyncFeedback({
        ok: true,
        message: `Opened ${displayOrigin} in your browser. Complete sign-in there (link expires in ${res.expiresInSecs}s).`,
      });
    } catch (err) {
      setFlowPhase("idle");
      setSyncFeedback({
        ok: false,
        message: err instanceof Error ? err.message : `Could not start ${displayOrigin} sign-in.`,
      });
    } finally {
      setStartingSignIn(false);
    }
  }

  async function handleCancelSignIn() {
    setFlowPhase("idle");
    setConnectUrl("");
    setSyncFeedback(null);
    if (backendOnline) {
      await billingApi.cancelDesktopLogin().catch(() => undefined);
    }
  }

  const displayEmail = email || billing?.email || "";
  const displayName = billing?.displayName || billing?.handle || "";
  const usageObj = billing?.usage ?? {};
  const hasUsageTokens =
    typeof usageObj.totalInputTokens === "number" ||
    typeof usageObj.totalOutputTokens === "number";
  const total30dTokens = hasUsageTokens
    ? (usageObj.totalInputTokens ?? 0) + (usageObj.totalOutputTokens ?? 0)
    : null;
  const byModel = Array.isArray(usageObj.byModel) ? usageObj.byModel : [];
  const expiryLabel = fmtExpiry(billing?.expiresAt ?? "");

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      {/* Always-visible Preferred Name card */}
      <form
        className="zbCard"
        onSubmit={(e) => {
          void handleSubmitName(e);
        }}
        style={{ display: "flex", flexDirection: "column", gap: 10 }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <User size={17} style={{ color: "var(--accent)", flexShrink: 0 }} />
          <div>
            <strong style={{ fontSize: 14, color: "var(--ink)" }}>Preferred Name</strong>
            <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
              Always available locally and when signed in. Shown in your profile menu.
            </div>
          </div>
        </div>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <input
            id="settings-account-nickname"
            type="text"
            className="zbInput"
            style={{ flex: 1 }}
            value={nameDraft}
            maxLength={64}
            placeholder="Enter your preferred name…"
            onChange={(e) => {
              setNameDraft(e.target.value);
              if (nameStatus.kind !== "idle") setNameStatus({ kind: "idle" });
            }}
          />
          <button
            type="submit"
            className="zbBtn zbBtn--primary"
            disabled={savingName || !nameDraft.trim() || nameDraft.trim() === nickname.trim()}
          >
            {savingName ? <Loader2 size={14} className="zbSpin" /> : <Check size={14} />}
            <span>Save</span>
          </button>
        </div>
        {nameStatus.kind === "saved" ? (
          <div style={{ fontSize: 12, color: "var(--ok)", display: "flex", alignItems: "center", gap: 5 }}>
            <Check size={13} />
            <span>{nameStatus.message}</span>
          </div>
        ) : nameStatus.kind === "error" ? (
          <div style={{ fontSize: 12, color: "var(--err)", display: "flex", alignItems: "center", gap: 5 }}>
            <AlertCircle size={13} />
            <span>{nameStatus.message}</span>
          </div>
        ) : null}
      </form>

      {/* Browser-based RFC 8252 PKCE sign-in with zeto.zetbros.com (no password input in app) */}
      <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: 12 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <Globe size={17} style={{ color: "var(--accent)", flexShrink: 0 }} />
            <div>
              <strong style={{ fontSize: 14, color: "var(--ink)" }}>ZetBros Account</strong>
              <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
                Link your {displayOrigin} account securely in your browser to sync credits and usage.
              </div>
            </div>
          </div>
          <span className={`zbAcctOriginBadge${isLinked ? " zbAcctOriginBadge--ok" : ""}`}>
            {isLinked ? "Linked" : displayOrigin}
          </span>
        </div>

        {!isLinked ? (
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
            <button
              type="button"
              className="zbBtn zbBtn--primary"
              disabled={startingSignIn || flowPhase === "exchanging"}
              onClick={() => void handleStartSignIn()}
            >
              {startingSignIn || flowPhase !== "idle" ? (
                <Loader2 size={14} className="zbSpin" />
              ) : (
                <ExternalLink size={14} />
              )}
              <span>
                {flowPhase === "exchanging"
                  ? "Finishing sign-in…"
                  : flowPhase === "waiting"
                    ? "Waiting for browser…"
                    : `Sign in with ${displayOrigin}`}
              </span>
            </button>
            {flowPhase === "waiting" && connectUrl ? (
              <button
                type="button"
                className="zbBtn"
                onClick={() => openExternalUrl(connectUrl)}
              >
                <ExternalLink size={13} />
                <span>Reopen browser</span>
              </button>
            ) : null}
            {flowPhase !== "idle" ? (
              <button
                type="button"
                className="zbBtn"
                onClick={() => void handleCancelSignIn()}
              >
                <X size={13} />
                <span>Cancel</span>
              </button>
            ) : null}
          </div>
        ) : (
          <>
            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 10,
                flexWrap: "wrap",
                padding: "9px 12px",
                borderRadius: 10,
                border: "1px solid var(--border)",
                background: "var(--bg-surface-2)",
              }}
            >
              <div style={{ display: "flex", alignItems: "center", gap: 9, minWidth: 0 }}>
                <Mail size={15} style={{ color: "var(--accent)", flexShrink: 0 }} />
                <div style={{ minWidth: 0 }}>
                  <div style={{ fontSize: 13.5, color: "var(--ink)", fontWeight: 500 }}>
                    {displayEmail || displayName || "Connected account"}
                  </div>
                  <div className="zbMuted" style={{ fontSize: 11.5 }}>
                    {billing?.deviceName ? `${billing.deviceName}` : "Desktop linked"}
                    {expiryLabel ? ` · expires ${expiryLabel}` : ""}
                    {billing?.lastSyncAt ? ` · synced ${billing.lastSyncAt}` : ""}
                  </div>
                </div>
              </div>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <button
                  type="button"
                  className="zbBtn zbBtn--primary"
                  onClick={onGoToBilling}
                >
                  <CreditCard size={13} />
                  <span>Billing</span>
                </button>
              </div>
            </div>

            <div className="zbAcctSummaryGrid">
              <div className="zbAcctStatBox">
                <span className="zbAcctStatLabel">Credits Balance</span>
                <span className="zbAcctStatValue">
                  {fmtCredits(billing?.credits.balanceCredits)}
                </span>
                <span className="zbAcctStatSub">From {displayOrigin}</span>
              </div>
              <div className="zbAcctStatBox">
                <span className="zbAcctStatLabel">30d Usage</span>
                <span className="zbAcctStatValue">
                  {fmtCompactCount(total30dTokens)}
                </span>
                <span className="zbAcctStatSub">
                  {typeof usageObj.totalCredits === "number"
                    ? `${fmtCredits(usageObj.totalCredits)} credits spent`
                    : "Input + output tokens"}
                </span>
              </div>
              <div className="zbAcctStatBox">
                <span className="zbAcctStatLabel">30d Events</span>
                <span className="zbAcctStatValue">
                  {fmtCompactCount(usageObj.totalEvents)}
                </span>
                <span className="zbAcctStatSub">
                  {usageObj.topModel ? `Top: ${usageObj.topModel}` : "Last 30 days"}
                </span>
              </div>
            </div>

            {byModel.length > 0 ? (
              <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                <span className="zbMuted" style={{ fontSize: 11.5, fontWeight: 600 }}>
                  30d Usage by Model
                </span>
                {byModel.slice(0, 6).map((row) => (
                  <div
                    key={`${row.model}-${row.provider ?? ""}`}
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      gap: 10,
                      padding: "6px 10px",
                      borderRadius: 8,
                      border: "1px solid var(--border)",
                      background: "var(--bg-surface-2)",
                      fontSize: 12,
                    }}
                  >
                    <strong style={{ color: "var(--ink)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                      {row.model}
                      {row.provider ? <span className="zbMuted" style={{ fontWeight: 400 }}> ({row.provider})</span> : null}
                    </strong>
                    <span className="zbMuted" style={{ flexShrink: 0, fontVariantNumeric: "tabular-nums" }}>
                      {Math.round(row.requests)} calls · {fmtCredits(row.credits)} cr
                    </span>
                  </div>
                ))}
              </div>
            ) : null}

            {billing?.lastSyncStatus === "unavailable" && billing.lastSyncError ? (
              <div className="zbBillingNotice zbBillingNotice--warn">
                <AlertCircle size={14} style={{ flexShrink: 0, marginTop: 2 }} />
                <span>{billing.lastSyncError}</span>
              </div>
            ) : null}

            <div style={{ height: 1, background: "var(--border)" }} />

            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
              <div>
                <strong style={{ fontSize: 13.5, color: "var(--ink)" }}>Disconnect account</strong>
                <div className="zbMuted" style={{ fontSize: 12, marginTop: 2 }}>
                  Revokes this device token on {displayOrigin} and removes it from your system credential store while keeping your preferred name.
                </div>
              </div>
              <div style={{ display: "flex", gap: 8 }}>
                <button type="button" className="zbBtn" onClick={onLogout}>
                  <LogOut size={14} />
                  <span>Sign out</span>
                </button>
                <button type="button" className="zbBtn zbBtn--danger" onClick={onDeleteAccount}>
                  <Trash2 size={14} />
                  <span>Delete account</span>
                </button>
              </div>
            </div>
          </>
        )}

        {syncFeedback ? (
          <div
            style={{
              fontSize: 12,
              color: syncFeedback.ok ? "var(--ok)" : "var(--err)",
              display: "flex",
              alignItems: "center",
              gap: 6,
            }}
          >
            {syncFeedback.ok ? <Check size={13} /> : <AlertCircle size={13} />}
            <span>{syncFeedback.message}</span>
          </div>
        ) : null}
      </div>

      {/* Default Chat Folder card */}
      <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
        <div>
          <strong style={{ fontSize: 14, color: "var(--ink)" }}>Default Chat Folder</strong>
          <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
            Every new standalone chat starts in this folder. Leave blank to use your system home directory.
          </div>
        </div>
        <form
          style={{ display: "flex", gap: 8, alignItems: "center" }}
          onSubmit={(e) => {
            e.preventDefault();
            onChangeDefaultChatFolder?.(defaultFolderDraft.trim());
          }}
        >
          <input
            type="text"
            className="zbInput"
            style={{ flex: "1 1 auto", fontFamily: "var(--font-mono)", fontSize: 12.5 }}
            value={defaultFolderDraft}
            placeholder="Select or enter a folder path…"
            onChange={(e) => setDefaultFolderDraft(e.target.value)}
          />
          <button
            type="button"
            className="zbBtn"
            onClick={() =>
              void pickFolderFromSystem(
                (picked) => setDefaultFolderDraft(picked),
                () => undefined,
              )
            }
          >
            Browse
          </button>
          <button
            type="submit"
            className="zbBtn zbBtn--primary"
            disabled={defaultFolderDraft.trim() === defaultChatFolder.trim()}
          >
            <Check size={14} />
            <span>Save</span>
          </button>
          {defaultChatFolder.trim() ? (
            <button
              type="button"
              className="zbBtn"
              onClick={() => {
                setDefaultFolderDraft("");
                onChangeDefaultChatFolder?.("");
              }}
            >
              Reset
            </button>
          ) : null}
        </form>
      </div>
    </div>
  );
}
