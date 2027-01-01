import { Check, Database } from "lucide-react";
import type { ChatItem, ChatMemorySharing, GroupieProject } from "../../types";
import { NEW_CHAT_GREETINGS } from "./constants";

export function ChatNewHero({
  greetingIndex,
  activeChat,
  activeGroupie,
  isAgentChat,
  onUpdateChatMemorySharing,
}: {
  readonly greetingIndex: number;
  readonly activeChat: ChatItem;
  readonly activeGroupie: GroupieProject | undefined;
  readonly isAgentChat: boolean;
  readonly onUpdateChatMemorySharing?: (
    chatId: string,
    memorySharing: ChatMemorySharing,
  ) => void;
}) {
  const greeting = NEW_CHAT_GREETINGS[greetingIndex % NEW_CHAT_GREETINGS.length];
  const inGroupie = Boolean(activeGroupie);
  const isIndividualGroupie = activeGroupie?.memoryType === "individual";
  const memShare: ChatMemorySharing = {
    profile: activeChat.memorySharing?.profile ?? true,
    preference: activeChat.memorySharing?.preference ?? true,
    episodic: inGroupie,
  };
  const tierOptions = [
    ["profile", "Profile", "Identity & background (name, location, role, devices)"],
    ["preference", "Preference", "Likes, dislikes, tone, coding stack & workflow rules"],
  ] as const;

  return (
    <div className="zbNewChatHero">
      <h2 className="zbNewChatHeadline">{greeting.headline}</h2>
      <p className="zbNewChatSubline">{greeting.subline}</p>
      {!isAgentChat && onUpdateChatMemorySharing ? (
        <div className="zbNewChatMemoryRow" role="group" aria-label="Shared memory for this chat">
          <span className="zbNewChatMemLabel">
            <Database size={12} />
            <span>{isIndividualGroupie ? "Groupie Memory:" : "Memory:"}</span>
          </span>
          {tierOptions.map(([key, label, tip]) => {
            const active = memShare[key];
            return (
              <button
                key={key}
                type="button"
                title={tip}
                aria-pressed={active}
                className={`zbNewChatMemChip${active ? " zbNewChatMemChip--active" : ""}`}
                onClick={() =>
                  onUpdateChatMemorySharing(activeChat.id, {
                    ...memShare,
                    [key]: !active,
                    episodic: inGroupie,
                  })
                }
              >
                {active ? <Check size={11} /> : null}
                <span>{label}</span>
              </button>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}
