/**
 * Noise_NN_25519_ChaChaPoly_SHA256 (the Noise Protocol Framework, revision 34) on noble's audited primitives. Each
 * side makes a fresh X25519 ephemeral. The cipher is ChaCha20-Poly1305 with the spec's 96-bit nonce (4 zero bytes,
 * then the counter little-endian); the hash is SHA-256, with the spec's HKDF (HMAC-SHA-256). Both roles are here: the phone is the initiator, and the
 * responder lets the tests play the computer. Nothing else in the kit reaches noble: the link's other modules see
 * {@link NoiseTransport} only.
 *
 * NN authenticates nobody. The link binds each side's Ed25519 device key to the handshake hash right after it
 * (`protocol.ts` `linkAuthMessage`), so a peer in the middle has a different hash and no signature.
 */
import { chacha20poly1305 } from "@noble/ciphers/chacha.js";
import { x25519 } from "@noble/curves/ed25519.js";
import { hmac } from "@noble/hashes/hmac.js";
import { sha256 } from "@noble/hashes/sha2.js";

export const NOISE_PROTOCOL = "Noise_NN_25519_ChaChaPoly_SHA256";
/** The largest Noise message, and so the largest WebSocket frame on the link. */
export const MAX_NOISE_MESSAGE = 65_535;
export const NOISE_TAG_LEN = 16;
/** The largest plaintext of one transport message. */
export const MAX_NOISE_PLAINTEXT = MAX_NOISE_MESSAGE - NOISE_TAG_LEN;
/** The link closes and shakes hands again after this many messages one way. */
export const MAX_LINK_MESSAGES = 2 ** 32;

const DH_LEN = 32;
const EMPTY = new Uint8Array(0);

/** Why a handshake or a transport message failed. One kind per cause the caller acts on. */
export class NoiseError extends Error {
  constructor(readonly kind: "message" | "decrypt" | "exhausted") {
    super(NOISE_MESSAGES[kind]);
    this.name = "NoiseError";
  }
}

const NOISE_MESSAGES: Record<NoiseError["kind"], string> = {
  message: "The link's handshake message is malformed.",
  decrypt: "A link message did not open.",
  exhausted: "The link used up its message counter.",
};

function concat(...parts: Uint8Array[]): Uint8Array {
  const out = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let at = 0;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out;
}

/** The spec's nonce: 32 bits of zeros, then the 64-bit counter, little-endian. */
function nonce(n: number): Uint8Array {
  const bytes = new Uint8Array(12);
  const view = new DataView(bytes.buffer);
  view.setUint32(4, n >>> 0, true);
  view.setUint32(8, Math.floor(n / 2 ** 32), true);
  return bytes;
}

/** HKDF as Noise defines it, with two outputs. */
function hkdf2(chainingKey: Uint8Array, input: Uint8Array): [Uint8Array, Uint8Array] {
  const temp = hmac(sha256, chainingKey, input);
  const first = hmac(sha256, temp, Uint8Array.of(1));
  const second = hmac(sha256, temp, concat(first, Uint8Array.of(2)));
  return [first, second];
}

/** A Noise CipherState: a key (none before the first DH) and its counter. */
class CipherState {
  private n = 0;
  constructor(private readonly key?: Uint8Array) {}

  get count(): number {
    return this.n;
  }

  encrypt(ad: Uint8Array, plaintext: Uint8Array): Uint8Array {
    if (!this.key) return plaintext;
    if (this.n >= MAX_LINK_MESSAGES) throw new NoiseError("exhausted");
    const out = chacha20poly1305(this.key, nonce(this.n), ad).encrypt(plaintext);
    this.n++;
    return out;
  }

  decrypt(ad: Uint8Array, ciphertext: Uint8Array): Uint8Array {
    if (!this.key) return ciphertext;
    if (this.n >= MAX_LINK_MESSAGES) throw new NoiseError("exhausted");
    let out: Uint8Array;
    try {
      out = chacha20poly1305(this.key, nonce(this.n), ad).decrypt(ciphertext);
    } catch {
      throw new NoiseError("decrypt");
    }
    // The counter moves only for a message that opened, as the spec says.
    this.n++;
    return out;
  }
}

class SymmetricState {
  private ck: Uint8Array;
  h: Uint8Array;
  private cipher = new CipherState();

  constructor(protocol: string) {
    const name = new TextEncoder().encode(protocol);
    this.h = name.length <= 32 ? concat(name, new Uint8Array(32 - name.length)) : sha256(name);
    this.ck = this.h;
  }

  mixHash(data: Uint8Array) {
    this.h = sha256(concat(this.h, data));
  }

  mixKey(input: Uint8Array) {
    const [ck, key] = hkdf2(this.ck, input);
    this.ck = ck;
    this.cipher = new CipherState(key);
  }

  encryptAndHash(plaintext: Uint8Array): Uint8Array {
    const ciphertext = this.cipher.encrypt(this.h, plaintext);
    this.mixHash(ciphertext);
    return ciphertext;
  }

  decryptAndHash(ciphertext: Uint8Array): Uint8Array {
    const plaintext = this.cipher.decrypt(this.h, ciphertext);
    this.mixHash(ciphertext);
    return plaintext;
  }

  split(): [CipherState, CipherState] {
    const [first, second] = hkdf2(this.ck, EMPTY);
    return [new CipherState(first), new CipherState(second)];
  }
}

/** The two directions after the handshake, and the handshake hash both sides sign. */
export interface NoiseTransport {
  /** The final `h`, 32 bytes. */
  readonly handshakeHash: Uint8Array;
  encrypt(plaintext: Uint8Array): Uint8Array;
  /** Throws {@link NoiseError} `decrypt` for a message that does not open: the link must close. */
  decrypt(ciphertext: Uint8Array): Uint8Array;
  /** Messages sent and received so far. */
  readonly counts: { sent: number; received: number };
}

function transport(h: Uint8Array, send: CipherState, receive: CipherState): NoiseTransport {
  return {
    handshakeHash: h,
    encrypt: (plaintext) => send.encrypt(EMPTY, plaintext),
    decrypt: (ciphertext) => receive.decrypt(EMPTY, ciphertext),
    get counts() {
      return { sent: send.count, received: receive.count };
    },
  };
}

/** An ephemeral X25519 secret: random, or fixed for test vectors. */
function ephemeral(secret?: Uint8Array): { secret: Uint8Array; public: Uint8Array } {
  const key = secret ?? x25519.utils.randomSecretKey();
  return { secret: key, public: x25519.getPublicKey(key) };
}

/**
 * The initiator (`-> e`, then `<- e, ee`). `ephemeral` is for test vectors only; a link always takes a fresh one.
 */
export class NoiseInitiator {
  private readonly state = new SymmetricState(NOISE_PROTOCOL);
  private readonly e: { secret: Uint8Array; public: Uint8Array };
  private step = 0;

  constructor(prologue: Uint8Array, options: { ephemeral?: Uint8Array } = {}) {
    this.state.mixHash(prologue);
    this.e = ephemeral(options.ephemeral);
  }

  /** Message 1: `e`, then the payload (in the clear: no key yet). */
  writeMessage1(payload: Uint8Array = EMPTY): Uint8Array {
    if (this.step !== 0) throw new NoiseError("message");
    this.step = 1;
    this.state.mixHash(this.e.public);
    return concat(this.e.public, this.state.encryptAndHash(payload));
  }

  /** Message 2: `e, ee`, then the encrypted payload. Returns the payload and the transport. */
  readMessage2(message: Uint8Array): { payload: Uint8Array; transport: NoiseTransport } {
    if (this.step !== 1 || message.length < DH_LEN + NOISE_TAG_LEN) throw new NoiseError("message");
    this.step = 2;
    const re = message.slice(0, DH_LEN);
    this.state.mixHash(re);
    this.state.mixKey(dh(this.e.secret, re));
    const payload = this.state.decryptAndHash(message.slice(DH_LEN));
    const [initiatorToResponder, responderToInitiator] = this.state.split();
    return { payload, transport: transport(this.state.h, initiatorToResponder, responderToInitiator) };
  }
}

/** The responder: the computer's side. The phone never runs it; the tests do. */
export class NoiseResponder {
  private readonly state = new SymmetricState(NOISE_PROTOCOL);
  private readonly e: { secret: Uint8Array; public: Uint8Array };
  private re?: Uint8Array;
  private step = 0;

  constructor(prologue: Uint8Array, options: { ephemeral?: Uint8Array } = {}) {
    this.state.mixHash(prologue);
    this.e = ephemeral(options.ephemeral);
  }

  readMessage1(message: Uint8Array): Uint8Array {
    if (this.step !== 0 || message.length < DH_LEN) throw new NoiseError("message");
    this.step = 1;
    this.re = message.slice(0, DH_LEN);
    this.state.mixHash(this.re);
    return this.state.decryptAndHash(message.slice(DH_LEN));
  }

  writeMessage2(payload: Uint8Array = EMPTY): { message: Uint8Array; transport: NoiseTransport } {
    if (this.step !== 1 || !this.re) throw new NoiseError("message");
    this.step = 2;
    this.state.mixHash(this.e.public);
    this.state.mixKey(dh(this.e.secret, this.re));
    const message = concat(this.e.public, this.state.encryptAndHash(payload));
    const [initiatorToResponder, responderToInitiator] = this.state.split();
    return { message, transport: transport(this.state.h, responderToInitiator, initiatorToResponder) };
  }
}

function dh(secret: Uint8Array, publicKey: Uint8Array): Uint8Array {
  try {
    return x25519.getSharedSecret(secret, publicKey);
  } catch {
    // A low-order point gives an all-zero secret, which noble refuses: the peer's key is not a key.
    throw new NoiseError("message");
  }
}
