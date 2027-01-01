/**
 * Splits one assistant turn into what the model said and the work between.
 *
 * Every `inlineNote` step is something the model said mid-turn and ends the work
 * group before it; the turn's final text comes last. Keys are positions, not
 * step or message ids, because both change when the saved message replaces the
 * streaming one.
 *
 * Only type imports are allowed here so tests can run this file with Node.
 */
import type { ChatMessage, StepTrace } from "../../types";

export interface WorkSegment {
  readonly kind: "work";
  readonly key: string;
  readonly steps: readonly StepTrace[];
  /** The group the running turn is working in right now. */
  readonly live: boolean;
  /** Null when it cannot be worked out. */
  readonly durationMs: number | null;
}

export interface SaySegment {
  readonly kind: "say";
  readonly key: string;
  readonly text: string;
  /** The turn's final (or currently streaming) reply. */
  readonly final: boolean;
}

export type TurnSegment = WorkSegment | SaySegment;

export interface TurnInput {
  readonly steps?: readonly StepTrace[];
  readonly text: string;
  /** Older saved messages hold their thoughts here instead of in steps. */
  readonly thoughtSummary?: string;
  readonly streaming: boolean;
  readonly turnStartedAtMs?: number;
  /** Recorded length of a saved turn; 0 when unknown. */
  readonly totalMs: number;
  readonly nowMs: number;
}

/** Allowance for the client and backend clocks disagreeing. */
const CLOCK_SLACK_MS = 1000;

const isNote = (s: StepTrace) => s.kind === "header" && s.inlineNote === true;

export function splitTurn(input: TurnInput): readonly TurnSegment[] {
  const groups: StepTrace[][] = [[]];
  const notes: StepTrace[] = [];
  for (const step of input.steps ?? []) {
    if (isNote(step)) {
      notes.push(step);
      groups.push([]);
    } else {
      groups[groups.length - 1].push(step);
    }
  }
  const thought = input.thoughtSummary?.trim();
  if (thought && !(input.steps ?? []).some((s) => s.kind === "thought")) {
    groups[0].unshift({ id: "saved-thoughts", kind: "thought", label: "Thoughts", detail: thought });
  }

  const speaking = input.text.trim().length > 0;
  const start = input.turnStartedAtMs ?? startFromLastThought(input, groups[groups.length - 1]);
  // A note is stamped when the model finishes saying it, so while text streams
  // the group before it keeps counting; freezing earlier would make it jump.
  const end = input.streaming
    ? input.nowMs
    : start !== undefined && input.totalMs > 0
      ? start + input.totalMs
      : undefined;
  const longest = input.streaming
    ? start === undefined
      ? Number.POSITIVE_INFINITY
      : input.nowMs - start
    : input.totalMs > 0
      ? input.totalMs
      : Number.POSITIVE_INFINITY;

  const duration = (index: number): number | null => {
    // A turn with one group took as long as the turn did.
    if (notes.length === 0 && !input.streaming) return input.totalMs > 0 ? input.totalMs : null;
    const from = index === 0 ? start : notes[index - 1].startedAtMs;
    const to = index < notes.length ? notes[index].startedAtMs : end;
    if (from === undefined || to === undefined) return null;
    const ms = to - from;
    return ms > 0 && ms <= longest + CLOCK_SLACK_MS ? ms : null;
  };

  const segments: TurnSegment[] = [];
  groups.forEach((steps, index) => {
    const last = index === notes.length;
    const live = last && input.streaming && !speaking;
    if (steps.length > 0 || live) {
      segments.push({ kind: "work", key: `work:${index}`, steps, live, durationMs: duration(index) });
    }
    // The note and the streaming text before it share a key, so the element is reused.
    if (last) {
      segments.push({ kind: "say", key: `say:${index}`, text: input.text, final: true });
    } else {
      const note = notes[index];
      const text = note.detail ? `${note.label} — ${note.detail}` : note.label;
      segments.push({ kind: "say", key: `say:${index}`, text, final: false });
    }
  });
  return segments;
}

/**
 * A saved thought step is stamped when its round ends, so a final thought marks
 * the end of the turn. Used for messages saved without a start time.
 */
function startFromLastThought(input: TurnInput, lastGroup: readonly StepTrace[]): number | undefined {
  if (input.streaming || input.totalMs <= 0) return undefined;
  const last = lastGroup[lastGroup.length - 1];
  return last?.kind === "thought" && last.startedAtMs !== undefined
    ? last.startedAtMs - input.totalMs
    : undefined;
}

/**
 * Identifies an assistant turn the same way before and after its saved message
 * replaces the streaming one, whose id differs.
 */
export function turnKey(chatId: string, messages: readonly ChatMessage[], index: number): string {
  let users = 0;
  let replies = 0;
  let prompt = "";
  for (let i = 0; i < index; i += 1) {
    const m = messages[i];
    if (m.role === "user") {
      users += 1;
      replies = 0;
      const text = m.text.trim();
      prompt = `${text.length}.${text.slice(0, 24)}`;
    } else if (m.role !== "system" && !m.isAlert && !m.id.startsWith("msg-alert-")) {
      replies += 1;
    }
  }
  return `${chatId}:${users}:${prompt}:${replies}`;
}
