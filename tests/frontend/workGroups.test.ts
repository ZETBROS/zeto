import assert from "node:assert/strict";
import { test } from "node:test";
import { splitTurn, turnKey, type TurnInput, type TurnSegment } from "../../src/components/center/workGroups.ts";
import type { ChatMessage, StepTrace } from "../../src/types.ts";

const thought = (id: string, at?: number): StepTrace => ({ id, kind: "thought", label: "Thoughts", detail: id, startedAtMs: at });
const tool = (id: string): StepTrace => ({ id, kind: "tool", label: id });
const note = (id: string, at?: number): StepTrace => ({ id, kind: "header", inlineNote: true, label: id, startedAtMs: at });

const saved = (over: Partial<TurnInput>): TurnInput => ({ text: "Done.", streaming: false, totalMs: 30_000, nowMs: 0, ...over });
const live = (over: Partial<TurnInput>): TurnInput => ({ text: "", streaming: true, totalMs: 0, turnStartedAtMs: 1_000, nowMs: 5_000, ...over });

/** "work(a,b)[12000]" / "say:first note" in order. */
const shape = (segments: readonly TurnSegment[]) =>
  segments.map((s) =>
    s.kind === "say"
      ? `say:${s.text}`
      : `${s.live ? "live" : "work"}(${s.steps.map((x) => x.id).join(",")})[${s.durationMs}]`,
  );

test("alternates notes and work in time order, with per-group durations that add up", () => {
  const segments = splitTurn(
    saved({
      turnStartedAtMs: 1_000,
      steps: [thought("th1"), note("first", 5_000), tool("t1"), tool("t2"), note("second", 17_000), tool("t3")],
    }),
  );
  assert.deepEqual(shape(segments), [
    "work(th1)[4000]",
    "say:first",
    "work(t1,t2)[12000]",
    "say:second",
    "work(t3)[14000]",
    "say:Done.",
  ]);
});

test("a turn that starts with a note or tools has no empty rows, and consecutive notes stay apart", () => {
  assert.deepEqual(shape(splitTurn(saved({ turnStartedAtMs: 0, steps: [note("a", 2_000), note("b", 3_000), tool("t")] }))), [
    "say:a",
    "say:b",
    "work(t)[27000]",
    "say:Done.",
  ]);
  assert.equal(splitTurn(saved({ turnStartedAtMs: 0, steps: [tool("t"), note("a", 2_000)] }))[0].kind, "work");
});

test("a header without inlineNote stays inside the work group", () => {
  const header: StepTrace = { id: "goal", kind: "header", label: "Goal round 2" };
  assert.deepEqual(shape(splitTurn(saved({ steps: [header, tool("t")] }))), ["work(goal,t)[30000]", "say:Done."]);
});

test("one group takes the recorded turn time, whatever timestamps it has", () => {
  assert.deepEqual(shape(splitTurn(saved({ steps: [thought("th", 999), tool("t")] }))), ["work(th,t)[30000]", "say:Done."]);
  assert.deepEqual(shape(splitTurn(saved({ totalMs: 0, steps: [tool("t")] }))), ["work(t)[null]", "say:Done."]);
});

test("without a start time, a final thought marks the end of the turn", () => {
  const steps = [thought("th1", 5_000), note("a", 5_000), tool("t"), thought("th2", 31_000)];
  assert.deepEqual(shape(splitTurn(saved({ steps }))), ["work(th1)[4000]", "say:a", "work(t,th2)[26000]", "say:Done."]);
});

test("unknown or impossible times give no number", () => {
  // No start and no final thought: only the group between two notes is known.
  const steps = [tool("t1"), note("a", 5_000), tool("t2"), note("b", 9_000), tool("t3")];
  assert.deepEqual(shape(splitTurn(saved({ steps }))).filter((s) => s.startsWith("work")), [
    "work(t1)[null]",
    "work(t2)[4000]",
    "work(t3)[null]",
  ]);
  // Notes without timestamps (older chats).
  assert.deepEqual(shape(splitTurn(saved({ turnStartedAtMs: 0, steps: [tool("t1"), note("a"), tool("t2")] }))).filter((s) => s.startsWith("work")), [
    "work(t1)[null]",
    "work(t2)[null]",
  ]);
  // A note stamped outside the turn (clock mismatch).
  assert.equal((splitTurn(saved({ turnStartedAtMs: 0, steps: [tool("t"), note("a", 900_000)] }))[0] as { durationMs: number | null }).durationMs, null);
});

test("older chats with only a flat thought summary still get a work row", () => {
  const segments = splitTurn(saved({ thoughtSummary: "I considered it.", steps: undefined }));
  assert.deepEqual(shape(segments), ["work(saved-thoughts)[30000]", "say:Done."]);
  assert.deepEqual(shape(splitTurn(saved({ totalMs: 0 }))), ["say:Done."]);
});

test("while streaming only the current group is live, and it closes when the model speaks", () => {
  assert.deepEqual(shape(splitTurn(live({}))), ["live()[4000]", "say:"]);
  assert.deepEqual(shape(splitTurn(live({ steps: [thought("th")] }))), ["live(th)[4000]", "say:"]);
  // The closed group counts on while the model speaks, so the note step does not move it.
  const speaking = splitTurn(live({ steps: [thought("th")], text: "Let me look", nowMs: 3_200 }));
  assert.deepEqual(shape(speaking), ["work(th)[2200]", "say:Let me look"]);
  const noted = splitTurn(live({ steps: [thought("th"), note("Let me look", 3_200)] }));
  assert.deepEqual(shape(noted), ["work(th)[2200]", "say:Let me look", "live()[1800]", "say:"]);
});

test("keys do not move when text becomes a note or the saved message replaces the stream", () => {
  const speaking = splitTurn(live({ steps: [thought("thought-1")], text: "Let me look" }));
  const noted = splitTurn(live({ steps: [thought("thought-1"), note("step-note-1", 3_200), tool("t")] }));
  const final = splitTurn(saved({ turnStartedAtMs: 1_000, steps: [thought("step-thought-9"), note("step-note-1", 3_200), tool("t")] }));
  assert.deepEqual(speaking.map((s) => s.key), ["work:0", "say:0"]);
  assert.deepEqual(noted.map((s) => s.key), ["work:0", "say:0", "work:1", "say:1"]);
  assert.deepEqual(final.map((s) => s.key), noted.map((s) => s.key));
});

test("a turn key survives the id change and differs between turns", () => {
  const msg = (id: string, role: ChatMessage["role"], text: string): ChatMessage => ({ id, role, text, author: "", timestamp: "" });
  const streaming = [msg("u-1", "user", "Hello"), msg("streaming-1", "head-agent", "")];
  const stored = [msg("msg-u-a", "user", "Hello"), msg("msg-a-b", "assistant" as ChatMessage["role"], "Hi")];
  assert.equal(turnKey("c", streaming, 1), turnKey("c", stored, 1));
  const marker = msg("m", "system", "compacted");
  assert.equal(turnKey("c", [streaming[0], marker, streaming[1]], 2), turnKey("c", streaming, 1));
  const followUp = [...stored, msg("msg-a-c", "head-agent", "Again")];
  assert.notEqual(turnKey("c", followUp, 2), turnKey("c", followUp, 1));
  const edited = [msg("msg-u-z", "user", "Hello there"), stored[1]];
  assert.notEqual(turnKey("c", edited, 1), turnKey("c", stored, 1));
});
