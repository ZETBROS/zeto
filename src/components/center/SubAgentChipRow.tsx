import { Bot, Loader2 } from "lucide-react";
import type { SubAgentRecord } from "../../types";

export function SubAgentChipRow({
  subAgents,
  variant,
  onOpenSubAgent,
}: {
  readonly subAgents: readonly SubAgentRecord[];
  readonly variant: "chat" | "assistant";
  readonly onOpenSubAgent?: (
    subAgentId: string,
    name: string,
    agentChatId?: string | null,
  ) => void;
}) {
  return (
    <div className="zbSubAgentRow">
      {subAgents.map((sa) => (
        <button
          key={sa.id}
          type="button"
          className={`zbSubAgentChip zbSubAgentChip--${sa.status}`}
          title={
            sa.chatId
              ? `Open ${sa.name} (${sa.id}) chat`
              : variant === "assistant"
                ? `${sa.name} (${sa.id}) — chat deleted`
                : `Open ${sa.name} (${sa.id}) in right panel`
          }
          onClick={() => onOpenSubAgent?.(sa.id, sa.name, sa.chatId)}
        >
          {sa.emoji ? (
            <>
              <span className="zbAgentEmoji zbAgentEmoji--sm" aria-hidden="true">
                {sa.emoji}
              </span>
              {sa.status === "running" ? (
                <Loader2 size={11} className="zbSpin" style={{ color: "#a855f7", flexShrink: 0 }} />
              ) : null}
            </>
          ) : sa.status === "running" ? (
            <Loader2 size={12.5} className="zbSpin" style={{ color: "#a855f7", flexShrink: 0 }} />
          ) : (
            <Bot
              size={12.5}
              style={{
                color:
                  sa.status === "error"
                    ? "var(--danger, #ef4444)"
                    : sa.status === "stopped"
                      ? "var(--ink-muted)"
                      : "#a855f7",
                flexShrink: 0,
              }}
            />
          )}
          {sa.name.toLowerCase() === sa.id.toLowerCase() ? (
            <span className="zbSubAgentChipName">{sa.id}</span>
          ) : (
            <>
              <span className="zbSubAgentChipName">{sa.name}</span>
              <span className="zbSubAgentChipMeta">{sa.id}</span>
            </>
          )}
          <span className="zbSubAgentChipMeta">
            {sa.modelId.replace(/^models\//i, "").slice(0, 22)}
            {sa.reasoningEffort ? ` · ${sa.reasoningEffort}` : ""}
            {sa.permissionLevel ? ` · ${sa.permissionLevel}` : ""}
          </span>
          <span className={`zbSubAgentChipState zbSubAgentChipState--${sa.status}`}>
            {sa.status === "running"
              ? "Running"
              : sa.status === "stopped"
                ? "Stopped"
                : sa.status === "error"
                  ? "Error"
                  : "Done"}
          </span>
        </button>
      ))}
    </div>
  );
}
