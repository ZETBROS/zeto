import { AlertCircle, AlertTriangle, Bell, CheckCircle2, X } from "lucide-react";
import "../styles/notifications.css";

export type AppNotificationTone = "info" | "ok" | "warn" | "err";

export interface AppNotificationItem {
  readonly id: string;
  readonly message: string;
  readonly tone: AppNotificationTone;
}

export function inferNotificationTone(message: string): AppNotificationTone {
  const lower = message.toLowerCase();
  if (
    /\b(fail|failed|error|cannot|could not|unable|unavailable|offline)\b/.test(lower)
  ) {
    return "err";
  }
  if (/\b(warn|warning|wait|limit|blocked|stopped|denied)\b/.test(lower)) {
    return "warn";
  }
  if (
    /\b(created|saved|restored|archived|forked|executed|changed|approved|completed|done|updated|removed|deleted)\b/.test(
      lower,
    )
  ) {
    return "ok";
  }
  return "info";
}

function renderToneIcon(tone: AppNotificationTone) {
  if (tone === "ok") return <CheckCircle2 size={15} className="zbNotifyIcon zbNotifyIcon--ok" />;
  if (tone === "warn") return <AlertTriangle size={15} className="zbNotifyIcon zbNotifyIcon--warn" />;
  if (tone === "err") return <AlertCircle size={15} className="zbNotifyIcon zbNotifyIcon--err" />;
  return <Bell size={15} className="zbNotifyIcon zbNotifyIcon--info" />;
}

export function AppNotificationStack({
  notifications,
  onDismiss,
}: {
  readonly notifications: readonly AppNotificationItem[];
  readonly onDismiss: (id: string) => void;
}) {
  if (notifications.length === 0) return null;

  return (
    <div
      className="zbNotifyStack"
      role="region"
      aria-label="Notifications"
      aria-live="polite"
    >
      {notifications.map((item) => (
        <div
          key={item.id}
          className={`zbNotifyToast zbNotifyToast--${item.tone}`}
          role={item.tone === "err" ? "alert" : "status"}
        >
          {renderToneIcon(item.tone)}
          <div className="zbNotifyBody">{item.message}</div>
          <button
            type="button"
            className="zbNotifyClose"
            aria-label="Dismiss notification"
            onClick={() => onDismiss(item.id)}
          >
            <X size={13} />
          </button>
        </div>
      ))}
    </div>
  );
}
