import { Eye, EyeOff, Mic, MicOff, PhoneOff } from "lucide-react";
import type { MaOrbState } from "../../lib/maOrb";

export interface CallTurnEntry {
  readonly id: string;
  readonly role: "user" | "head-agent" | string;
  readonly author?: string;
  readonly text: string;
  readonly timestamp?: string;
}

export function AssistantCallStage({
  assistantName,
  orbState,
  orbLabel,
  muted,
  showTranscript,
  callMessages,
  liveCaption,
  onToggleMute,
  onToggleTranscript,
  onInterrupt,
  onEndCall,
}: {
  readonly assistantName: string;
  readonly orbState: MaOrbState;
  readonly orbLabel: string;
  readonly muted: boolean;
  readonly showTranscript: boolean;
  readonly callMessages: readonly CallTurnEntry[];
  readonly liveCaption: string;
  readonly onToggleMute: () => void;
  readonly onToggleTranscript: () => void;
  readonly onInterrupt?: () => void;
  readonly onEndCall: () => void;
}) {
  const canInterrupt = orbState === "speaking" || orbState === "working";
  return (
    <div className="zbCallOverlay" role="region" aria-label="Live voice call">
      <div className={`zbCallTopHint${canInterrupt ? " zbCallTopHint--active" : ""}`}>
        Spacebar or touch the orb to interrupt
      </div>
      <div className={`zbMaOrbStage zbMaOrbStage--${orbState} zbMaOrbStage--callFull`}>
        <button
          type="button"
          className="zbMaOrbBtn"
          style={{ cursor: canInterrupt ? "pointer" : "default" }}
          title={canInterrupt ? "Tap (or press Space) to interrupt & speak" : undefined}
          aria-label={canInterrupt ? "Interrupt and speak" : "Voice call orb"}
          onClick={() => {
            if (canInterrupt) onInterrupt?.();
          }}
        >
          <span className="zbMaOrbHalo" />
          <span className="zbMaOrbPulseRing" />
          <span className="zbMaOrbRing">
            <span className="zbMaOrbGlyph" />
          </span>
        </button>
        <div className="zbMaOrbCaption" role="status" aria-live="polite">
          {muted ? "Mic muted" : orbLabel}
        </div>
        {showTranscript && liveCaption ? (
          <div className="zbCallLiveCaption">“{liveCaption}”</div>
        ) : null}
      </div>

      {showTranscript ? (
        <div className="zbCallTranscriptBox">
          {callMessages.length === 0 ? (
            <div className="zbMuted" style={{ fontSize: 12.5, textAlign: "center", padding: 12 }}>
              Only this call’s conversation appears here.
            </div>
          ) : (
            callMessages.map((m) => (
              <div
                key={m.id}
                className={`zbCallTurn${m.role === "user" ? " zbCallTurn--user" : ""}`}
              >
                <span className="zbCallTurnAuthor">
                  {m.role === "user" ? "You" : m.author || assistantName || "Zeto"}
                </span>
                <span className="zbCallTurnText">{m.text}</span>
              </div>
            ))
          )}
        </div>
      ) : null}

      <div className="zbCallDock">
        <button
          type="button"
          className={`zbCallDockBtn${showTranscript ? " zbCallDockBtn--active" : ""}`}
          title={showTranscript ? "Hide present call context" : "Show present call context"}
          aria-pressed={showTranscript}
          onClick={onToggleTranscript}
        >
          {showTranscript ? <EyeOff size={16} /> : <Eye size={16} />}
          <span>{showTranscript ? "Hide context" : "Show context"}</span>
        </button>
        <button
          type="button"
          className={`zbCallDockBtn${muted ? " zbCallDockBtn--muted" : ""}`}
          title={muted ? "Unmute microphone" : "Mute microphone"}
          aria-pressed={muted}
          onClick={onToggleMute}
        >
          {muted ? <MicOff size={16} /> : <Mic size={16} />}
          <span>{muted ? "Unmute" : "Mute"}</span>
        </button>
        <button
          type="button"
          className="zbCallDockBtn zbCallDockBtn--end"
          title="End call & summarize"
          onClick={onEndCall}
        >
          <PhoneOff size={16} />
          <span>End Call</span>
        </button>
      </div>
    </div>
  );
}
