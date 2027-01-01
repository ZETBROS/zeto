import { Bell, ShieldAlert } from "lucide-react";
import { formatUserError } from "../../lib/formatError";

export function TimerAlertMessage({
  alertTitle,
  timestamp,
  text,
}: {
  readonly alertTitle?: string;
  readonly timestamp?: string;
  readonly text: string;
}) {
  const cleanBody = text.replace(/^\*\*Timer Alert[^*]*\*\*\s*/i, "").trim();
  return (
    <div className="zbTimerAlertMsg" role="status">
      <Bell size={15} style={{ color: "var(--orange, #f97316)", flexShrink: 0, marginTop: 2 }} />
      <div style={{ minWidth: 0, flex: "1 1 auto" }}>
        <div
          className="zbTimerAlertTitle"
          style={{ display: "flex", alignItems: "baseline", justifyContent: "space-between", gap: 8 }}
        >
          <span>{alertTitle || "Timer Alert"}</span>
          {timestamp ? <span className="zbMsgTime">{timestamp}</span> : null}
        </div>
        <div className="zbTimerAlertBody">{cleanBody || text}</div>
      </div>
    </div>
  );
}

export function ErrorMessageBox({
  cleanErr,
  timestamp,
}: {
  readonly cleanErr: string;
  readonly timestamp?: string;
}) {
  return (
    <div className="zbChatErrorBox" role="alert">
      <div
        className="zbChatErrorHeader"
        style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}
      >
        <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
          <ShieldAlert size={14} className="zbChatErrorIcon" />
          <span>Issue</span>
        </span>
        {timestamp ? <span className="zbMsgTime">{timestamp}</span> : null}
      </div>
      <div className="zbChatErrorText">{formatUserError(cleanErr)}</div>
    </div>
  );
}
