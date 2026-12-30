/**
 * The second client of the independence test (docs/protocol, Testing). Another app started the session and left while
 * the agent worked. This one knows only the session's id. It recovers the text, answers the open prompts, waits for the
 * end of the turn and reads its whole result.
 *
 * It uses nothing but the protocol, so the same code runs against the engine and against Gateway.
 * scripts/second-client.ts runs it as a program.
 */
import { Client } from "./client";
import { SessionStore } from "./session-store";
import type { ErrorObject, Seq, Turn } from "./types";

/** What it does, step by step, for the test that plays the agent. */
export type Said =
  /** The text that streams now: each item's whole text so far, by id. */
  | { kind: "text"; partials: Record<string, string> }
  | { kind: "answered"; requestId: string; summary: string };

/** What it learned. */
export interface Outcome {
  /** The turn, with the whole text in its result. */
  turn: Turn;
  /** The `seq` of each stored event, from 1. */
  seqs: Seq[];
  /** The last answer that the events hold. */
  text?: string;
  /** The session's prompts that are still open. */
  prompts: number;
}

const MINUTE_MS = 60_000;

/** Follows `session` to the end of its last turn. It allows each prompt that opens. */
export async function takeOver(client: Client, session: string, say: (said: Said) => void = () => {}): Promise<Outcome> {
  const store = new SessionStore(session);
  const answers = new Map<string, Promise<unknown>>();
  let shown = "{}";
  const id = await new Promise<string>((resolve, reject) => {
    const refused = (error?: ErrorObject) =>
      reject(new Error(error ? `${error.code}: ${error.message}` : "The connection stopped."));
    client.statusChanges((status) => {
      if (status.kind === "stopped") refused(status.error);
    });
    client.watchSession(session, store.after, (item) => {
      store.take(item);
      if (store.phase.kind === "ended") return refused(store.phase.error);
      if (store.phase.kind !== "live") return;
      const partials = Object.fromEntries(store.partials.map((partial) => [partial.id, partial.text]));
      if (JSON.stringify(partials) !== shown) {
        shown = JSON.stringify(partials);
        say({ kind: "text", partials });
      }
      for (const { requestId, summary } of store.prompts) {
        if (answers.has(requestId)) continue;
        const answer = client
          .call("answerSessionPrompt", { session, requestId, decision: "allow", idempotencyKey: Client.newKey() })
          .then(() => say({ kind: "answered", requestId, summary }));
        answers.set(requestId, answer);
        answer.catch(reject);
      }
      const last = store.turns.at(-1);
      if (last && last.state !== "running" && !store.currentTurn) resolve(last.id);
    });
  });
  await Promise.all(answers.values());
  const text = store.events.map(({ event }) => event).findLast(({ kind, parent }) => kind === "text" && !parent)?.text;
  return {
    turn: await wholeTurn(client, session, id),
    seqs: store.events.map(({ seq }) => seq),
    text: typeof text === "string" ? text : undefined,
    prompts: store.prompts.length,
  };
}

/** A turn that ended, with every page of its text. */
export async function wholeTurn(client: Client, session: string, turn: string): Promise<Turn> {
  // The server can store the end of the turn a moment after it pushed the event.
  const waitMs = Math.min(client.hello()?.limits.turnWaitMs ?? MINUTE_MS, MINUTE_MS);
  const whole = await client.call("getTurn", { session, turn, waitMs });
  let text = whole.result?.text;
  let offset = whole.result?.nextOffset;
  while (typeof offset === "number") {
    const { result } = await client.call("getTurn", { session, turn, offset });
    text = (text ?? "") + (result?.text ?? "");
    offset = result?.nextOffset;
  }
  return whole.result ? { ...whole, result: { ...whole.result, text, nextOffset: null } } : whole;
}
