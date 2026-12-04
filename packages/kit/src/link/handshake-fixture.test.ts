import { existsSync, readFileSync } from "node:fs";
import { ed25519 } from "@noble/curves/ed25519.js";
import { describe, expect, it } from "vitest";
import { NoiseInitiator } from "./noise";
import { FrameReader, fromBase64, linkAuthMessage, linkPrologue } from "./protocol";

/**
 * The shared fixture the computer side generates with fixed keys (`handshake-v1.fixture.json`), replayed by the
 * phone's code. Skipped until the file is in the tree. Field names are read in snake_case or camelCase:
 *
 * - `prologue` (hex), or `scope` / top-level `gatewayOrigin`, `tenantId`, `personId`, `computerId`;
 * - the phone's ephemeral secret (`phone_ephemeral`, `init_ephemeral`) and the handshake hash (`handshake_hash`);
 * - `messages`: in order, each `{ from: "phone" | "computer", payload?: hex, ciphertext: hex }`, the first two being
 *   the handshake; a transport message's payload is the link's plaintext (flag byte, then JSON);
 * - optionally the computer's Ed25519 public key (`computer_signing_key`, hex or base64): the computer's `auth` is
 *   then verified as the phone verifies it.
 */
const FIXTURE = new URL("./handshake-v1.fixture.json", import.meta.url);
const present = existsSync(FIXTURE);

type Fields = Record<string, unknown>;
const hex = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (byte) => parseInt(byte, 16));
const toHex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const camel = (name: string) => name.replace(/_([a-z])/g, (_, letter: string) => letter.toUpperCase());

function pick(fields: Fields | undefined, ...names: string[]): unknown {
  for (const name of names) {
    for (const key of [name, camel(name)]) if (fields && fields[key] !== undefined) return fields[key];
  }
  return undefined;
}

function bytes(value: unknown, what: string): Uint8Array {
  if (typeof value !== "string") throw new Error(`The fixture has no ${what}.`);
  if (/^[0-9a-f]*$/i.test(value) && value.length % 2 === 0) return hex(value);
  const decoded = fromBase64(value);
  if (!decoded) throw new Error(`The fixture's ${what} is neither hex nor base64.`);
  return decoded;
}

describe.skipIf(!present)("the computer's handshake fixture", () => {
  it("replays on the phone's side byte for byte", () => {
    const fixture = JSON.parse(readFileSync(FIXTURE, "utf8")) as Fields;
    const scope = (pick(fixture, "scope") as Fields | undefined) ?? fixture;
    const prologue = pick(fixture, "prologue") !== undefined
      ? bytes(pick(fixture, "prologue"), "prologue")
      : linkPrologue({ gatewayOrigin: String(pick(scope, "gateway_origin")), tenantId: String(pick(scope, "tenant_id")), personId: String(pick(scope, "person_id")), computerId: String(pick(scope, "computer_id")) });
    const phone = pick(fixture, "phone") as Fields | undefined;
    const ephemeral = bytes(pick(fixture, "phone_ephemeral", "init_ephemeral") ?? pick(phone, "ephemeral"), "phone ephemeral");
    const messages = pick(fixture, "messages") as Fields[];
    expect(Array.isArray(messages) && messages.length >= 2).toBe(true);

    const initiator = new NoiseInitiator(prologue, { ephemeral });
    const first = initiator.writeMessage1(messages[0]!.payload ? bytes(messages[0]!.payload, "payload") : undefined);
    expect(toHex(first)).toBe(toHex(bytes(pick(messages[0], "ciphertext", "frame"), "message 1")));
    const { transport } = initiator.readMessage2(bytes(pick(messages[1], "ciphertext", "frame"), "message 2"));
    expect(toHex(transport.handshakeHash)).toBe(toHex(bytes(pick(fixture, "handshake_hash"), "handshake hash")));

    const computerKey = pick(fixture, "computer_signing_key") ?? pick(pick(fixture, "computer") as Fields | undefined, "signing_key", "public_key");
    const reader = new FrameReader();
    // Each direction has its own counter, so only the order within one direction matters. Without `from`, transport
    // messages alternate phone first, as cacophony's do.
    for (const [index, message] of messages.slice(2).entries()) {
      const from = pick(message, "from", "direction") ?? (index % 2 === 0 ? "phone" : "computer");
      const ciphertext = bytes(pick(message, "ciphertext", "frame"), "transport message");
      if (from === "phone") {
        // The phone's own messages: encrypting the fixture's plaintext gives its exact bytes.
        expect(toHex(transport.encrypt(bytes(pick(message, "payload", "plaintext"), "phone payload")))).toBe(toHex(ciphertext));
        continue;
      }
      const plaintext = transport.decrypt(ciphertext);
      if (pick(message, "payload", "plaintext") !== undefined) expect(toHex(plaintext)).toBe(toHex(bytes(pick(message, "payload", "plaintext"), "computer payload")));
      const object = reader.push(plaintext);
      if (object?.type === "auth" && computerKey !== undefined) {
        const signature = fromBase64(String(object.sig));
        expect(signature && ed25519.verify(signature, linkAuthMessage("computer", transport.handshakeHash), bytes(computerKey, "computer signing key"))).toBe(true);
      }
    }
  });
});
