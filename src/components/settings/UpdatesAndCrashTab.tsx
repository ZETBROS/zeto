import { useCallback, useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  AlertTriangle,
  CheckCircle2,
  Download,
  ExternalLink,
  Loader2,
  RefreshCw,
  RotateCw,
  Send,
} from "lucide-react";
import { api } from "../../lib/api";
import { APP_VERSION } from "../../lib/appVersion";
import {
  broadcastUpdateResult,
  getCachedUpdateCheck,
  type UpdaterCheckResult,
  type UpdaterStatus,
} from "../../lib/api/apiSystem";

function buildGithubBugUrl(version: string, title: string, description: string): string {
  const params = new URLSearchParams({
    template: "bug_report.yml",
    title: title ? `[Bug]: ${title}` : "[Bug]: ",
    version,
    description,
  });
  return `https://github.com/ZETBROS/zeto/issues/new?${params.toString()}`;
}

async function openExternalLink(url: string): Promise<void> {
  if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
    try {
      await openUrl(url);
      return;
    } catch {
      // Fallback to browser window open below.
    }
  }
  window.open(url, "_blank", "noopener,noreferrer");
}

export function UpdatesAndCrashTab({
  backendOnline,
}: {
  readonly backendOnline: boolean;
}) {
  const [updaterStatus, setUpdaterStatus] = useState<UpdaterStatus | null>(null);
  const [updateCheck, setUpdateCheck] = useState<UpdaterCheckResult | null>(() => getCachedUpdateCheck());
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [installProgress, setInstallProgress] = useState(0);
  const [installPhase, setInstallPhase] = useState("");
  const [updateReadyVersion, setUpdateReadyVersion] = useState<string | null>(null);
  const [updaterError, setUpdaterError] = useState<string | null>(null);

  const [bugTitle, setBugTitle] = useState("");
  const [bugDesc, setBugDesc] = useState("");
  const [sendingBug, setSendingBug] = useState(false);
  const [bugNotice, setBugNotice] = useState<{
    readonly kind: "ok" | "info" | "err";
    readonly text: string;
    readonly githubUrl?: string;
  } | null>(null);

  const loadUpdater = useCallback(async () => {
    try {
      const status = await api.updater.getStatus();
      setUpdaterStatus(status);
    } catch {
      // Keep UI clean; user can retry via Check for Updates.
    }
  }, []);

  useEffect(() => {
    void loadUpdater();
  }, [loadUpdater]);

  const currentVersion = updaterStatus?.currentVersion || updateCheck?.currentVersion || APP_VERSION;

  async function handleCheckForUpdates() {
    setCheckingUpdate(true);
    setUpdaterError(null);
    try {
      const res = await api.updater.check();
      setUpdateCheck(res);
    } catch (err) {
      setUpdaterError(err instanceof Error ? err.message : "Could not check for updates.");
    } finally {
      setCheckingUpdate(false);
    }
  }

  async function handleDownloadAndInstall() {
    setInstallingUpdate(true);
    setUpdaterError(null);
    setInstallProgress(0);
    setInstallPhase("downloading");
    try {
      const res = await api.updater.downloadAndInstall((ev) => {
        setInstallPhase(ev.phase);
        if (typeof ev.percent === "number") {
          setInstallProgress(Math.round(ev.percent));
        }
      });
      if (res.installed) {
        const installedVersion = res.version || updateCheck?.version || currentVersion;
        setUpdateReadyVersion(installedVersion);
        broadcastUpdateResult({
          ok: true,
          configured: true,
          available: false,
          currentVersion: installedVersion,
        });
      } else {
        setUpdateCheck((prev) =>
          prev ? { ...prev, available: false, message: "You are up to date." } : prev,
        );
      }
    } catch (err) {
      setUpdaterError(err instanceof Error ? err.message : "Could not install update.");
    } finally {
      setInstallingUpdate(false);
    }
  }

  async function handleSendBug(e: React.FormEvent) {
    e.preventDefault();
    const title = bugTitle.trim();
    const description = bugDesc.trim();
    if (!title && !description) return;

    setSendingBug(true);
    setBugNotice(null);
    const githubUrl = buildGithubBugUrl(currentVersion, title, description);

    if (!backendOnline) {
      await openExternalLink(githubUrl);
      setSendingBug(false);
      setBugNotice({
        kind: "info",
        text: "Opened bug report form in your browser so it reaches us right away.",
      });
      return;
    }

    try {
      const res = await api.crashReports.submitBug({ title, description });
      if (res.delivered) {
        setBugTitle("");
        setBugDesc("");
        setBugNotice({
          kind: "ok",
          text: "Bug report sent — thank you!",
        });
      } else if (res.remoteConfigured) {
        setBugNotice({
          kind: "err",
          text: res.sendError || "Could not deliver the report right now. You can send it via GitHub instead.",
          githubUrl,
        });
      } else {
        setBugNotice({
          kind: "info",
          text: "Direct sending isn't connected yet. Click below to submit it straight to ZetBros.",
          githubUrl,
        });
      }
    } catch (err) {
      setBugNotice({
        kind: "err",
        text: err instanceof Error ? err.message : "Could not send bug report.",
        githubUrl,
      });
    } finally {
      setSendingBug(false);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      {/* Software Updates */}
      <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <RefreshCw size={17} style={{ color: "var(--accent)", flexShrink: 0 }} />
            <div>
              <strong style={{ fontSize: 14, color: "var(--ink)" }}>Software Updates</strong>
              <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
                Version <code style={{ fontFamily: "var(--font-mono)" }}>v{currentVersion}</code>
              </div>
            </div>
          </div>

          <button
            type="button"
            className="zbBtn zbBtn--primary"
            disabled={checkingUpdate || installingUpdate}
            onClick={() => void handleCheckForUpdates()}
          >
            {checkingUpdate ? <Loader2 size={14} className="zbSpin" /> : <RefreshCw size={14} />}
            <span>Check for Updates</span>
          </button>
        </div>

        {updaterError ? (
          <div style={{ fontSize: 12.5, color: "var(--err)", display: "flex", alignItems: "center", gap: 6 }}>
            <AlertTriangle size={14} style={{ flexShrink: 0 }} />
            <span>{updaterError}</span>
          </div>
        ) : null}

        {updateReadyVersion ? (
          <div
            style={{
              padding: "12px",
              borderRadius: 10,
              border: "1px solid var(--ok)",
              background: "var(--bg-surface-2)",
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              gap: 12,
            }}
          >
            <div style={{ fontSize: 13, color: "var(--ink)" }}>
              <strong>Zeto v{updateReadyVersion} is ready.</strong> Restart to finish updating.
            </div>
            <button
              type="button"
              className="zbBtn zbBtn--primary"
              onClick={() => void api.updater.restart()}
            >
              <RotateCw size={14} />
              <span>Restart Now</span>
            </button>
          </div>
        ) : updateCheck?.available ? (
          <div
            style={{
              padding: "12px",
              borderRadius: 10,
              border: "1px solid var(--accent)",
              background: "var(--bg-surface-2)",
              display: "flex",
              flexDirection: "column",
              gap: 10,
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12 }}>
              <div>
                <strong style={{ fontSize: 13.5, color: "var(--ink)" }}>
                  Update available: v{updateCheck.version}
                </strong>
                {updateCheck.date ? (
                  <span className="zbMuted" style={{ fontSize: 12, marginLeft: 8 }}>
                    {updateCheck.date}
                  </span>
                ) : null}
              </div>
              <button
                type="button"
                className="zbBtn zbBtn--primary"
                disabled={installingUpdate}
                onClick={() => void handleDownloadAndInstall()}
              >
                {installingUpdate ? <Loader2 size={14} className="zbSpin" /> : <Download size={14} />}
                <span>
                  {installingUpdate
                    ? `${installPhase === "installing" ? "Installing" : "Downloading"}…`
                    : "Download & Install"}
                </span>
              </button>
            </div>
            {updateCheck.body ? (
              <pre
                style={{
                  margin: 0,
                  padding: "8px 10px",
                  borderRadius: 8,
                  background: "var(--bg-surface)",
                  border: "1px solid var(--border)",
                  fontSize: 12,
                  whiteSpace: "pre-wrap",
                  color: "var(--ink-secondary)",
                  maxHeight: 160,
                  overflow: "auto",
                }}
              >
                {updateCheck.body}
              </pre>
            ) : null}
            {installingUpdate ? (
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                <div style={{ height: 6, borderRadius: 99, background: "var(--border)", overflow: "hidden" }}>
                  <div
                    style={{
                      width: `${Math.max(4, installProgress)}%`,
                      height: "100%",
                      background: "var(--accent)",
                      transition: "width 180ms ease",
                    }}
                  />
                </div>
                <span className="zbMuted" style={{ fontSize: 11.5 }}>
                  {installPhase === "installing" ? "Installing update…" : `${installProgress}% downloaded`}
                </span>
              </div>
            ) : null}
          </div>
        ) : updateCheck ? (
          <div style={{ fontSize: 12.5, color: "var(--ink-secondary)", display: "flex", alignItems: "center", gap: 6 }}>
            <CheckCircle2
              size={14}
              style={{
                color: updateCheck.ok && updateCheck.configured ? "var(--ok)" : "var(--ink-muted)",
                flexShrink: 0,
              }}
            />
            <span>
              {updateCheck.ok && updateCheck.configured
                ? "You are up to date."
                : updateCheck.message || "Could not check for updates right now."}
            </span>
          </div>
        ) : null}
      </div>

      {/* Bug Report */}
      <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        <div>
          <strong style={{ fontSize: 14, color: "var(--ink)" }}>Bug Report</strong>
          <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
            Tell us what went wrong and send it to the ZetBros team.
          </div>
        </div>

        <form onSubmit={(e) => void handleSendBug(e)} style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <input
            type="text"
            className="zbInput"
            placeholder="Short summary"
            value={bugTitle}
            onChange={(e) => setBugTitle(e.target.value)}
            disabled={sendingBug}
            aria-label="Bug report title"
          />
          <textarea
            className="zbInput"
            rows={4}
            placeholder="What happened and steps to reproduce…"
            value={bugDesc}
            onChange={(e) => setBugDesc(e.target.value)}
            disabled={sendingBug}
            style={{ resize: "vertical" }}
            aria-label="Bug report description"
          />
          <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
            <button
              type="submit"
              className="zbBtn zbBtn--primary"
              disabled={sendingBug || (!bugTitle.trim() && !bugDesc.trim())}
            >
              {sendingBug ? <Loader2 size={14} className="zbSpin" /> : <Send size={14} />}
              <span>Send Bug Report</span>
            </button>
          </div>
        </form>

        {bugNotice ? (
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <div
              style={{
                fontSize: 12.5,
                color:
                  bugNotice.kind === "ok"
                    ? "var(--ok)"
                    : bugNotice.kind === "err"
                      ? "var(--err)"
                      : "var(--ink-secondary)",
              }}
            >
              {bugNotice.text}
            </div>
            {bugNotice.githubUrl ? (
              <div>
                <button
                  type="button"
                  className="zbBtn"
                  onClick={() => void openExternalLink(bugNotice.githubUrl!)}
                >
                  <ExternalLink size={14} />
                  <span>Submit on GitHub</span>
                </button>
              </div>
            ) : null}
          </div>
        ) : null}
      </div>
    </div>
  );
}
