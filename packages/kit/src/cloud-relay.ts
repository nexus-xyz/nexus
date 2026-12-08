/**
 * The host's protocol on a cloud machine's stream (`CoreClient.cloudMachineConnect`), as nexus-host's `src/server.rs`
 * serves it:
 *
 * 1. The client says hello first: `{ "hello": { "token", "protocol" } }`. Gateway checked the person, so the host does
 *    not check a relayed hello's token, and it is empty here. The host answers `{ "hello": { … } }`, or
 *    `{ "error": "…" }` and closes.
 * 2. Then calls `{ "id", "call", "args" }`, each answered `{ "id", "ok" }` or `{ "id", "error" }` in the order they
 *    finish. Pushed events (`{ "event", "payload" }`) come between them.
 *
 * The phone uses the same calls as Desktop.
 */

/** The host protocol this client speaks (nexus-workbench `api::PROTOCOL`). */
export const HOST_PROTOCOL = 1;
/** How long the hello may take, as the desktop waits (nexus-remote `client.rs`). */
export const RELAY_HELLO_MS = 20_000;
/** How long one call may wait for its answer. */
export const RELAY_CALL_MS = 30_000;

// The socket's ready states, as numbers: React Native's WebSocket has no static constants on every version.
const OPEN = 1;
const CLOSED = 3;

/**
 * What the relay needs of a WebSocket: the platform's own (the browser's, React Native's) fits. Handlers take the
 * platform's own event types; the relay reads only a message's `data`.
 */
export interface RelaySocket {
  readonly readyState: number;
  onopen: ((event: never) => void) | null;
  onerror: ((event: never) => void) | null;
  onclose: ((event: never) => void) | null;
  onmessage: ((event: never) => void) | null;
  send(data: string): void;
  close(): void;
}

/** One answer of the host's: its hello's fields. */
export interface RelayHostHello {
  version?: string;
  protocol?: number;
  machine?: string;
  features?: string[];
}

export interface CloudRelay {
  /**
   * One call; rejects with the host's error text, a closed stream or a timeout. A timeout also ends the stream: it may
   * be half open after a network change, with no close coming, so the caller opens a new one.
   */
  call(name: string, args: Record<string, unknown>): Promise<unknown>;
  /** Whether the stream still takes calls. */
  open(): boolean;
  close(): void;
}

export class RelayError extends Error {
  constructor(message: string, readonly kind: "refused" | "closed" | "timeout" | "host") {
    super(message);
    this.name = "RelayError";
  }
}

type Pending = { resolve: (value: unknown) => void; reject: (error: Error) => void; timer: ReturnType<typeof setTimeout> };

/**
 * Says hello on `socket` and resolves once the host answered it. `onEvent` gets each pushed event; `onClose` hears the
 * stream end after the hello (it closed, or a call timed out), so the caller opens a new one for its next call.
 */
export function openCloudRelay(
  socket: RelaySocket,
  options: { onEvent?: (event: string, payload: unknown) => void; onClose?: () => void; helloMs?: number; callMs?: number } = {},
): Promise<CloudRelay> {
  const pending = new Map<number, Pending>();
  let next = 1;
  let ended = false;
  const callMs = options.callMs ?? RELAY_CALL_MS;
  const fail = (error: RelayError) => {
    ended = true;
    for (const [id, call] of pending) {
      clearTimeout(call.timer);
      call.reject(error);
      pending.delete(id);
    }
  };
  // The stream ends on this side: the calls in flight fail, and the caller hears it once.
  const drop = () => {
    if (ended) return;
    fail(new RelayError("The session's machine is not connected.", "closed"));
    if (socket.readyState !== CLOSED) socket.close();
    options.onClose?.();
  };
  const relay: CloudRelay = {
    call(name, args) {
      if (ended || socket.readyState !== OPEN) return Promise.reject(new RelayError("The session's machine is not connected.", "closed"));
      const id = next++;
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => {
          pending.delete(id);
          reject(new RelayError("The session's machine did not answer in time.", "timeout"));
          drop();
        }, callMs);
        pending.set(id, { resolve, reject, timer });
        try {
          socket.send(JSON.stringify({ id, call: name, args }));
        } catch {
          clearTimeout(timer);
          pending.delete(id);
          reject(new RelayError("The session's machine is not connected.", "closed"));
        }
      });
    },
    open: () => !ended && socket.readyState === OPEN,
    close() {
      fail(new RelayError("The session's machine is not connected.", "closed"));
      if (socket.readyState !== CLOSED) socket.close();
    },
  };

  return new Promise((resolve, reject) => {
    let greeted = false;
    const helloTimer = setTimeout(() => {
      if (greeted) return;
      ended = true;
      reject(new RelayError("The session's machine did not answer in time.", "timeout"));
      socket.close();
    }, options.helloMs ?? RELAY_HELLO_MS);
    const refuse = (error: RelayError) => {
      clearTimeout(helloTimer);
      ended = true;
      reject(error);
    };
    socket.onopen = () => {
      try {
        socket.send(JSON.stringify({ hello: { token: "", protocol: HOST_PROTOCOL } }));
      } catch {
        refuse(new RelayError("Couldn't reach the session's machine.", "closed"));
      }
    };
    socket.onerror = () => {
      if (!greeted) refuse(new RelayError("Couldn't reach the session's machine.", "refused"));
    };
    socket.onclose = () => {
      if (!greeted) refuse(new RelayError("Couldn't reach the session's machine.", "refused"));
      else drop();
    };
    socket.onmessage = (event: never) => {
      const message = parse((event as { data?: unknown }).data);
      if (!message) return;
      if (!greeted) {
        if (typeof message.error === "string") {
          refuse(new RelayError(message.error, "host"));
          socket.close();
          return;
        }
        if (message.hello && typeof message.hello === "object") {
          greeted = true;
          clearTimeout(helloTimer);
          resolve(relay);
        }
        return;
      }
      if (typeof message.event === "string") {
        options.onEvent?.(message.event, message.payload);
        return;
      }
      if (typeof message.id !== "number") return;
      const call = pending.get(message.id);
      if (!call) return;
      pending.delete(message.id);
      clearTimeout(call.timer);
      if (typeof message.error === "string") call.reject(new RelayError(message.error, "host"));
      else call.resolve(message.ok);
    };
  });
}

function parse(data: unknown): Record<string, unknown> | undefined {
  if (typeof data !== "string") return undefined;
  try {
    const value = JSON.parse(data) as unknown;
    return value && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : undefined;
  } catch {
    return undefined;
  }
}

/** An approval's answer, as the phone's Code controls make it (`CodeAction` `approve`). */
export interface RelayApproval {
  requestId: string;
  decision: "allow" | "allowSession" | "deny";
  message: string | null;
  answers: Record<string, string | string[]> | null;
}

/** The desktop's Send: `wb_send` with the text alone. A message to a busy agent waits for its turn (`queued`). */
export const relaySend = (relay: CloudRelay, threadId: string, text: string, queued = false) =>
  relay.call("wb_send", { threadId, text, images: [], files: [], queued });

/** An answer to the agent's request: allow, allow for the session, or deny with what to do instead. */
export const relayApprove = (relay: CloudRelay, threadId: string, approval: RelayApproval) =>
  relay.call("wb_approve", { threadId, requestId: approval.requestId, decision: approval.decision, message: approval.message, answers: approval.answers });

/** The desktop's Stop: the turn ends, and the agent keeps the conversation for the next message. */
export const relayStop = (relay: CloudRelay, threadId: string) => relay.call("wb_interrupt", { threadId });

// Wire fields from nexus-workbench/contract.ts. The reader parses event bodies it knows.
export interface RelayThreadEvent {
  threadId: string;
  seq: number;
  at: number;
  event: object;
}

export interface RelayTaskOutput {
  output: string;
  totalBytes: number;
  truncated: boolean;
}

type TaskArgs = { threadId: string; taskId: string };

export async function relayThreadEvents(relay: CloudRelay, args: { threadId: string; afterSeq: number }): Promise<RelayThreadEvent[]> {
  const result = await relay.call("wb_thread_events", args);
  if (!Array.isArray(result) || !result.every(isThreadEvent)) throw new RelayError("The host sent invalid thread events.", "host");
  return result;
}

function isThreadEvent(value: unknown): value is RelayThreadEvent {
  return !!value && typeof value === "object" &&
    "threadId" in value && typeof value.threadId === "string" &&
    "seq" in value && typeof value.seq === "number" && Number.isSafeInteger(value.seq) &&
    "at" in value && typeof value.at === "number" && Number.isFinite(value.at) &&
    "event" in value && !!value.event && typeof value.event === "object" && !Array.isArray(value.event);
}

export async function relayTaskOutput(relay: CloudRelay, args: TaskArgs): Promise<RelayTaskOutput> {
  const result = await relay.call("wb_task_output", args);
  if (result && typeof result === "object" &&
    "output" in result && typeof result.output === "string" &&
    "totalBytes" in result && typeof result.totalBytes === "number" && Number.isSafeInteger(result.totalBytes) && result.totalBytes >= 0 &&
    "truncated" in result && typeof result.truncated === "boolean") {
    return { output: result.output, totalBytes: result.totalBytes, truncated: result.truncated };
  }
  throw new RelayError("The host sent invalid task output.", "host");
}

export async function relayTaskStop(relay: CloudRelay, args: TaskArgs): Promise<null> {
  const result = await relay.call("wb_task_stop", args);
  if (result !== null) throw new RelayError("The host sent an invalid task stop response.", "host");
  return result;
}
