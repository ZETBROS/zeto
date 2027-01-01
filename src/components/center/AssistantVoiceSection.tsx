import { useCallback, useEffect, useRef, useState } from "react";
import { Download, Loader2, Square, Volume2 } from "lucide-react";
import { api } from "../../lib/api";
import type { TtsStatusResponse, TtsVoiceInfo } from "../../types";

function fmtMb(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function AssistantVoiceSection({
  activeVoiceId,
  onSelectVoice,
}: {
  readonly activeVoiceId?: string;
  readonly onSelectVoice: (voiceId: string) => void;
}) {
  const [status, setStatus] = useState<TtsStatusResponse | null>(null);
  const [msg, setMsg] = useState("");
  const [previewingId, setPreviewingId] = useState<string | null>(null);
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const urlRef = useRef<string | null>(null);

  const stopPreview = useCallback(() => {
    if (audioRef.current) {
      audioRef.current.pause();
      audioRef.current = null;
    }
    if (urlRef.current) {
      URL.revokeObjectURL(urlRef.current);
      urlRef.current = null;
    }
    setPreviewingId(null);
  }, []);

  const refreshStatus = useCallback(async () => {
    try {
      const res = await api.tts.status();
      setStatus(res);
    } catch {
      // Backend offline
    }
  }, []);

  useEffect(() => {
    void refreshStatus();
    return () => stopPreview();
  }, [refreshStatus, stopPreview]);

  useEffect(() => {
    if (!status?.downloading) return;
    const t = window.setInterval(() => {
      void refreshStatus();
    }, 300);
    return () => window.clearInterval(t);
  }, [status?.downloading, refreshStatus]);

  const handleInstall = async () => {
    setMsg("");
    setStatus((prev) =>
      prev
        ? {
            ...prev,
            downloading: true,
            stage: "Starting download…",
            error: null,
          }
        : prev,
    );
    try {
      const res = await api.tts.install();
      setStatus(res);
    } catch (e) {
      setMsg(e instanceof Error ? e.message : "Failed to start Phonon download.");
      void refreshStatus();
    }
  };

  const handlePreview = async (voice: TtsVoiceInfo) => {
    if (previewingId === voice.id) {
      stopPreview();
      return;
    }
    stopPreview();
    setMsg("");
    setPreviewingId(voice.id);
    try {
      const blob = await api.tts.speak(
        `Hi, I'm ${voice.name}, your Zeto assistant.`,
        voice.id,
      );
      const url = URL.createObjectURL(blob);
      urlRef.current = url;
      const audio = new Audio(url);
      audioRef.current = audio;
      audio.onended = () => stopPreview();
      audio.onerror = () => {
        stopPreview();
        setMsg("Audio playback failed.");
      };
      await audio.play();
    } catch (e) {
      stopPreview();
      setMsg(e instanceof Error ? e.message : "Preview failed.");
    }
  };

  const selected = (activeVoiceId || status?.activeVoiceId || "juniper").toLowerCase();
  const voices = status?.voices ?? [];
  const pct =
    status && status.totalBytes > 0
      ? Math.min(100, Math.round((status.downloadedBytes / status.totalBytes) * 100))
      : 0;

  return (
    <div
      className="zbEditGroupieSection"
      style={{ borderTop: "1px solid var(--border)", paddingTop: 14, marginTop: 6 }}
    >
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
        <label
          className="zbEditGroupieLabel"
          style={{ display: "flex", alignItems: "center", gap: 6, margin: 0 }}
        >
          <Volume2 size={14} style={{ color: "var(--accent)" }} />
          Voice (Phonon 31M · Local)
        </label>
        <span className="zbMuted" style={{ fontSize: 11 }}>
          {status?.installed ? "Offline ready · Apache 2.0" : status?.downloading ? `${pct}%` : "~74 MB one-time"}
        </span>
      </div>

      <p className="zbMuted" style={{ fontSize: 12, margin: "6px 0 10px", lineHeight: 1.45 }}>
        Natural local English speech for your Main Assistant. Ask Zeto to switch voices anytime (e.g. “switch to Trevor”).
      </p>

      {!status?.installed ? (
        <div style={{ marginBottom: 10 }}>
          <button
            type="button"
            className="zbBtn zbBtn--primary"
            style={{ padding: "5px 12px", fontSize: 12, display: "inline-flex", alignItems: "center", gap: 6 }}
            disabled={Boolean(status?.downloading)}
            onClick={() => void handleInstall()}
          >
            {status?.downloading ? <Loader2 size={13} className="zbSpin" /> : <Download size={13} />}
            {status?.downloading
              ? `${status.stage || "Downloading…"} (${pct}%)`
              : "Download Phonon Voices"}
          </button>
          {status?.downloading ? (
            <div className="zbMuted" style={{ fontSize: 11, marginTop: 6 }}>
              {fmtMb(status.downloadedBytes)} / {fmtMb(status.totalBytes)}
            </div>
          ) : null}
          {status?.error ? (
            <div style={{ fontSize: 11.5, color: "var(--err, #ef4444)", marginTop: 6 }}>
              {status.error}
            </div>
          ) : null}
        </div>
      ) : null}

      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
          gap: 6,
        }}
      >
        {voices.map((v) => {
          const isActive = selected === v.id.toLowerCase();
          const isPlaying = previewingId === v.id;
          const isDl = Boolean(status?.downloading) && !v.installed;
          const fillPct = v.installed && status?.downloading ? 100 : isDl ? Math.max(pct, 2) : 0;
          return (
            <div
              key={v.id}
              style={{
                position: "relative",
                overflow: "hidden",
                display: "flex",
                alignItems: "center",
                gap: 6,
                padding: "7px 8px",
                borderRadius: 9,
                border: `1px solid ${isActive ? "var(--accent)" : "var(--border)"}`,
                background: isActive ? "var(--accent-soft, rgba(56,189,248,0.08))" : "var(--bg-subtle, rgba(255,255,255,0.02))",
              }}
            >
              {fillPct > 0 ? (
                <div
                  aria-hidden="true"
                  style={{
                    position: "absolute",
                    inset: "0 auto 0 0",
                    width: `${fillPct}%`,
                    background:
                      "linear-gradient(90deg, color-mix(in srgb, var(--accent) 22%, transparent), color-mix(in srgb, var(--accent) 34%, transparent))",
                    borderRight:
                      isDl && fillPct < 100
                        ? "1px solid color-mix(in srgb, var(--accent) 55%, transparent)"
                        : "none",
                    transition: "width 260ms ease",
                    pointerEvents: "none",
                  }}
                />
              ) : null}
              <button
                type="button"
                onClick={() => onSelectVoice(v.id)}
                title={v.description}
                style={{
                  position: "relative",
                  zIndex: 1,
                  background: "transparent",
                  border: "none",
                  padding: 0,
                  textAlign: "left",
                  cursor: "pointer",
                  color: "var(--ink)",
                  flex: 1,
                  minWidth: 0,
                }}
              >
                <div style={{ fontSize: 12.5, fontWeight: 600, display: "flex", alignItems: "center", gap: 5 }}>
                  <span>{v.name}</span>
                  <span className="zbMuted" style={{ fontSize: 10.5, fontWeight: 400 }}>
                    {v.gender === "female" ? "F" : "M"}
                  </span>
                </div>
                <div
                  className="zbMuted"
                  style={{
                    fontSize: 10.5,
                    whiteSpace: "nowrap",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                  }}
                >
                  {isDl ? `Downloading… ${pct}%` : v.age}
                </div>
              </button>
              <button
                type="button"
                className="zbRowActionBtn"
                style={{ position: "relative", zIndex: 1, width: 24, height: 24, flexShrink: 0 }}
                disabled={!status?.installed}
                title={status?.installed ? (isPlaying ? "Stop preview" : `Preview ${v.name}`) : "Download voices first"}
                aria-label={isPlaying ? `Stop ${v.name} preview` : `Preview ${v.name}`}
                onClick={() => void handlePreview(v)}
              >
                {isPlaying ? <Square size={10} /> : <Volume2 size={12} />}
              </button>
            </div>
          );
        })}
      </div>

      {msg ? (
        <div className="zbMuted" style={{ fontSize: 11.5, marginTop: 8 }}>
          {msg}
        </div>
      ) : null}
    </div>
  );
}
