/**
 * One session on screen: its state in words, the rows of its transcript and the replies that stream now, held back by
 * the person's "Show replies" choice. The phone's copy of `crates/nexus-view-models/src/session.rs`; both play
 * `crates/nexus-view-models/fixtures/session/`. Change the rules there and here together.
 */

import { Reveal, type ReplyStreaming } from "./reply-reveal";
import type { SessionRow } from "./types";

/** An event as the wire carries it. Its `event.kind` names it. */
export interface StoredEvent {
  seq: number;
  event: { kind: string; [field: string]: unknown };
}

/** The text of one item that streams: an answer or a thinking block, before its final event. */
export interface Draft {
  /** The id its final event will carry. */
  id: string;
  /** The sub-agent's tool call it goes under. Absent: it goes last, in the main answer. */
  parent?: string;
  text: string;
}

/** What the view reads from the app's session store. */
export interface SessionInput {
  /** The stored events, in order. */
  events: readonly StoredEvent[];
  /** The text that streams now, each item's whole text, in the order the items started. */
  partials: readonly Draft[];
  /** How many prompts wait on a person. */
  prompts: number;
  /** The latest turn: its state, and why it failed. */
  turn?: { state: string; error?: string };
  /** Why the server ended the subscription. */
  ended?: string;
}

interface Held {
  id: string;
  parent?: string;
  text: string;
  reveal: Reveal;
}

/** Holds back the replies that stream. Times are ms on any clock that only moves forward. */
export class SessionView {
  private held: Held[] = [];
  /** The last event already read. */
  private read = 0;

  /** The store changed. */
  update(input: SessionInput, mode: ReplyStreaming, now: number): void {
    const before = this.held;
    // An item no longer listed drops out: its final event is in the store, and shows all its text.
    this.held = input.partials.map((draft) => {
      const known = before.find((held) => held.id === draft.id && held.parent === draft.parent);
      const held = known ?? { id: draft.id, parent: draft.parent, text: "", reveal: new Reveal() };
      // A change elsewhere in the session does not restart the reply's clock.
      if (known === undefined || held.text !== draft.text) held.reveal.push(mode, draft.text, now);
      held.text = draft.text;
      return held;
    });

    // Only what streamed before these events can end with them.
    const streamed = this.held.filter((held) => before.includes(held));
    if (streamed.length > 0) {
      for (const { seq, event } of input.events) {
        if (seq <= this.read) continue;
        for (const held of streamed) if (ends(event, held)) held.reveal.end(now);
      }
    }
    this.read = input.events.at(-1)?.seq ?? 0;
  }

  /** The person stopped the run: what streamed shows in full, and no wait goes on. */
  stop(now: number): void {
    for (const held of this.held) held.reveal.end(now);
  }

  /**
   * What shows of the replies at `now`, in the order they started, and when more shows with no new text (null: nothing
   * waits on a clock). An item with nothing to show yet is not here.
   */
  streaming(now: number): { drafts: Draft[]; wakeAt: number | null } {
    const drafts: Draft[] = [];
    let wakeAt: number | null = null;
    for (const { id, parent, reveal } of this.held) {
      const shown = reveal.view(now);
      if (shown.wakeAt !== null) wakeAt = Math.min(wakeAt ?? shown.wakeAt, shown.wakeAt);
      if (shown.text !== "") drafts.push(parent === undefined ? { id, text: shown.text } : { id, parent, text: shown.text });
    }
    return { drafts, wakeAt };
  }
}

const TASK_ENDS: readonly unknown[] = ["completed", "failed", "stopped"];

/** Whether an event ends an item that gets no final event: the run failed or started over, or its sub-agent is done. */
function ends(event: StoredEvent["event"], held: Held): boolean {
  if (event.kind === "error" || event.kind === "session") return true;
  return event.kind === "task" && TASK_ENDS.includes(event.status) && event.toolUseId === held.parent && held.parent !== undefined;
}

/** The session's state in words, for its header, and the reason when there is one. Undefined at rest. */
export function sessionStatus(input: SessionInput): { label: string; detail?: string } | undefined {
  if (input.ended !== undefined) return { label: "Disconnected", detail: input.ended };
  if (input.prompts > 0) return { label: "Needs you" };
  switch (input.turn?.state) {
    case "running":
      return { label: "Working" };
    case "failed":
      return input.turn.error === undefined ? { label: "Failed" } : { label: "Failed", detail: input.turn.error };
    case "interrupted":
      return { label: "Stopped" };
    default:
      return undefined;
  }
}

/** The agent's settings in force. Null is the default. Undefined: an older server does not say. */
export interface SessionSettings {
  model: string | null;
  effort?: string | null;
  mode?: string;
  /** Whether fast mode is on. Undefined: the session cannot have it, so show no switch. */
  fast?: boolean;
}

/** The settings that a session's row says, for the pickers of the composer. `configureSession` changes them. */
export function sessionSettings(row: Pick<SessionRow, "model" | "effort" | "mode" | "fast">): SessionSettings {
  const settings: SessionSettings = { model: row.model ?? null };
  // A server that says the mode also says the effort, so none is the model's default.
  if (row.effort || row.mode) settings.effort = row.effort ?? null;
  if (row.mode) settings.mode = row.mode;
  if (typeof row.fast === "boolean") settings.fast = row.fast;
  return settings;
}

/**
 * The note that stands for an event that cannot show, so the transcript has no silent hole. Undefined: the event shows.
 * `known` says whether this version reads the kind.
 */
export function eventNote(event: StoredEvent["event"], known: (kind: string) => boolean): string | undefined {
  if (event.kind === "omitted") {
    return `Nexus left out this step (${size(Number(event.bytes))}). ${String(event.reason)}`.trimEnd();
  }
  return known(event.kind) ? undefined : "This version of Nexus cannot show this step.";
}

function size(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1_048_576) return `${Math.floor(bytes / 1024)} KB`;
  return `${Math.floor(bytes / 1_048_576)} MB`;
}
