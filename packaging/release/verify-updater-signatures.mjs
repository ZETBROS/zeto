#!/usr/bin/env node
// Verifies every Tauri updater signature (<artifact>.sig) in a directory against its artifact,
// using the updater public key checked in to tauri.conf.json. Exits non-zero on any failure.
// Usage: node verify-updater-signatures.mjs <tauri.conf.json> <artifact-dir>
import { createHash, createPublicKey, verify } from "node:crypto";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const COMMENT = "trusted comment: ";

/** Tauri stores Minisign files base64-encoded; returns the non-empty lines inside. */
function minisignLines(encoded) {
  return Buffer.from(encoded.trim(), "base64")
    .toString("utf8")
    .split(/\r?\n/)
    .filter(Boolean);
}

function loadPublicKey(confPath) {
  const pubkey = JSON.parse(readFileSync(confPath, "utf8")).plugins?.updater?.pubkey;
  if (!pubkey) throw new Error(`plugins.updater.pubkey is missing from ${confPath}`);
  const raw = Buffer.from(minisignLines(pubkey)[1] ?? "", "base64");
  if (raw.length !== 42 || raw.subarray(0, 2).toString() !== "Ed") {
    throw new Error("updater public key is not a Minisign Ed25519 key");
  }
  const jwk = { kty: "OKP", crv: "Ed25519", x: raw.subarray(10).toString("base64url") };
  return { keyId: raw.subarray(2, 10), key: createPublicKey({ key: jwk, format: "jwk" }) };
}

function checkSignature(publicKey, artifact, encodedSignature) {
  const lines = minisignLines(encodedSignature);
  if (lines.length !== 4 || !lines[2].startsWith(COMMENT)) throw new Error("malformed signature file");
  const blob = Buffer.from(lines[1], "base64");
  const globalSignature = Buffer.from(lines[3], "base64");
  const algorithm = blob.subarray(0, 2).toString();
  if (blob.length !== 74 || globalSignature.length !== 64 || !["Ed", "ED"].includes(algorithm)) {
    throw new Error("malformed signature payload");
  }
  if (!blob.subarray(2, 10).equals(publicKey.keyId)) throw new Error("signed with a different key");
  const signature = blob.subarray(10);
  const message = algorithm === "ED" ? createHash("blake2b512").update(artifact).digest() : artifact;
  if (!verify(null, message, publicKey.key, signature)) throw new Error("signature does not match the artifact");
  const trusted = Buffer.concat([signature, Buffer.from(lines[2].slice(COMMENT.length))]);
  if (!verify(null, trusted, publicKey.key, globalSignature)) throw new Error("trusted comment was altered");
}

const [confPath, directory] = process.argv.slice(2);
if (!confPath || !directory) {
  console.error("Usage: verify-updater-signatures.mjs <tauri.conf.json> <artifact-dir>");
  process.exit(2);
}

try {
  const publicKey = loadPublicKey(confPath);
  const signatures = readdirSync(directory).filter((name) => name.endsWith(".sig")).sort();
  if (signatures.length === 0) throw new Error(`no .sig files found in ${directory}`);
  let failures = 0;
  for (const name of signatures) {
    const artifact = join(directory, name.slice(0, -".sig".length));
    try {
      if (!existsSync(artifact)) throw new Error("signed artifact is missing");
      checkSignature(publicKey, readFileSync(artifact), readFileSync(join(directory, name), "utf8"));
      console.log(`verified ${name}`);
    } catch (error) {
      failures += 1;
      console.error(`ERROR: ${name}: ${error.message}`);
    }
  }
  if (failures > 0) process.exit(1);
} catch (error) {
  console.error(`ERROR: ${error.message}`);
  process.exit(1);
}
