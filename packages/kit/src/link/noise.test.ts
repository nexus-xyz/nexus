import { describe, expect, it } from "vitest";
import { MAX_LINK_MESSAGES, NOISE_PROTOCOL, NoiseError, NoiseInitiator, NoiseResponder } from "./noise";

const hex = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (byte) => parseInt(byte, 16));
const toHex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");

/**
 * The cacophony test vector for this pattern (cacophony's `vectors/cacophony.txt`, as snow ships it): fixed
 * ephemerals and prologue, two handshake messages with payloads, then four transport messages, alternating.
 */
const CACOPHONY = {
  protocol_name: "Noise_NN_25519_ChaChaPoly_SHA256",
  init_prologue: "4a6f686e2047616c74",
  init_ephemeral: "893e28b9dc6ca8d611ab664754b8ceb7bac5117349a4439a6b0569da977c464a",
  resp_prologue: "4a6f686e2047616c74",
  resp_ephemeral: "bbdb4cdbd309f1a1f2e1456967fe288cadd6f712d65dc7b7793d5e63da6b375b",
  handshake_hash: "9223fec1b892ec9d0dc2fb3bbeb261f170d1ea679f9c44ccf34aa131b4f5d97e",
  messages: [
    { payload: "4c756477696720766f6e204d69736573", ciphertext: "ca35def5ae56cec33dc2036731ab14896bc4c75dbb07a61f879f8e3afa4c79444c756477696720766f6e204d69736573" },
    { payload: "4d757272617920526f746862617264", ciphertext: "95ebc60d2b1fa672c1f46a8aa265ef51bfe38e7ccb39ec5be34069f144808843a0ff96bdf86b579ef7dbf94e812a7470b903c20a85a87e3a1fe863264ae547" },
    { payload: "462e20412e20486179656b", ciphertext: "eb1a3e3d80c1792b1bb9cb0e1382f8d8322bfb1ca7c4c8517bb686" },
    { payload: "4361726c204d656e676572", ciphertext: "c781b198d2a974eb1da2c7d518c000cf6396de87ca540963c03713" },
    { payload: "4a65616e2d426170746973746520536179", ciphertext: "c77048eb6919fdfe8fe45842bfc5b8d1ff50d1e20c717453ccdfe6176d805b996d" },
    { payload: "457567656e2042f6686d20766f6e2042617765726b", ciphertext: "61834d7069dcfb7a1adf8d5ac910f83fa04c73a67789895c6f5f995c5db2ce88e49b124178" },
  ],
};

describe("Noise_NN_25519_ChaChaPoly_SHA256", () => {
  it("is the pattern the vectors name", () => {
    expect(NOISE_PROTOCOL).toBe(CACOPHONY.protocol_name);
  });

  it("matches the cacophony vector byte for byte, both roles", () => {
    const [m1, m2, ...transport] = CACOPHONY.messages;
    const initiator = new NoiseInitiator(hex(CACOPHONY.init_prologue), { ephemeral: hex(CACOPHONY.init_ephemeral) });
    const responder = new NoiseResponder(hex(CACOPHONY.resp_prologue), { ephemeral: hex(CACOPHONY.resp_ephemeral) });

    const first = initiator.writeMessage1(hex(m1!.payload));
    expect(toHex(first)).toBe(m1!.ciphertext);
    expect(toHex(responder.readMessage1(first))).toBe(m1!.payload);

    const second = responder.writeMessage2(hex(m2!.payload));
    expect(toHex(second.message)).toBe(m2!.ciphertext);
    const read = initiator.readMessage2(second.message);
    expect(toHex(read.payload)).toBe(m2!.payload);

    expect(toHex(read.transport.handshakeHash)).toBe(CACOPHONY.handshake_hash);
    expect(toHex(second.transport.handshakeHash)).toBe(CACOPHONY.handshake_hash);

    // Transport messages alternate, initiator first.
    transport.forEach((message, index) => {
      const [sender, receiver] = index % 2 === 0 ? [read.transport, second.transport] : [second.transport, read.transport];
      const ciphertext = sender.encrypt(hex(message.payload));
      expect(toHex(ciphertext)).toBe(message.ciphertext);
      expect(toHex(receiver.decrypt(ciphertext))).toBe(message.payload);
    });
    expect(read.transport.counts).toEqual({ sent: 2, received: 2 });
  });

  it("fails on a different prologue, a changed byte and a replayed message", () => {
    const initiator = new NoiseInitiator(new TextEncoder().encode("a"));
    const responder = new NoiseResponder(new TextEncoder().encode("b"));
    responder.readMessage1(initiator.writeMessage1());
    expect(() => initiator.readMessage2(responder.writeMessage2().message)).toThrow(NoiseError);

    const phone = new NoiseInitiator(new Uint8Array());
    const computer = new NoiseResponder(new Uint8Array());
    computer.readMessage1(phone.writeMessage1());
    const second = computer.writeMessage2();
    const { transport } = phone.readMessage2(second.message);
    const sealed = transport.encrypt(new TextEncoder().encode("hello"));
    const changed = sealed.slice();
    changed[0]! ^= 1;
    expect(() => second.transport.decrypt(changed)).toThrow(NoiseError);
    expect(new TextDecoder().decode(second.transport.decrypt(sealed))).toBe("hello");
    // The counter moved: the same message again does not open.
    expect(() => second.transport.decrypt(sealed)).toThrow(NoiseError);
  });

  it("refuses a short or out-of-order handshake message", () => {
    const initiator = new NoiseInitiator(new Uint8Array());
    expect(() => initiator.readMessage2(new Uint8Array(80))).toThrow(NoiseError);
    initiator.writeMessage1();
    expect(() => initiator.readMessage2(new Uint8Array(10))).toThrow(NoiseError);
    expect(MAX_LINK_MESSAGES).toBe(2 ** 32);
  });
});
