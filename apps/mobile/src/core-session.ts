import { type CloudHistoryEvent, CoreError, newIdempotencyKey } from "@nexus/kit";
import { CallError, Client, type Runtime, type Transport, type Watch } from "@nexus/kit/protocol/client";
import { SessionStore } from "@nexus/kit/protocol/session-store";
import { DEFAULT_REPLY_STREAMING, Reveal } from "@nexus/kit/protocol/reply-reveal";
import type { Decision, QueueChange, QueuedMessage, StoredEvent } from "@nexus/kit/protocol/types";

/** Tries that end before the server's first hello, before the screen reads the session the older way. */
export const TRIES = 3;

/** One streamed answer, as much of it as shows now. */
export interface StreamingText {
  id: string;
  text: string;
  parent?: string;
}

export interface CoreSessionEvents {
  /** New stored events, in order. `fresh`: the server's copy started again, so they replace the ones held. */
  events(events: CloudHistoryEvent[], fresh: boolean): void;
  /** The text that streams changed. */
  text(streaming: readonly StreamingText[]): void;
  /** The messages that wait for their turn changed. */
  waiting(messages: readonly QueuedMessage[]): void;
  /** It carries the session's events now, or it stopped doing so. */
  live(live: boolean): void;
  /** This Gateway does not serve the session this way. Nothing comes after it. */
  refused(): void;
}

/** What the screen can do to the session over this connection. `false`: this Gateway cannot do it here; use the older way. */
export interface SessionCommands {
  send(text: string, idempotencyKey: string): Promise<boolean>;
  answer(requestId: string, decision: Decision, message: string | null): Promise<boolean>;
  interrupt(): Promise<boolean>;
  /** Changes a message that waits, by the id of its turn. */
  changeWaiting(turn: string, change: QueueChange): Promise<boolean>;
}

/**
 * One cloud session over the core protocol (docs/protocol): its new events and its streaming text come as Gateway has
 * them, and Send, an answer and Stop go the same way. It starts after the events the screen already read, and reconnects
 * by itself. No React Native, so vitest runs it.
 */
export class CoreSession implements SessionCommands {
  private readonly protocol: Client;
  private readonly watch: Watch;
  private readonly stopStatus: () => void;
  private store: SessionStore;
  /** How many of the store's events the screen has. */
  private given = 0;
  private fresh = false;
  private isLive = false;
  private up = false;
  private wasUp = false;
  private tries = 0;
  private closed = false;
  private readonly reveals = new Map<string, Reveal>();
  private shown: readonly StreamingText[] = [];
  private queue: readonly QueuedMessage[] = [];
  private wake: ReturnType<typeof setTimeout> | undefined;

  constructor(
    private readonly session: string,
    after: number,
    connection: { transport: Transport; token: string; version: string; runtime?: Runtime },
    private readonly on: CoreSessionEvents,
  ) {
    this.store = new SessionStore(session, after);
    this.protocol = new Client(
      { client: { name: "nexus-mobile", version: connection.version }, tokens: connection.token }, connection.transport, connection.runtime,
    );
    this.watch = this.protocol.watchSession(session, after, (item) => {
      if (this.closed) return;
      if (item.kind === "ended") return this.refuse();
      if (item.kind === "restarted") { this.given = 0; this.fresh = true; }
      if (this.store.take(item)) this.changed();
    });
    this.stopStatus = this.protocol.statusChanges((status) => {
      if (this.closed) return;
      this.up = status.kind === "up";
      this.wasUp ||= this.up;
      if (status.kind === "stopped" || (status.kind === "waiting" && !this.wasUp && ++this.tries >= TRIES)) return this.refuse();
      if (status.kind !== "connecting") this.tell();
    });
  }

  send(text: string, idempotencyKey: string): Promise<boolean> {
    return this.did(this.protocol.call("sendSessionMessage", { session: this.session, text, idempotencyKey }));
  }

  async answer(requestId: string, decision: Decision, message: string | null): Promise<boolean> {
    // The agent has no rule for this answer over this connection.
    const prompt = this.store.prompts.find((one) => one.requestId === requestId);
    if (prompt && !prompt.options.some((option) => option.decision === decision)) return false;
    return this.did(this.protocol.call("answerSessionPrompt", { session: this.session, requestId, decision, message, idempotencyKey: newIdempotencyKey() }));
  }

  interrupt(): Promise<boolean> {
    return this.did(this.protocol.call("interruptSession", { session: this.session, idempotencyKey: newIdempotencyKey() }));
  }

  changeWaiting(turn: string, change: QueueChange): Promise<boolean> {
    return this.did(this.protocol.call("changeQueuedMessage", { session: this.session, message: turn, change, idempotencyKey: newIdempotencyKey() }));
  }

  close(): void {
    if (this.closed) return;
    this.closed = true;
    clearTimeout(this.wake);
    this.stopStatus();
    this.watch.end();
    this.protocol.close();
  }

  private async did(call: Promise<unknown>): Promise<boolean> {
    try {
      await call;
      return true;
    } catch (error) {
      if (error instanceof CallError && error.code && ELSEWHERE.has(error.code)) return false;
      throw shownAs(error);
    }
  }

  private refuse(): void {
    this.close();
    this.on.refused();
  }

  private changed(): void {
    const { events } = this.store;
    if (this.fresh || events.length > this.given) {
      const fresh = this.fresh;
      const next = events.slice(this.given).map(historyEvent);
      this.given = events.length;
      this.fresh = false;
      this.on.events(next, fresh);
    }
    const queue = this.store.queue ?? [];
    if (JSON.stringify(queue) !== JSON.stringify(this.queue)) this.on.waiting(this.queue = queue);
    this.reveal();
    this.tell();
  }

  private tell(): void {
    const live = this.up && this.store.phase.kind === "live";
    if (live === this.isLive) return;
    this.isLive = live;
    this.on.live(live);
  }

  /** Shows the streaming text a paragraph at a time, as the desktop app does unless the person picked another way. */
  private reveal(): void {
    clearTimeout(this.wake);
    const now = Date.now();
    const { partials } = this.store;
    for (const id of this.reveals.keys()) if (!partials.some((partial) => partial.id === id)) this.reveals.delete(id);
    let next = Infinity;
    const shown = partials.flatMap(({ id, text, parent }): StreamingText[] => {
      const reveal = this.reveals.get(id) ?? new Reveal();
      this.reveals.set(id, reveal);
      reveal.push(DEFAULT_REPLY_STREAMING, text, now);
      const view = reveal.view(now);
      if (view.wakeAt !== null) next = Math.min(next, view.wakeAt);
      return view.text ? [{ id, text: view.text, parent }] : [];
    });
    if (next < Infinity) this.wake = setTimeout(() => this.reveal(), Math.max(next - now, 0));
    if (shown.length === this.shown.length && shown.every(({ id, text }, index) => id === this.shown[index]!.id && text === this.shown[index]!.text)) return;
    this.shown = shown;
    this.on.text(shown);
  }
}

/** Refusals the older way can still answer: this Gateway or this machine does not take the call here. */
const ELSEWHERE = new Set(["unknown_call", "host_offline", "session_local"]);

const STATUS: Record<string, number> = {
  invalid_request_error: 400, authentication_error: 401, permission_error: 403, not_found: 404, rate_limit_error: 429, billing_error: 402, server_error: 503,
};

/** A failed call in the shape the screens already read: a server's words, or that nothing answered. */
export function shownAs(error: unknown): unknown {
  if (!(error instanceof CallError)) return error;
  if (error.error) {
    // Git's own words say more than the server's.
    const output = error.error.nexus?.output;
    const words = typeof output === "string" && output ? output : error.error.message;
    return new CoreError(STATUS[error.error.type] ?? 400, words, error.error.code);
  }
  return error.kind === "tooLarge" ? new Error("This message is too long to send.") : new Error("Nexus did not answer. Check your connection and try again.");
}

/** A stored event as the cloud history gives it, which is what the timeline reads. */
function historyEvent({ seq, at, event }: StoredEvent): CloudHistoryEvent {
  const held = { seq, at: Date.parse(at) };
  return event.kind === "omitted"
    ? { ...held, body: null, ...(typeof event.bytes === "number" ? { omittedBytes: event.bytes } : {}) }
    : { ...held, body: JSON.stringify(event) };
}

/** Opens a session over the core protocol, or undefined for a Gateway address it cannot use. */
export type OpenCoreSession = (session: string, after: number, on: CoreSessionEvents) => CoreSession | undefined;
