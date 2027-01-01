// Offline tests. Signatures come from the Tauri CLI with throwaway keys generated here.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { appendFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";

const verifier = join(dirname(fileURLToPath(import.meta.url)), "verify-updater-signatures.mjs");
const tauriCli = createRequire(import.meta.url).resolve("@tauri-apps/cli/tauri.js");
const root = mkdtempSync(join(tmpdir(), "zeto-sig-test-"));

function tauri(...args) {
  // Never pick up a real signing key from the environment.
  const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith("TAURI_")));
  const result = spawnSync(process.execPath, [tauriCli, ...args], { env, encoding: "utf8" });
  assert.equal(result.status, 0, result.stderr);
}

function generateKey(name) {
  const path = join(root, name);
  tauri("signer", "generate", "--ci", "-p", "test-only", "-w", path);
  return { path, pubkey: readFileSync(`${path}.pub`, "utf8").trim() };
}

let release;
let stranger;
before(() => {
  release = generateKey("release.key");
  stranger = generateKey("stranger.key");
});
after(() => rmSync(root, { recursive: true, force: true }));

/** A directory holding one artifact signed by `key`, plus a config trusting the release key. */
function fixture(name, key = release) {
  const dir = join(root, name);
  mkdirSync(dir);
  const artifact = join(dir, "Zeto-setup.exe");
  writeFileSync(artifact, "fake installer payload");
  tauri("signer", "sign", "-f", key.path, "-p", "test-only", artifact);
  const conf = join(root, `${name}.conf.json`);
  writeFileSync(conf, JSON.stringify({ plugins: { updater: { pubkey: release.pubkey } } }));
  return { dir, artifact, conf };
}

function run({ conf, dir }) {
  return spawnSync(process.execPath, [verifier, conf, dir], { encoding: "utf8" });
}

test("accepts a signature made by the checked-in key", () => {
  const result = run(fixture("good"));
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /verified Zeto-setup\.exe\.sig/);
});

test("rejects an altered artifact", () => {
  const f = fixture("altered");
  appendFileSync(f.artifact, "x");
  const result = run(f);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /does not match/);
});

test("rejects a signature from another key", () => {
  const result = run(fixture("stranger", stranger));
  assert.equal(result.status, 1);
  assert.match(result.stderr, /different key/);
});

test("rejects an altered trusted comment", () => {
  const f = fixture("comment");
  const text = Buffer.from(readFileSync(`${f.artifact}.sig`, "utf8"), "base64").toString("utf8");
  const edited = text.replace("\ntrusted comment: ", "\ntrusted comment: edited ");
  writeFileSync(`${f.artifact}.sig`, Buffer.from(edited).toString("base64"));
  assert.match(run(f).stderr, /trusted comment was altered/);
});

test("rejects a signature whose artifact is missing", () => {
  const f = fixture("missing");
  rmSync(f.artifact);
  assert.match(run(f).stderr, /artifact is missing/);
});

test("rejects a directory without signatures", () => {
  const f = fixture("empty");
  rmSync(`${f.artifact}.sig`);
  const result = run(f);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /no \.sig files/);
});
