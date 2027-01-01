import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { AlertCircle, ArrowDownCircle, CheckCircle2, Loader2, RotateCw, X } from "lucide-react";
import { api } from "../../lib/api";
import { getCachedUpdateCheck, type UpdaterCheckResult } from "../../lib/api/apiSystem";

const INITIAL_CHECK_DELAY_MS = 500;
const PERIODIC_CHECK_INTERVAL_MS = 30 * 60 * 1_000;
const AUTO_RESTART_DELAY_MS = 1_200;

function formatMb(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function SidebarUpdateControl() {
  const [availableUpdate, setAvailableUpdate] = useState<UpdaterCheckResult | null>(() => {
    const cached = getCachedUpdateCheck();
    return cached?.available && cached.version ? cached : null;
  });
  const [modalOpen, setModalOpen] = useState(false);
  const [phase, setPhase] = useState<"idle" | "downloading" | "installing" | "restarting" | "error">("idle");
  const [percent, setPercent] = useState(0);
  const [downloadedBytes, setDownloadedBytes] = useState(0);
  const [totalBytes, setTotalBytes] = useState(0);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const busyRef = useRef(false);
  const restartTimerRef = useRef<number | null>(null);

  const checkSilently = useCallback(async () => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) return;
    if (busyRef.current) return;
    try {
      const res = await api.updater.check();
      if (res.available && res.version) {
        setAvailableUpdate(res);
      } else {
        setAvailableUpdate(null);
      }
    } catch {
      // Keep sidebar quiet when offline or no release feed exists yet.
    }
  }, []);

  useEffect(() => {
    const startTimer = window.setTimeout(() => {
      void checkSilently();
    }, INITIAL_CHECK_DELAY_MS);
    const interval = window.setInterval(() => {
      void checkSilently();
    }, PERIODIC_CHECK_INTERVAL_MS);
    const onManualTrigger = () => {
      void checkSilently();
    };
    const onUpdateResult = (event: Event) => {
      const detail = (event as CustomEvent<UpdaterCheckResult>).detail;
      if (detail?.available && detail.version) {
        setAvailableUpdate(detail);
      } else if (detail && !detail.available) {
        setAvailableUpdate(null);
      }
    };
    window.addEventListener("zeto:update-check", onManualTrigger);
    window.addEventListener("zeto:update-result", onUpdateResult);
    window.addEventListener("online", onManualTrigger);
    return () => {
      window.clearTimeout(startTimer);
      window.clearInterval(interval);
      window.removeEventListener("zeto:update-check", onManualTrigger);
      window.removeEventListener("zeto:update-result", onUpdateResult);
      window.removeEventListener("online", onManualTrigger);
      if (restartTimerRef.current !== null) {
        window.clearTimeout(restartTimerRef.current);
      }
    };
  }, [checkSilently]);

  const startInstall = useCallback(async () => {
    if (busyRef.current) return;
    busyRef.current = true;
    setModalOpen(true);
    setErrorMsg(null);
    setPercent(0);
    setDownloadedBytes(0);
    setTotalBytes(0);
    setPhase("downloading");

    try {
      const res = await api.updater.downloadAndInstall((ev) => {
        if (typeof ev.percent === "number") {
          setPercent(Math.max(0, Math.min(100, Math.round(ev.percent))));
        }
        if (typeof ev.downloaded === "number") {
          setDownloadedBytes(ev.downloaded);
        }
        if (typeof ev.total === "number") {
          setTotalBytes(ev.total);
        }
        if (ev.phase === "installing") {
          setPhase("installing");
          setPercent(100);
        } else if (ev.phase === "ready") {
          setPhase("restarting");
          setPercent(100);
        }
      });

      if (res.installed) {
        setPhase("restarting");
        setPercent(100);
        restartTimerRef.current = window.setTimeout(() => {
          void api.updater.restart();
        }, AUTO_RESTART_DELAY_MS);
      } else {
        busyRef.current = false;
        setPhase("idle");
        setModalOpen(false);
        setAvailableUpdate(null);
      }
    } catch (err) {
      busyRef.current = false;
      setPhase("error");
      setErrorMsg(err instanceof Error ? err.message : "Could not download or install the update.");
    }
  }, []);

  if (!availableUpdate?.available || !availableUpdate.version) {
    return null;
  }

  const version = availableUpdate.version;
  const isBusy = phase === "downloading" || phase === "installing" || phase === "restarting";
  const barWidth = phase === "error" ? 100 : Math.max(phase === "downloading" ? 4 : 100, percent);

  return (
    <div className="zbUpdateControl">
      <button
        type="button"
        className={`zbUpdateQuickBtn${isBusy ? " zbUpdateQuickBtn--busy" : ""}`}
        onClick={() => {
          if (phase === "idle" || phase === "error") {
            void startInstall();
          } else {
            setModalOpen(true);
          }
        }}
        title={`Update available: v${version} — click to download & install`}
        aria-label={`Update to Zeto v${version}`}
      >
        {isBusy ? (
          <Loader2 size={16} className="zbSpin" />
        ) : (
          <ArrowDownCircle size={16} />
        )}
      </button>

      {modalOpen && typeof document !== "undefined"
        ? createPortal(
            <div
              className="zbUpdateBackdrop"
              role="dialog"
              aria-modal="true"
              aria-label={`Updating Zeto to v${version}`}
            >
              <div className="zbUpdateModal">
                {phase === "error" || phase === "idle" ? (
                  <button
                    type="button"
                    className="zbMiniIconBtn zbUpdateModalClose"
                    aria-label="Close update dialog"
                    onClick={() => setModalOpen(false)}
                  >
                    <X size={15} />
                  </button>
                ) : null}

                <div className="zbUpdateOrbWrap" aria-hidden="true">
                  <div
                    className={`zbUpdateOrbRing${
                      phase === "restarting"
                        ? " zbUpdateOrbRing--ok"
                        : phase === "error"
                          ? " zbUpdateOrbRing--err"
                          : ""
                    }`}
                  />
                  <img
                    src="/brand/zetbros-o.png"
                    alt=""
                    className="zbUpdateOrbLogo"
                  />
                </div>

                <div className="zbUpdateModalText">
                  <h2 className="zbUpdateModalTitle">
                    {phase === "restarting"
                      ? `Ready: Zeto v${version}`
                      : phase === "error"
                        ? "Update failed"
                        : `Updating to Zeto v${version}`}
                  </h2>
                  <p className="zbUpdateModalSub">
                    {phase === "downloading"
                      ? totalBytes > 0
                        ? `Downloading… ${percent}% (${formatMb(downloadedBytes)} / ${formatMb(totalBytes)})`
                        : `Downloading… ${percent}%`
                      : phase === "installing"
                        ? "Verifying signature & installing…"
                        : phase === "restarting"
                          ? "Restarting Zeto automatically to apply update…"
                          : errorMsg || "Preparing update…"}
                  </p>
                </div>

                <div className="zbUpdateProgressTrack zbUpdateProgressTrack--lg" aria-hidden={phase === "error"}>
                  <div
                    className="zbUpdateProgressFill"
                    style={{
                      width: `${barWidth}%`,
                      background:
                        phase === "error"
                          ? "var(--err)"
                          : phase === "restarting"
                            ? "var(--ok)"
                            : "var(--accent)",
                    }}
                  />
                </div>

                <div className="zbUpdateModalStatusRow">
                  {phase === "restarting" ? (
                    <>
                      <CheckCircle2 size={14} style={{ color: "var(--ok)" }} />
                      <span>Verified and installed</span>
                    </>
                  ) : phase === "error" ? (
                    <>
                      <AlertCircle size={14} style={{ color: "var(--err)" }} />
                      <span>Signature or download interrupted</span>
                    </>
                  ) : (
                    <>
                      <Loader2 size={14} className="zbSpin" style={{ color: "var(--accent)" }} />
                      <span>{phase === "installing" ? "Installing" : `${percent}%`}</span>
                    </>
                  )}
                </div>

                {phase === "restarting" ? (
                  <button
                    type="button"
                    className="zbBtn zbBtn--primary zbUpdateModalBtn"
                    onClick={() => void api.updater.restart()}
                  >
                    <RotateCw size={14} />
                    <span>Restart now</span>
                  </button>
                ) : phase === "error" ? (
                  <button
                    type="button"
                    className="zbBtn zbBtn--primary zbUpdateModalBtn"
                    onClick={() => void startInstall()}
                  >
                    <ArrowDownCircle size={14} />
                    <span>Retry update</span>
                  </button>
                ) : null}
              </div>
            </div>,
            document.body,
          )
        : null}
    </div>
  );
}
