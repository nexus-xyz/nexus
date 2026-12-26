// Test doubles for the client: a clock the test moves, and each transport with the test as its server.
import type { JsonObject } from "../conformance";
import { messagePortTransport, type Runtime, type Transport, webSocketTransport } from "../client";

/** The server's side of one connection. */
export class Side {
  /** The client's frames that the test did not take yet. */
  readonly frames: JsonObject[] = [];
  /** The client closed the connection. */
  closed = false;

  constructor(
    private readonly out: { text(text: string): void; end(code?: number): void },
  ) {}

  send(frame: JsonObject): void {
    this.out.text(JSON.stringify(frame));
  }

  /** Text that need not be a frame. */
  sendText(text: string): void {
    this.out.text(text);
  }

  /** Ends the connection. No code: it dropped. */
  end(code?: number): void {
    this.out.end(code);
  }
}

export interface Wire {
  transport: Transport;
  /** Every connection the client opened, oldest first. */
  sides: Side[];
  /** Waits until everything sent has arrived and the client did all it can. It waits for no time to pass. */
  settle(): Promise<void>;
}

const turn = () => new Promise<void>((resolve) => setImmediate(resolve));

/** The browser's WebSocket, as far as the client uses it: events come later, and none after `close`. */
export function webSocketWire(): Wire {
  const sides: Side[] = [];
  class FakeWebSocket {
    onopen: (() => void) | null = null;
    onmessage: ((event: { data: unknown }) => void) | null = null;
    onclose: ((event: { code: number }) => void) | null = null;
    #open = false;
    readonly #side = new Side({
      text: (data) => queueMicrotask(() => this.onmessage?.({ data })),
      end: (code) => queueMicrotask(() => this.onclose?.({ code: code ?? 1006 })),
    });

    constructor(readonly url: string) {
      sides.push(this.#side);
      queueMicrotask(() => {
        this.#open = true;
        this.onopen?.();
      });
    }

    send(text: string): void {
      if (!this.#open) throw new Error("InvalidStateError: still connecting");
      this.#side.frames.push(JSON.parse(text));
    }

    close(code: number): void {
      if (code !== 1000) throw new Error(`the client closes with 1000, not ${code}`);
      this.#side.closed = true;
    }
  }
  const transport = webSocketTransport("wss://gateway.example/v1/core", FakeWebSocket as unknown as typeof WebSocket);
  return { transport, sides, settle: turn };
}

/** Real `MessagePort`s, with the test in place of the process that holds the connection. */
export function messagePortWire(): Wire {
  const sides: Side[] = [];
  let inFlight = 0;
  const connect = () => {
    const { port1, port2 } = new MessageChannel();
    let mine = 0;
    let over = false;
    const count = (by: number) => {
      if (over) return;
      mine += by;
      inFlight += by;
    };
    const post = (port: MessagePort, message: unknown) => {
      count(1);
      port.postMessage(message);
    };
    const side = new Side({ text: (text) => post(port2, text), end: (code) => post(port2, { closed: code ?? null }) });
    port1.addEventListener("message", () => count(-1));
    port2.onmessage = ({ data }) => {
      count(-1);
      if (typeof data === "string") side.frames.push(JSON.parse(data));
      else if (data.closed !== 1000) throw new Error(`the client closes with 1000, not ${data.closed}`);
    };
    port2.addEventListener("close", () => {
      side.closed = true;
      // What was still on its way to a closed port never arrives.
      count(-mine);
      over = true;
    });
    sides.push(side);
    const send = port1.postMessage.bind(port1);
    port1.postMessage = (message: unknown) => {
      count(1);
      send(message);
    };
    return port1;
  };
  const settle = async () => {
    do await turn();
    while (inFlight > 0);
    // A closed port says so a turn later.
    await turn();
  };
  return { transport: messagePortTransport(connect), sides, settle };
}

export const WIRES: [string, () => Wire][] = [["WebSocket", webSocketWire], ["MessagePort", messagePortWire]];

/** A clock that only the test moves. */
export class FakeClock implements Runtime {
  /** What `jitter` answers. Every random wait is the longest it may be, so a test knows when the client comes back. */
  random = 1;
  #now = 0;
  #timers = new Set<{ at: number; run(): void }>();

  now(): number {
    return this.#now;
  }

  sleep(ms: number, run: () => void): () => void {
    const timer = { at: this.#now + ms, run };
    this.#timers.add(timer);
    return () => this.#timers.delete(timer);
  }

  jitter(): number {
    return this.random;
  }

  /** The timers that still wait. */
  get waiting(): number {
    return this.#timers.size;
  }

  /** The computer sleeps for `ms`: the timers that ended meanwhile fire only now. */
  async sleepThrough(ms: number, settle: () => Promise<void>): Promise<void> {
    this.#now += ms;
    await this.advance(0, settle);
  }

  /** Moves on by `ms`, and lets the client finish after each timer. */
  async advance(ms: number, settle: () => Promise<void>): Promise<void> {
    const end = this.#now + ms;
    for (;;) {
      const next = [...this.#timers].sort((a, b) => a.at - b.at)[0];
      if (!next || next.at > end) break;
      this.#timers.delete(next);
      this.#now = Math.max(this.#now, next.at);
      next.run();
      await settle();
    }
    this.#now = end;
  }
}
