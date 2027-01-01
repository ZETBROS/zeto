import { useState } from "react";
import { Check, HelpCircle, Loader2, Send } from "lucide-react";
import type { UserQuestionAnswer, UserQuestionItem, UserQuestionPrompt } from "../types";
import { renderInlineSpans } from "./ChatContentRenderer";

function shortModelTag(modelId?: string): string {
  if (!modelId) return "";
  const cleaned = modelId.trim().replace(/^models\//i, "");
  return cleaned.length > 26 ? `${cleaned.slice(0, 25)}…` : cleaned;
}

export function UserQuestionCard({
  prompt,
  isRunning = false,
  onSubmit,
}: {
  readonly prompt: UserQuestionPrompt;
  readonly isRunning?: boolean;
  readonly onSubmit: (payload: {
    readonly answers?: readonly UserQuestionAnswer[];
    readonly skipped?: boolean;
  }) => Promise<void> | void;
}) {
  const [selectedByQ, setSelectedByQ] = useState<Readonly<Record<string, readonly string[]>>>({});
  const [customByQ, setCustomByQ] = useState<Readonly<Record<string, string>>>({});
  const [submitting, setSubmitting] = useState(false);

  const isPending = prompt.status === "pending";

  function toggleOption(q: UserQuestionItem, label: string) {
    if (!isPending || submitting) return;
    setSelectedByQ((prev) => {
      const cur = prev[q.id] ?? [];
      if (q.multiSelect) {
        const next = cur.includes(label) ? cur.filter((x) => x !== label) : [...cur, label];
        return { ...prev, [q.id]: next };
      }
      const next = cur.includes(label) ? [] : [label];
      return { ...prev, [q.id]: next };
    });
  }

  function hasAnyAnswer(): boolean {
    return prompt.questions.some((q) => {
      const sel = selectedByQ[q.id] ?? [];
      const custom = (customByQ[q.id] ?? "").trim();
      return sel.length > 0 || custom.length > 0;
    });
  }

  async function handleSend() {
    if (!isPending || submitting || !hasAnyAnswer()) return;
    const answers: UserQuestionAnswer[] = prompt.questions.map((q) => {
      const selected = selectedByQ[q.id] ?? [];
      const customText = (customByQ[q.id] ?? "").trim();
      return {
        questionId: q.id,
        question: q.question,
        selected,
        ...(customText ? { customText } : {}),
      };
    });
    setSubmitting(true);
    try {
      await onSubmit({ answers });
    } finally {
      setSubmitting(false);
    }
  }

  async function handleSkip() {
    if (!isPending || submitting) return;
    setSubmitting(true);
    try {
      await onSubmit({ skipped: true });
    } finally {
      setSubmitting(false);
    }
  }

  if (!isPending) {
    const answerById = new Map<string, UserQuestionAnswer>();
    for (const a of prompt.answers ?? []) {
      answerById.set(a.questionId, a);
    }
    const statusLabel =
      prompt.status === "answered"
        ? "Answered"
        : prompt.status === "skipped"
          ? "Skipped"
          : "Cancelled";

    const modelTag = shortModelTag(prompt.ephemeralModelId);

    return (
      <aside
        className={`zbUqCard zbUqCard--resolved zbUqCard--${prompt.status}`}
        aria-label="Answered question"
      >
        <div className="zbUqHeader">
          <span className="zbUqBadge">
            <HelpCircle size={11} />
            <span>{prompt.title || "Question"}</span>
          </span>
          <span className="zbUqHeaderRight">
            {modelTag ? <span className="zbBtwMeta">{modelTag}</span> : null}
            <span className={`zbUqStatus zbUqStatus--${prompt.status}`}>
              {prompt.status === "answered" ? <Check size={11.5} /> : null}
              <span>{statusLabel}</span>
            </span>
          </span>
        </div>
        <div className="zbUqResolvedList">
          {prompt.questions.map((q) => {
            const ans = answerById.get(q.id);
            const parts: string[] = [
              ...(ans?.selected ?? []),
              ...(ans?.customText?.trim() ? [ans.customText.trim()] : []),
            ];
            return (
              <div key={q.id} className="zbUqResolvedRow">
                <div className="zbUqResolvedQ">{q.question}</div>
                {parts.length > 0 ? (
                  <div className="zbUqResolvedA">
                    {parts.map((p, i) => (
                      <span key={`${p}-${i}`} className="zbUqAnswerChip">
                        {p}
                      </span>
                    ))}
                  </div>
                ) : null}
              </div>
            );
          })}
        </div>
        {prompt.ephemeralPending ? (
          <div className="zbUqEphemReply zbUqEphemReply--pending">
            <Loader2 size={12} className="zbSpin" style={{ color: "var(--accent)", flexShrink: 0 }} />
            <span>Sending…</span>
          </div>
        ) : prompt.ephemeralReply ? (
          <div className="zbUqEphemReply">{renderInlineSpans(prompt.ephemeralReply)}</div>
        ) : null}
      </aside>
    );
  }

  const canSend = hasAnyAnswer() && !submitting;

  return (
    <aside className="zbUqCard" aria-label="Agent question">
      <div className="zbUqHeader">
        <span className="zbUqBadge">
          <HelpCircle size={11.5} />
          <span>{prompt.title || "Question"}</span>
        </span>
        <span className="zbUqHint">
          {prompt.kind === "mid"
            ? isRunning
              ? "Optional · keeps working"
              : "Optional"
            : prompt.questions.some((q) => q.options.length > 0)
              ? "Answer to continue"
              : "Press Enter to continue"}
        </span>
      </div>

      <div className="zbUqBody">
        {prompt.questions.map((q, qIdx) => {
          const selected = selectedByQ[q.id] ?? [];
          const custom = customByQ[q.id] ?? "";
          const showInput = q.allowCustom !== false || q.options.length === 0;
          return (
            <div key={q.id} className="zbUqItem">
              <div className="zbUqPromptText">
                {prompt.questions.length > 1 ? (
                  <span className="zbUqNum">{qIdx + 1}.</span>
                ) : null}
                <span>{q.question}</span>
              </div>
              {q.context ? <div className="zbUqContext">{q.context}</div> : null}

              {q.options.length > 0 ? (
                <div className="zbUqOptions" role={q.multiSelect ? "group" : "radiogroup"}>
                  {q.options.map((opt) => {
                    const isSelected = selected.includes(opt.label);
                    return (
                      <button
                        key={opt.id}
                        type="button"
                        role={q.multiSelect ? "checkbox" : "radio"}
                        aria-checked={isSelected}
                        disabled={submitting}
                        className={`zbUqOption${isSelected ? " zbUqOption--selected" : ""}${opt.recommended ? " zbUqOption--rec" : ""}`}
                        onClick={() => toggleOption(q, opt.label)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" && isSelected && canSend) {
                            e.preventDefault();
                            void handleSend();
                          }
                        }}
                      >
                        <span
                          className={`zbUqMarker${q.multiSelect ? " zbUqMarker--check" : ""}${isSelected ? " zbUqMarker--on" : ""}`}
                        >
                          {isSelected ? <Check size={10.5} strokeWidth={2.6} /> : null}
                        </span>
                        <span className="zbUqOptionText">
                          <span className="zbUqOptionTop">
                            <span className="zbUqOptionLabel">{opt.label}</span>
                            {opt.recommended ? (
                              <span className="zbUqRecBadge">Recommended</span>
                            ) : null}
                          </span>
                          {opt.description ? (
                            <span className="zbUqOptionDesc">{opt.description}</span>
                          ) : null}
                        </span>
                      </button>
                    );
                  })}
                </div>
              ) : null}

              {showInput ? (
                <input
                  type="text"
                  className="zbUqInput"
                  value={custom}
                  disabled={submitting}
                  placeholder={
                    q.placeholder ||
                    (q.options.length > 0 ? "Or type your own answer…" : "Type your answer…")
                  }
                  onChange={(e) =>
                    setCustomByQ((prev) => ({ ...prev, [q.id]: e.target.value }))
                  }
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && !e.shiftKey && canSend) {
                      e.preventDefault();
                      void handleSend();
                    }
                  }}
                />
              ) : null}
            </div>
          );
        })}
      </div>

      <div className="zbUqFooter">
        <button
          type="button"
          className="zbUqSkipBtn"
          disabled={submitting}
          onClick={() => void handleSkip()}
        >
          Skip
        </button>
        <button
          type="button"
          className="zbUqSendBtn"
          disabled={!canSend}
          onClick={() => void handleSend()}
        >
          <Send size={12} />
          <span>{submitting ? "Sending…" : "Send answer"}</span>
        </button>
      </div>
    </aside>
  );
}
