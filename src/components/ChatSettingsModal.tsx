import { useEffect, useState } from "react";
import { Bot, Check, Database, FileText, Layers, Minus, Plus, Settings, SlidersHorizontal, X } from "lucide-react";
import type { AgentCharacter, ChatItem, ChatMemorySharing } from "../types";

export const DEFAULT_COMPACT_SIZE_TOKENS = 450_000;

export function computeCompactBuffer(compactSizeTokens: number): number {
  const clamped = Math.max(
    16_000,
    Math.min(2_000_000, Math.round(compactSizeTokens || DEFAULT_COMPACT_SIZE_TOKENS)),
  );
  const raw = Math.round((clamped * 0.08) / 1000) * 1000;
  return Math.max(4_000, Math.min(64_000, raw));
}

export function estimateChatContextTokens(chat: ChatItem): number {
  const msgs = chat.messages ?? [];
  let startIdx = 0;
  for (let i = msgs.length - 1; i >= 0; i--) {
    const k = msgs[i]?.kind;
    if (k === "context_cleared") {
      startIdx = i + 1;
      break;
    }
    if (k === "context_compacted") {
      startIdx = i;
      break;
    }
  }
  let chars = 0;
  for (let i = startIdx; i < msgs.length; i++) {
    const m = msgs[i];
    if (!m || m.ephemeral) continue;
    chars += (m.text?.length ?? 0) + 32;
  }
  return Math.max(0, Math.round(chars / 4));
}

function formatK(tokens: number): string {
  const k = Math.round(tokens / 1000);
  if (k >= 1000 && k % 1000 === 0) return `${k / 1000}M`;
  return `${k}k`;
}

const CHARACTER_OPTIONS: readonly {
  readonly id: AgentCharacter;
  readonly label: string;
  readonly desc: string;
}[] = [
  { id: "balanced", label: "Balanced", desc: "Brief when simple, thorough when complex." },
  { id: "concise", label: "Concise", desc: "Tight, minimal answers with zero filler." },
  { id: "detailed", label: "Detailed", desc: "In-depth reasoning, examples, and edge cases." },
  { id: "direct", label: "Direct", desc: "Lead with the decision or answer first." },
  { id: "analytical", label: "Analytical", desc: "Trade-offs, assumptions, and risk checks." },
  { id: "creative", label: "Creative", desc: "Fresh angles, vivid phrasing, original ideas." },
  { id: "mentor", label: "Mentor", desc: "Clear explanations of why, step by step." },
];

const SUB_AGENT_PRESETS = [0, 1, 2, 3, 5, 8] as const;
const COMPACT_PRESETS_K = [128, 200, 450, 1000] as const;

export function ChatSettingsModal({
  chat,
  isGroupieChat,
  isIsolatedGroupie = false,
  defaultSystemPrompt = "",
  onClose,
  onUpdate,
  onSaveDefaultSystemPrompt,
}: {
  readonly chat: ChatItem;
  readonly isGroupieChat?: boolean;
  readonly isIsolatedGroupie?: boolean;
  readonly defaultSystemPrompt?: string;
  readonly onClose: () => void;
  readonly onUpdate: (
    patch: Partial<
      Pick<
        ChatItem,
        "maxSubAgents" | "compactSizeTokens" | "agentCharacter" | "systemPrompt" | "memorySharing"
      >
    >,
  ) => void;
  readonly onSaveDefaultSystemPrompt?: (prompt: string) => void;
}) {
  const [savedDefaultFlash, setSavedDefaultFlash] = useState(false);
  const currentSystemPrompt = chat.systemPrompt ?? "";
  const isDefaultMatch = currentSystemPrompt.trim() === defaultSystemPrompt.trim();
  const maxSubAgents = Math.max(0, Math.min(12, Math.round(chat.maxSubAgents ?? 0)));
  const compactSize = Math.max(
    16_000,
    Math.min(2_000_000, Math.round(chat.compactSizeTokens ?? DEFAULT_COMPACT_SIZE_TOKENS)),
  );
  const usedTokens = estimateChatContextTokens(chat);
  const minAllowedK = Math.max(16, Math.ceil(usedTokens / 1000));
  const compactK = Math.round(compactSize / 1000);
  const bufferTokens = computeCompactBuffer(compactSize);
  const triggerTokens = Math.max(8_000, compactSize - bufferTokens);
  const bufferPct = Math.round((bufferTokens / compactSize) * 100);
  const character: AgentCharacter = chat.agentCharacter ?? "balanced";
  const isAgentChat = Boolean(chat.isAgentChat || chat.id.startsWith("agent-"));
  const inGroupie = isGroupieChat ?? Boolean(chat.groupieId);
  const memorySharing: ChatMemorySharing = {
    profile: chat.memorySharing?.profile ?? true,
    preference: chat.memorySharing?.preference ?? true,
    episodic: inGroupie ? (chat.memorySharing?.episodic ?? true) : false,
  };

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") onClose();
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div
      className="zbModalBackdrop zbModalBackdrop--blur"
      role="dialog"
      aria-modal="true"
      aria-label="Chat settings"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="zbEditGroupieModal zbChatSettingsModal">
        <header className="zbEditGroupieHeader">
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Settings size={16} style={{ color: "var(--accent)" }} />
            <h2 className="zbEditGroupieTitle">Chat settings</h2>
          </div>
          <button
            type="button"
            className="zbRowActionBtn"
            style={{ width: 30, height: 30 }}
            aria-label="Close chat settings"
            onClick={onClose}
          >
            <X size={16} />
          </button>
        </header>

        <div className="zbEditGroupieBody">
          {/* Custom System Prompt (per-chat + Make default for all new chats) */}
          <div className="zbEditGroupieSection">
            <div className="zbCsLabelRow">
              <label
                className="zbEditGroupieLabel"
                htmlFor="chat-system-prompt"
                style={{ display: "inline-flex", alignItems: "center", gap: 6 }}
              >
                <FileText size={13.5} style={{ color: "var(--accent)" }} />
                <span>System prompt</span>
              </label>
              {onSaveDefaultSystemPrompt ? (
                <div style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                  {!isDefaultMatch && defaultSystemPrompt.trim() ? (
                    <button
                      type="button"
                      className="zbCsPresetBtn"
                      onClick={() => onUpdate({ systemPrompt: defaultSystemPrompt })}
                    >
                      Use default
                    </button>
                  ) : null}
                  <button
                    type="button"
                    className={`zbCsPresetBtn${isDefaultMatch && currentSystemPrompt.trim() ? " zbCsPresetBtn--active" : ""}`}
                    disabled={isDefaultMatch}
                    onClick={() => {
                      onSaveDefaultSystemPrompt(currentSystemPrompt);
                      setSavedDefaultFlash(true);
                      window.setTimeout(() => setSavedDefaultFlash(false), 1800);
                    }}
                  >
                    {savedDefaultFlash ? (
                      <span style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                        <Check size={11.5} /> Saved as default
                      </span>
                    ) : isDefaultMatch && currentSystemPrompt.trim() ? (
                      "Default for new chats"
                    ) : (
                      "Make default"
                    )}
                  </button>
                </div>
              ) : null}
            </div>
            <textarea
              id="chat-system-prompt"
              className="zbEditGroupieTextarea zbCsPromptTextarea"
              rows={3}
              value={currentSystemPrompt}
              onChange={(e) => onUpdate({ systemPrompt: e.target.value })}
              placeholder="Optional custom instructions applied in the backend for this chat…"
            />
            <div className="zbCsHelp">
              {isDefaultMatch && defaultSystemPrompt.trim()
                ? "All newly created chats inherit this default system prompt."
                : "Applied only in the backend (hidden from the chat feed). Click Make default to apply it to every new chat."}
            </div>
          </div>

          {/* Shared Memory */}
          <div className="zbEditGroupieSection">
            <label className="zbEditGroupieLabel" style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
              <Database size={13.5} style={{ color: "var(--ok, #22c55e)" }} />
              <span>Shared memory</span>
            </label>
            {isAgentChat ? (
              <div className="zbCsHelp">
                Sub-agents and agent chats never receive persistent memory.
              </div>
            ) : (
              <>
                <div className="zbCsPresetRow">
                  {(
                    [
                      ["profile", "Profile", "Name, location, timezone, role, languages, devices, background"],
                      ["preference", "Preference", "Tone, formatting, coding stack, workflow rules, likes & dislikes"],
                    ] as const
                  ).map(([key, label, tip]) => {
                    const active = memorySharing[key];
                    return (
                      <button
                        key={key}
                        type="button"
                        title={tip}
                        aria-pressed={active}
                        className={`zbCsPresetBtn${active ? " zbCsPresetBtn--active" : ""}`}
                        onClick={() =>
                          onUpdate({
                            memorySharing: {
                              ...memorySharing,
                              [key]: !active,
                              episodic: inGroupie,
                            },
                          })
                        }
                        style={{ display: "inline-flex", alignItems: "center", gap: 5 }}
                      >
                        {active ? <Check size={11.5} /> : null}
                        <span>{label}</span>
                      </button>
                    );
                  })}
                </div>
                <div className="zbCsHelp">
                  {inGroupie
                    ? isIsolatedGroupie
                      ? "Uses this Groupie's own isolated memory (shared only inside this Groupie)."
                      : "Profile & Preference are shared with workspace memory; Groupie internal chat history stays inside this Groupie."
                    : "Normal chats can access Profile and Preference memory only."}
                </div>
              </>
            )}
          </div>

          {/* Max Sub-Agents (hidden for MA-produced agent chats, which cannot spawn agents) */}
          {!isAgentChat ? (
          <div className="zbEditGroupieSection">
            <div className="zbCsLabelRow">
              <label className="zbEditGroupieLabel" style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                <Bot size={13.5} style={{ color: "#a855f7" }} />
                <span>Sub-agents per turn</span>
              </label>
              <div className="zbCsStepper">
                <button
                  type="button"
                  className="zbCsStepBtn"
                  aria-label="Decrease max sub-agents"
                  disabled={maxSubAgents <= 0}
                  onClick={() => onUpdate({ maxSubAgents: Math.max(0, maxSubAgents - 1) })}
                >
                  <Minus size={12} />
                </button>
                <span className="zbCsStepVal">{maxSubAgents}</span>
                <button
                  type="button"
                  className="zbCsStepBtn"
                  aria-label="Increase max sub-agents"
                  disabled={maxSubAgents >= 12}
                  onClick={() => onUpdate({ maxSubAgents: Math.min(12, maxSubAgents + 1) })}
                >
                  <Plus size={12} />
                </button>
              </div>
            </div>
            <div className="zbCsPresetRow">
              {SUB_AGENT_PRESETS.map((n) => (
                <button
                  key={n}
                  type="button"
                  className={`zbCsPresetBtn${maxSubAgents === n ? " zbCsPresetBtn--active" : ""}`}
                  onClick={() => onUpdate({ maxSubAgents: n })}
                >
                  {n === 0 ? "Off (0)" : n}
                </button>
              ))}
            </div>
            <div className="zbCsHelp">
              {maxSubAgents === 0
                ? "Disabled by default. Increase above 0 to let the agent inspect models, spawn named sub-agents, and coordinate with ask_agent."
                : `The main agent can spawn up to ${maxSubAgents} named sub-agent${maxSubAgents === 1 ? "" : "s"} per turn.`}
            </div>
          </div>
          ) : null}

          {/* Compact Size & Auto Buffer */}
          <div className="zbEditGroupieSection">
            <div className="zbCsLabelRow">
              <label
                className="zbEditGroupieLabel"
                htmlFor="chat-compact-size-k"
                style={{ display: "inline-flex", alignItems: "center", gap: 6 }}
              >
                <Layers size={13.5} style={{ color: "var(--accent)" }} />
                <span>Compact size</span>
              </label>
              <div className="zbCsCompactInputWrap">
                <input
                  id="chat-compact-size-k"
                  type="number"
                  min={minAllowedK}
                  max={2000}
                  step={10}
                  className="zbInput zbCsCompactInput"
                  value={compactK}
                  onChange={(e) => {
                    const num = Number(e.target.value);
                    if (!Number.isFinite(num)) return;
                    const clampedK = Math.max(minAllowedK, Math.min(2000, Math.round(num)));
                    onUpdate({ compactSizeTokens: clampedK * 1000 });
                  }}
                />
                <span className="zbCsCompactUnit">k tokens</span>
              </div>
            </div>
            <div className="zbCsPresetRow">
              {COMPACT_PRESETS_K.map((k) => {
                const tooSmall = k * 1000 < usedTokens;
                return (
                  <button
                    key={k}
                    type="button"
                    disabled={tooSmall}
                    title={
                      tooSmall
                        ? `Disabled: current chat already uses ~${formatK(usedTokens)} tokens`
                        : `Set compact size to ${formatK(k * 1000)} tokens`
                    }
                    className={`zbCsPresetBtn${compactK === k ? " zbCsPresetBtn--active" : ""}${tooSmall ? " zbCsPresetBtn--disabled" : ""}`}
                    onClick={() => {
                      if (!tooSmall) onUpdate({ compactSizeTokens: k * 1000 });
                    }}
                  >
                    {formatK(k * 1000)}
                  </button>
                );
              })}
            </div>
            <div className="zbCsBufferStrip">
              <span>
                Used: <strong>~{formatK(usedTokens)}</strong>
              </span>
              <span className="zbCsDot">·</span>
              <span>
                Auto buffer: <strong>{formatK(bufferTokens)}</strong> ({bufferPct}%)
              </span>
              <span className="zbCsDot">·</span>
              <span>
                Compacts at <strong>{formatK(triggerTokens)}</strong>
              </span>
            </div>
          </div>

          {/* Agent Character */}
          <div className="zbEditGroupieSection">
            <label className="zbEditGroupieLabel" style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
              <SlidersHorizontal size={13.5} style={{ color: "var(--accent)" }} />
              <span>AI agent character</span>
            </label>
            <div className="zbCsCharGrid">
              {CHARACTER_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  className={`zbCsCharCard${character === opt.id ? " zbCsCharCard--active" : ""}`}
                  onClick={() => onUpdate({ agentCharacter: opt.id })}
                >
                  <span className="zbCsCharTitle">{opt.label}</span>
                  <span className="zbCsCharDesc">{opt.desc}</span>
                </button>
              ))}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
