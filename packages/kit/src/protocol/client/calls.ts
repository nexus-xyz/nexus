// Calls that wait for an answer. They outlive a connection: what is safe to send again goes out on the next one, in the
// order the app made it.
import type { ErrorObject } from "../types";
import { CallError } from "./errors";
import type { Fields } from "./frames";

export type Answer = { ok: Fields } | { error: CallError };

/** The open connection, for sending. */
export interface Line {
  send(text: string): void;
  /** A call goes out, not a `ping`. `first`: no other one waits for its answer. */
  asked(length: number, first: boolean): void;
  frameBytes: number;
}

export interface Ask {
  deadline: number;
  reply(answer: Answer): void;
  /** The app's own call: it waits for the next connection when it was not sent, or when sending twice does no harm. */
  keep?: "unsent" | "always";
  /** The client's own `ping`: nobody waits for it. */
  ping?: boolean;
  /** Takes a good answer that comes after the deadline. */
  late?(ok: Fields): void;
}

interface Pending extends Ask {
  frame: string;
  sent: boolean;
}

/** `text` in UTF-8. */
const bytes = (text: string) => new TextEncoder().encode(text).length;

export class Calls {
  #nextId = 1;
  /** By id, so what waits goes out in the order it was asked. */
  #pending = new Map<number, Pending>();
  /** What to do with answers that come too late, on this connection. */
  #late = new Map<number, (ok: Fields) => void>();
  #line?: Line;

  ask(call: string, args: Fields, ask: Ask): void {
    const id = this.#nextId++;
    const pending: Pending = { ...ask, frame: JSON.stringify({ id, call, args }), sent: false };
    this.#pending.set(id, pending);
    this.#send(id, pending);
  }

  /** The server took the hello: send what waits. */
  up(line: Line): void {
    this.#line = line;
    for (const [id, pending] of [...this.#pending]) this.#send(id, pending);
  }

  /**
   * The connection is gone. `tooLarge`: the server closed with 1009, so repeating what was sent would close the next
   * one too.
   */
  down(tooLarge: boolean): void {
    this.#line = undefined;
    this.#late.clear();
    const lost: Pending[] = [];
    for (const [id, pending] of this.#pending) {
      const again = pending.sent ? pending.keep === "always" && !tooLarge : pending.keep !== undefined;
      pending.sent = false;
      if (again) continue;
      this.#pending.delete(id);
      lost.push(pending);
    }
    const error = new CallError("lost", "The connection dropped before the answer.");
    for (const pending of lost) pending.reply({ error });
  }

  /** Nothing will send what waits. */
  fail(): void {
    const all = [...this.#pending.values()];
    this.#pending.clear();
    for (const pending of all) pending.reply({ error: new CallError("notConnected", "Not connected.") });
  }

  answered(id: number, answer: { ok: Fields } | { refused: ErrorObject } | { unreadable: true }): void {
    const pending = this.#pending.get(id);
    if (!pending) {
      const late = this.#late.get(id);
      this.#late.delete(id);
      if ("ok" in answer) late?.(answer.ok);
      return;
    }
    this.#pending.delete(id);
    if ("ok" in answer) pending.reply(answer);
    else if ("refused" in answer) {
      pending.reply({ error: new CallError("refused", answer.refused.message, answer.refused) });
    } else pending.reply({ error: new CallError("unreadable", "The answer could not be read.") });
  }

  /** Whether a call went out and has no answer yet. A `ping` does not count. */
  get waiting(): boolean {
    for (const { sent, ping } of this.#pending.values()) if (sent && !ping) return true;
    return false;
  }

  timeOut(now: number): void {
    const due = [...this.#pending].filter(([, pending]) => pending.deadline <= now);
    for (const [id, pending] of due) {
      this.#pending.delete(id);
      if (pending.sent && pending.late) this.#late.set(id, pending.late);
      pending.reply({ error: new CallError("timedOut", "No answer in time.") });
    }
  }

  deadline(): number {
    let first = Infinity;
    for (const { deadline } of this.#pending.values()) first = Math.min(first, deadline);
    return first;
  }

  #send(id: number, pending: Pending): void {
    const line = this.#line;
    if (!line || pending.sent) return;
    // One UTF-16 unit is at most three bytes, so a short frame needs no count.
    if (pending.frame.length * 3 > line.frameBytes && bytes(pending.frame) > line.frameBytes) {
      this.#pending.delete(id);
      const message = `Too large to send: ${bytes(pending.frame)} bytes, and the limit is ${line.frameBytes}.`;
      pending.reply({ error: new CallError("tooLarge", message) });
      return;
    }
    if (!pending.ping) line.asked(pending.frame.length, !this.waiting);
    pending.sent = true;
    line.send(pending.frame);
  }
}
