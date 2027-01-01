import { api } from "./api";

const MAX_REPORTS_PER_WINDOW = 10;
const WINDOW_MS = 60_000;

let initialized = false;
const recentTimes: number[] = [];
const recentFingerprints = new Map<string, number>();

function canSend(fingerprint: string): boolean {
  const now = Date.now();
  while (recentTimes.length > 0 && now - recentTimes[0] > WINDOW_MS) {
    recentTimes.shift();
  }
  if (recentTimes.length >= MAX_REPORTS_PER_WINDOW) return false;

  const prev = recentFingerprints.get(fingerprint);
  if (prev !== undefined && now - prev < 15_000) return false;

  recentTimes.push(now);
  recentFingerprints.set(fingerprint, now);
  if (recentFingerprints.size > 60) {
    const oldestKey = recentFingerprints.keys().next().value;
    if (oldestKey) recentFingerprints.delete(oldestKey);
  }
  return true;
}

export function reportCrash(payload: {
  readonly source: "frontend_error" | "unhandled_rejection" | "react_boundary";
  readonly message: string;
  readonly location?: string;
  readonly stack?: string;
}): void {
  const msg = (payload.message || "Unknown frontend error").trim();
  if (!msg) return;
  const loc = (payload.location || "").trim();
  const fp = `${payload.source}|${msg.slice(0, 120)}|${loc.slice(0, 80)}`;
  if (!canSend(fp)) return;

  void api.crashReports
    .record({
      source: payload.source,
      message: msg.slice(0, 2000),
      location: loc.slice(0, 400),
      stack: (payload.stack || "").slice(0, 8000),
    })
    .catch(() => undefined);
}

export function initGlobalCrashReporter(): void {
  if (initialized || typeof window === "undefined") return;
  initialized = true;

  window.addEventListener("error", (event) => {
    const err = event.error as Error | undefined;
    const msg = err?.message || event.message || "Unhandled window error";
    const loc = event.filename
      ? `${event.filename}:${event.lineno || 0}:${event.colno || 0}`
      : "";
    reportCrash({
      source: "frontend_error",
      message: msg,
      location: loc,
      stack: err?.stack || "",
    });
  });

  window.addEventListener("unhandledrejection", (event) => {
    const reason = event.reason;
    const isErr = reason instanceof Error;
    const msg = isErr
      ? reason.message
      : typeof reason === "string"
        ? reason
        : "Unhandled promise rejection";
    reportCrash({
      source: "unhandled_rejection",
      message: msg,
      stack: isErr ? reason.stack || "" : "",
    });
  });
}
