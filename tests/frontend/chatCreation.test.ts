import assert from "node:assert/strict";
import { test } from "node:test";
import {
  UNTITLED_CHAT_TITLE,
  chatCreatePayload,
  createChatRegistry,
  isDefaultChatTitle,
  mergeCreatedChat,
  newChatId,
} from "../../src/lib/chatCreation.ts";
import type { ChatItem } from "../../src/types.ts";

const chat = (id: string, over: Partial<ChatItem> = {}) =>
  ({ id, title: UNTITLED_CHAT_TITLE, groupieId: null, messages: [], modelId: "m1", ...over }) as unknown as ChatItem;

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((a, b) => {
    resolve = a;
    reject = b;
  });
  return { promise, resolve, reject };
}
const settle = () => new Promise((r) => setTimeout(r, 0));

test("default titles are recognised in any case, custom ones are not", () => {
  for (const t of ["", "  ", "New chat", "New Chat", "new thread", "Untitled chat", "UNTITLED CHAT"]) {
    assert.ok(isDefaultChatTitle(t), t);
  }
  for (const t of ["Untitled chat (Branch)", "New chat ideas", "Trip"]) assert.ok(!isDefaultChatTitle(t), t);
});

test("new chat ids match what the backend accepts and do not repeat", () => {
  const ids = new Set(Array.from({ length: 50 }, newChatId));
  assert.equal(ids.size, 50);
  for (const id of ids) assert.match(id, /^chat-[0-9a-f]{32}$/);
});

test("requests made while a chat is being created run after it, writes in order", async () => {
  const registry = createChatRegistry();
  const create = deferred<string>();
  const patch = deferred<void>();
  const log: string[] = [];
  void registry.create("a", () => create.promise);
  const renamed = registry.gate("a", true, () => {
    log.push("patch");
    return patch.promise;
  });
  const sent = registry.gate("a", false, async () => void log.push("send"));
  const other = registry.gate("b", false, async () => void log.push("other chat"));
  await other;
  assert.deepEqual(log, ["other chat"]);
  create.resolve("ok");
  await settle();
  assert.deepEqual(log, ["other chat", "patch"]);
  patch.resolve();
  await Promise.all([renamed, sent]);
  assert.deepEqual(log, ["other chat", "patch", "send"]);
  await registry.gate("a", false, async () => void log.push("later"));
  assert.equal(log.at(-1), "later");
});

test("a failed create leaves the chat local until it is created again", async () => {
  const registry = createChatRegistry();
  await assert.rejects(registry.create("a", () => Promise.reject(new Error("down"))), /down/);
  assert.equal(await registry.whenCreated("a"), false);
  assert.ok(registry.isKept("a"));
  await registry.create("a", () => Promise.resolve("ok"));
  assert.equal(await registry.whenCreated("a"), true);
  registry.markLocalOnly("offline");
  assert.equal(await registry.whenCreated("offline"), false);
  assert.equal(await registry.whenCreated("some-older-chat"), true);
});

test("waiting for a create that fails resolves to false", async () => {
  const registry = createChatRegistry();
  const create = deferred<void>();
  void registry.create("a", () => create.promise).catch(() => undefined);
  const waiting = registry.whenCreated("a");
  create.reject(new Error("x"));
  assert.equal(await waiting, false);
});

test("list refreshes keep chats that are still being created and local edits to them", async () => {
  let clock = 0;
  const registry = createChatRegistry(() => clock, 100);
  const first = deferred<void>();
  const second = deferred<void>();
  void registry.create("a", () => first.promise);
  void registry.create("b", () => second.promise);
  const prev = [chat("b"), chat("a", { title: "Renamed" }), chat("old")];

  // A refresh without them, and one that already has one of them in its server form.
  assert.deepEqual(registry.mergeChats(prev, [chat("old")]).map((c) => c.id), ["b", "a", "old"]);
  const listed = registry.mergeChats(prev, [chat("a"), chat("old")]);
  assert.deepEqual(listed.map((c) => `${c.id}:${c.title}`), ["b:Untitled chat", "a:Renamed", "old:Untitled chat"]);

  first.resolve();
  second.resolve();
  await settle();
  // Created, but a list read before that may still arrive.
  assert.deepEqual(registry.mergeChats(prev, [chat("old")]).map((c) => c.id), ["b", "a", "old"]);
  // Once listed, or after the grace period, the server list is authoritative.
  assert.deepEqual(registry.mergeChats(prev, [chat("a"), chat("old")]).map((c) => c.id), ["b", "a", "old"]);
  assert.deepEqual(registry.mergeChats(prev, [chat("old")]).map((c) => c.id), ["b", "old"]);
  clock = 1_000;
  assert.deepEqual(registry.mergeChats(prev, [chat("old")]).map((c) => c.id), ["old"]);
});

test("a deleted chat does not come back from a stale list", async () => {
  const registry = createChatRegistry();
  const create = deferred<void>();
  void registry.create("a", () => create.promise);
  registry.remove("a");
  assert.deepEqual(registry.mergeChats([], [chat("a")]), []);
  create.resolve();
  await settle();
  assert.ok(!registry.isKept("a"));
});

test("the create result fills in server values without undoing later changes", () => {
  const sent = chat("a", { memorySharing: { profile: true, preference: true, episodic: false } });
  const local = { ...sent, modelId: "m2", title: "Renamed" };
  const server = chat("a", {
    memorySharing: { profile: false, preference: false, episodic: false },
    systemPrompt: "Be brief.",
  });
  const merged = mergeCreatedChat(local, sent, server);
  assert.equal(merged.modelId, "m2");
  assert.equal(merged.title, "Renamed");
  assert.equal(merged.systemPrompt, "Be brief.");
  assert.deepEqual(merged.memorySharing, server.memorySharing);
});

test("the create payload carries the id and only the messages it is given", () => {
  const payload = chatCreatePayload(chat("a"));
  assert.equal(payload.id, "a");
  assert.equal(payload.title, "Untitled chat");
  assert.ok(!("messages" in payload));
  assert.ok(!("systemPrompt" in payload));
});
