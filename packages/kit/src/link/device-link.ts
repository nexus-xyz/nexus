/**
 * Device link v1, the phone's end: one end-to-end encrypted link to one computer over one WebSocket, direct on a
 * private network or through Gateway's blind relay. The caller opens the socket; {@link openDeviceLink} runs the Noise
 * handshake (`noise.ts`), the Ed25519 `auth` exchange over the handshake hash, waits for the computer's `hello`, and
 * returns a {@link DeviceLink}: computer requests, code commands, live sessions and control state, with ping/pong as the
 * only heartbeat. Gateway, when it relays, sees ciphertext only.
 */
import { MAX_NOISE_MESSAGE, NoiseError, NoiseInitiator, type NoiseTransport } from "./noise";
import {
  base64,
  type CommandState,
  frameObject,
  FrameReader,
  fromBase64,
  type LinkControl,
  type LinkHello,
  linkAuthMessage,
  linkPrologue,
  type LinkScope,
  type LinkThreadSummary,
  readCommandState,
  readControl,
  readHello,
  readLinkEvents,
  readThreadSummary,
} from "./protocol";

/** From the WebSocket's open to the computer's verified `auth` and its `hello`. */
export const LINK_HANDSHAKE_MS = 10_000;
/** A side pings after this long without receiving anything. */
export const LINK_PING_MS = 15_000;
/** This long without receiving anything, and the link is dead. */
export const LINK_DEAD_MS = 45_000;
/** How long one request or command may wait for its answer. */
export const LINK_REQUEST_MS = 30_000;
/** A link shakes hands again after a day. */
export const LINK_MAX_AGE_MS = 24 * 60 * 60 * 1000;

const OPEN = 1;
const CLOSED = 3;

/**
 * What the link needs of a WebSocket: React Native's and the browser's fit. Binary frames only; `binaryType` is set to
 * `arraybuffer`.
 */
export interface LinkSocket {
  readonly readyState: number;
  binaryType?: string;
  onopen: ((event: never) => void) | null;
  onerror: ((event: never) => void) | null;
  onclose: ((event: never) => void) | null;
  onmessage: ((event: never) => void) | null;
  send(data: ArrayBuffer | Uint8Array): void;
  close(code?: number, reason?: string): void;
}

/**
 * Why a link ended. `refused`: no handshake (the socket failed, or Gateway refused: the computer is offline).
 * `auth`: the other side is not who it must be. `timeout`: no handshake or no answer in time. `dead`: 45 s of silence.
 * `closed`: the socket closed, or this side closed it. `protocol`: the computer broke the protocol.
 */
export class LinkError extends Error {
  constructor(readonly kind: "refused" | "auth" | "timeout" | "dead" | "closed" | "protocol", message?: string, readonly code?: string) {
    super(message ?? LINK_MESSAGES[kind]);
    this.name = "LinkError";
  }
}

const LINK_MESSAGES: Record<LinkError["kind"], string> = {
  refused: "Couldn't reach the computer.",
  auth: "The computer's identity could not be verified.",
  timeout: "The computer did not answer in time.",
  dead: "The connection to the computer was lost.",
  closed: "The connection to the computer closed.",
  protocol: "The computer sent something this phone does not understand.",
};

/** What the phone checks of the computer at `auth`: its runner device and that device's Ed25519 key. */
export interface LinkPeer {
  runnerDeviceId: string;
  signingKey: Uint8Array;
}

export interface OpenLinkOptions {
  socket: LinkSocket;
  scope: LinkScope;
  /** This phone: its device id, and a signer with its Ed25519 key. */
  phone: { deviceId: string; sign: (message: Uint8Array) => Promise<Uint8Array> };
  /** The computer as this phone verified it (its signed record, a trusted device). */
  computer: LinkPeer;
  /** Ed25519 verification (`e2e.ts`'s on WebCrypto, or noble's). */
  verify: (signingKey: Uint8Array, message: Uint8Array, signature: Uint8Array) => Promise<boolean>;
  /** Hears the link end after it opened, once, with why. */
  onClose?: (error: LinkError) => void;
  /** Tests only: a fixed ephemeral key, a clock and timers. */
  ephemeral?: Uint8Array;
  now?: () => number;
  handshakeMs?: number;
  requestMs?: number;
  pingMs?: number;
  deadMs?: number;
}

/**
 * What a watch hears: events (plaintext objects with `seq`), the session's summary, and its control state. `error`:
 * the computer ended the watch (`unknown_thread`, `content_stays`, …); it is no longer on this link.
 */
export interface WatchListener {
  events?: (events: Array<Record<string, unknown> & { seq: number }>) => void;
  thread?: (summary: LinkThreadSummary) => void;
  control?: (control: LinkControl) => void;
  error?: (code: string, message: string) => void;
}

export interface DeviceLink {
  readonly hello: LinkHello;
  /** Whether the link still carries messages. */
  readonly open: boolean;
  /**
   * A computer request: `request` is the same JSON the phone seals for the mailbox. Resolves with the computer's
   * `reply`; rejects with {@link LinkError} (closed before the reply, or no reply in time) or {@link LinkReplyError}.
   */
  request(request: object, options?: { id?: string; timeoutMs?: number }): Promise<unknown>;
  /**
   * A code command (send, stop, approve). `onState` hears each state; the promise resolves with the final one,
   * `completed` or `rejected` (with the computer's reason). A link that ends first rejects: the command may have run.
   * `sent`: the frame went out (false when the link was already closed). Send the same action again with the same
   * `id`, and the computer's never-run-twice reservation keeps it from running twice.
   */
  command(input: { id?: string; threadId: string; action: object }, onState?: (state: CommandState, reason?: string) => void): { id: string; sent: boolean; done: Promise<{ state: "completed" | "rejected"; reason?: string }> };
  /**
   * Follows a session: the backlog after `after`, then live events, its summary when it changes, and its control
   * state. Several listeners on one session share one watch. Returns the unwatch.
   */
  watch(threadId: string, after: number, listener: WatchListener): () => void;
  /** The last control state the computer sent for a session, if a watch is on it. */
  control(threadId: string): LinkControl | undefined;
  /** Resolves when no request or command waits for an answer: the link can close without losing one. */
  idle(): Promise<void>;
  close(): void;
}

/** The computer answered a request or command with `error`. */
export class LinkReplyError extends Error {
  constructor(readonly code: string, message: string) {
    super(message || "The computer refused this request.");
    this.name = "LinkReplyError";
  }
}

type Waiter = { resolve: (value: unknown) => void; reject: (error: Error) => void; timer: ReturnType<typeof setTimeout>; onState?: (state: CommandState, reason?: string) => void; command: boolean };
type Watch = { listeners: Set<WatchListener>; control?: LinkControl; after: number };

function uuid(): string {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(16));
  bytes[6] = (bytes[6]! & 15) | 64;
  bytes[8] = (bytes[8]! & 63) | 128;
  const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

function bytesOf(data: unknown): Uint8Array | undefined {
  if (data instanceof Uint8Array) return data;
  if (data instanceof ArrayBuffer) return new Uint8Array(data);
  if (ArrayBuffer.isView(data)) return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
  return undefined;
}

/**
 * Shakes hands on `socket` (not open yet, or open) and resolves with the link once the computer proved its device and
 * said hello. Rejects with {@link LinkError}; the socket is closed then.
 */
export function openDeviceLink(options: OpenLinkOptions): Promise<DeviceLink> {
  const { socket, scope, phone, computer } = options;
  const now = options.now ?? Date.now;
  const requestMs = options.requestMs ?? LINK_REQUEST_MS;
  const pingMs = options.pingMs ?? LINK_PING_MS;
  const deadMs = options.deadMs ?? LINK_DEAD_MS;
  socket.binaryType = "arraybuffer";

  const initiator = new NoiseInitiator(linkPrologue(scope), options.ephemeral ? { ephemeral: options.ephemeral } : {});
  let noise: NoiseTransport | undefined;
  const reader = new FrameReader();
  let phase: "socket" | "noise" | "auth" | "hello" | "open" | "ended" = "socket";
  let verified = false;
  let opened = 0;
  let lastHeard = now();
  let pinged = false;
  let ticker: ReturnType<typeof setInterval> | undefined;
  const waiters = new Map<string, Waiter>();
  const watches = new Map<string, Watch>();
  const idlers: Array<() => void> = [];
  // Inbound frames are handled one at a time, in order: `auth` verifies asynchronously, and Noise's counters are strict.
  let queue = Promise.resolve();

  let settle!: { resolve: (link: DeviceLink) => void; reject: (error: LinkError) => void };
  const ready = new Promise<DeviceLink>((resolve, reject) => { settle = { resolve, reject }; });
  const handshakeTimer = setTimeout(() => end(new LinkError("timeout")), options.handshakeMs ?? LINK_HANDSHAKE_MS);

  const sendObject = (value: object) => {
    if (!noise || socket.readyState !== OPEN) throw new LinkError("closed");
    for (const frame of frameObject(value)) socket.send(noise.encrypt(frame));
  };

  // A function, so a check after an `await` reads the phase now and not the one narrowed before it.
  const ended = () => phase === "ended";

  const checkIdle = () => {
    if (waiters.size) return;
    for (const idle of idlers.splice(0)) idle();
  };

  function end(error: LinkError, code = error.kind === "auth" || error.kind === "protocol" ? 1008 : 1000) {
    if (phase === "ended") return;
    const wasOpen = phase === "open";
    phase = "ended";
    clearTimeout(handshakeTimer);
    clearInterval(ticker);
    for (const [id, waiter] of waiters) {
      clearTimeout(waiter.timer);
      waiter.reject(error);
      waiters.delete(id);
    }
    checkIdle();
    watches.clear();
    if (socket.readyState !== CLOSED) {
      try { socket.close(code); } catch { /* Already closing. */ }
    }
    if (wasOpen) options.onClose?.(error);
    else settle.reject(error);
  }

  const failAuth = (message?: string) => {
    try { if (noise && socket.readyState === OPEN) sendObject({ type: "error", code: "auth_failed" }); } catch { /* Closing anyway. */ }
    end(new LinkError("auth", message));
  };

  const link: DeviceLink = {
    get hello() { return hello!; },
    get open() { return phase === "open" && socket.readyState === OPEN; },
    request(request, requestOptions = {}) {
      const id = requestOptions.id ?? uuid();
      return track(id, { type: "request", id, request }, requestOptions.timeoutMs ?? requestMs, false);
    },
    command(input, onState) {
      const id = input.id ?? uuid();
      let sent = false;
      const done = track(id, { type: "command", id, threadId: input.threadId, action: input.action }, requestMs, true, onState, () => { sent = true; }) as Promise<{ state: "completed" | "rejected"; reason?: string }>;
      return { id, sent, done };
    },
    watch(threadId, after, listener) {
      let watch = watches.get(threadId);
      const fresh = !watch;
      if (!watch) {
        watch = { listeners: new Set(), after };
        watches.set(threadId, watch);
      }
      watch.listeners.add(listener);
      if (!fresh && watch.control) listener.control?.(watch.control);
      // A second listener that needs an older backlog asks again; listeners keep events by `seq`, so a repeat is harmless.
      if (fresh || after < watch.after) {
        watch.after = Math.min(watch.after, after);
        try { sendObject({ type: "watch", threadId, after }); } catch { /* The close reaches the caller. */ }
      }
      return () => {
        const current = watches.get(threadId);
        if (!current?.listeners.delete(listener) || current.listeners.size) return;
        watches.delete(threadId);
        try { sendObject({ type: "unwatch", threadId }); } catch { /* Closed already. */ }
      };
    },
    control: (threadId) => watches.get(threadId)?.control,
    idle: () => waiters.size ? new Promise<void>((resolve) => idlers.push(resolve)) : Promise.resolve(),
    close: () => end(new LinkError("closed")),
  };
  let hello: LinkHello | undefined;

  function track(id: string, message: object, timeoutMs: number, command: boolean, onState?: Waiter["onState"], onSent?: () => void): Promise<unknown> {
    if (!link.open) return Promise.reject(new LinkError("closed"));
    if (waiters.has(id)) return Promise.reject(new Error("This request is already waiting for the computer."));
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        waiters.delete(id);
        reject(new LinkError("timeout"));
        checkIdle();
      }, timeoutMs);
      waiters.set(id, { resolve, reject, timer, command, ...(onState ? { onState } : {}) });
      try {
        sendObject(message);
        onSent?.();
      } catch (error) {
        clearTimeout(timer);
        waiters.delete(id);
        reject(error instanceof LinkError ? error : new LinkError("closed"));
        checkIdle();
      }
    });
  }

  function finish(id: string, outcome: { value: unknown } | { error: Error }) {
    const waiter = waiters.get(id);
    if (!waiter) return;
    clearTimeout(waiter.timer);
    waiters.delete(id);
    if ("value" in outcome) waiter.resolve(outcome.value);
    else waiter.reject(outcome.error);
    checkIdle();
  }

  async function handle(frame: Uint8Array) {
    if (phase === "ended") return;
    if (phase === "noise") {
      let transport: NoiseTransport;
      try {
        transport = initiator.readMessage2(frame).transport;
      } catch {
        return end(new LinkError("auth"));
      }
      noise = transport;
      phase = "auth";
      const signature = await phone.sign(linkAuthMessage("phone", transport.handshakeHash));
      if (ended()) return;
      sendObject({ type: "auth", device: phone.deviceId, sig: base64(signature) });
      return;
    }
    if (!noise) return end(new LinkError("protocol"));
    let message: Record<string, unknown> | undefined;
    try {
      message = reader.push(noise.decrypt(frame));
    } catch (error) {
      return error instanceof NoiseError && phase !== "open" ? end(new LinkError("auth")) : end(new LinkError("protocol"));
    }
    if (!message) return;
    const type = message.type;
    if (!verified) {
      // Nothing but `auth` before it verifies; the computer's refusal ends the handshake.
      if (type === "error") return end(new LinkError("auth", typeof message.message === "string" ? message.message : undefined, typeof message.code === "string" ? message.code : undefined));
      if (type !== "auth") return failAuth();
      const signature = typeof message.sig === "string" ? fromBase64(message.sig) : undefined;
      if (message.device !== computer.runnerDeviceId || message.computer !== scope.computerId || signature?.length !== 64
        || !await options.verify(computer.signingKey, linkAuthMessage("computer", noise.handshakeHash), signature)) return failAuth();
      if (ended()) return;
      verified = true;
      phase = "hello";
      return;
    }
    if (phase === "hello") {
      if (type === "error") return end(new LinkError("refused", typeof message.message === "string" ? message.message : undefined, typeof message.code === "string" ? message.code : undefined));
      if (type !== "hello") return;
      hello = readHello(message);
      phase = "open";
      clearTimeout(handshakeTimer);
      opened = now();
      ticker = setInterval(tick, Math.min(5000, pingMs));
      settle.resolve(link);
      return;
    }
    dispatch(type, message);
  }

  function dispatch(type: unknown, message: Record<string, unknown>) {
    const id = typeof message.id === "string" ? message.id : undefined;
    switch (type) {
      case "ping":
        try { sendObject({ type: "pong", t: message.t }); } catch { /* The close reaches the caller. */ }
        return;
      case "pong":
        return;
      case "reply":
        if (id && !waiters.get(id)?.command) finish(id, { value: message.reply });
        return;
      case "command.state": {
        const waiter = id ? waiters.get(id) : undefined;
        const state = readCommandState(message.state);
        if (!id || !waiter?.command || !state) return;
        const reason = typeof message.reason === "string" ? message.reason : undefined;
        waiter.onState?.(state, reason);
        if (state !== "claimed") finish(id, { value: { state, ...(reason ? { reason } : {}) } });
        else {
          // Claimed: the computer runs it now; the result may take as long as the action does.
          clearTimeout(waiter.timer);
          waiter.timer = setTimeout(() => finish(id, { error: new LinkError("timeout") }), requestMs * 4);
        }
        return;
      }
      case "events": {
        const watch = typeof message.threadId === "string" ? watches.get(message.threadId) : undefined;
        const events = readLinkEvents(message.events);
        if (!watch || !events.length) return;
        for (const listener of [...watch.listeners]) listener.events?.(events);
        return;
      }
      case "thread": {
        const summary = readThreadSummary(message);
        const watch = summary ? watches.get(summary.threadId) : undefined;
        if (!watch || !summary) return;
        for (const listener of [...watch.listeners]) listener.thread?.(summary);
        return;
      }
      case "control": {
        const control = readControl(message);
        const watch = control ? watches.get(control.threadId) : undefined;
        if (!watch || !control) return;
        watch.control = control;
        for (const listener of [...watch.listeners]) listener.control?.(control);
        return;
      }
      case "error": {
        const code = typeof message.code === "string" ? message.code : "error";
        const text = typeof message.message === "string" ? message.message : "";
        if (id && waiters.has(id)) return finish(id, { error: new LinkReplyError(code, text) });
        // An error about a watch names its thread (section 10.8): the computer no longer serves it, so the watch ends
        // here too, and its listeners decide what follows (watch again, or Gateway's stream).
        const threadId = typeof message.threadId === "string" ? message.threadId : undefined;
        const watch = threadId ? watches.get(threadId) : undefined;
        if (!watch || !threadId) return;
        watches.delete(threadId);
        for (const listener of [...watch.listeners]) listener.error?.(code, text);
        return;
      }
      default:
        // A newer computer's message: ignored.
        return;
    }
  }

  function tick() {
    if (phase !== "open") return;
    const at = now();
    if (at - lastHeard >= deadMs) return end(new LinkError("dead"));
    if (at - opened >= LINK_MAX_AGE_MS || (noise && Math.max(noise.counts.sent, noise.counts.received) >= 2 ** 32 - 16)) return end(new LinkError("closed"));
    if (at - lastHeard >= pingMs && !pinged) {
      pinged = true;
      try { sendObject({ type: "ping", t: at }); } catch { /* The close reaches the caller. */ }
    }
  }

  socket.onopen = () => {
    if (phase !== "socket") return;
    phase = "noise";
    try {
      socket.send(initiator.writeMessage1());
    } catch {
      end(new LinkError("refused"));
    }
  };
  socket.onerror = () => {
    if (phase === "socket" || phase === "noise") end(new LinkError("refused"));
  };
  socket.onclose = () => {
    end(phase === "socket" || phase === "noise" ? new LinkError("refused") : new LinkError("closed"));
  };
  socket.onmessage = (event: never) => {
    const frame = bytesOf((event as { data?: unknown }).data);
    // Text frames are never used on the link.
    if (!frame) return end(new LinkError("protocol"));
    if (frame.length > MAX_NOISE_MESSAGE) return end(new LinkError("protocol"));
    lastHeard = now();
    pinged = false;
    queue = queue.then(() => handle(frame)).catch(() => end(new LinkError("protocol")));
  };
  if (socket.readyState === OPEN) socket.onopen?.(undefined as never);
  return ready;
}
