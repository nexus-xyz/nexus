// The turns a session's events tell of, and the one that runs now.
import type { EventBody, Seq, StoredEvent, Time, Turn, TurnState } from "../types";

/** One turn, from its `turnStart` event to its `turnEnd`. */
export interface TurnSpan {
  readonly id: string;
  readonly state: TurnState;
  /** The `turnStart` event. */
  readonly first: Seq;
  /** The `turnEnd` event, once the turn ended. */
  readonly last?: Seq;
  readonly startedAt: Time;
  readonly endedAt?: Time;
  readonly costUsd?: number;
  /** Why a failed turn failed, in words for a person. */
  readonly error?: string;
}

/** The state a `turnEnd` event's `status` says. A status this app does not know is an end all the same. */
const ENDED_AS = new Map<string, TurnState>([["completed", "done"], ["interrupted", "interrupted"], ["error", "failed"]]);

export class Turns {
  spans: readonly TurnSpan[] = [];
  /** `sessionLive` names the turn that runs now, or none. */
  current?: Turn;

  /** Works the turns out again from all of `events`. The one that runs now stays. */
  readAgain(events: readonly StoredEvent[]): void {
    const spans: TurnSpan[] = [];
    for (const stored of events) {
      const { kind, turnId } = stored.event;
      if (typeof turnId !== "string") continue;
      if (kind === "turnStart") spans.push(started(turnId, stored));
      if (kind !== "turnEnd") continue;
      const at = spans.findLastIndex(({ id }) => id === turnId);
      if (spans[at]) spans[at] = ended(spans[at], stored.event, stored);
    }
    this.spans = spans;
  }

  start(id: string, stored: StoredEvent): void {
    this.spans = [...this.spans, started(id, stored)];
    // `sessionLive` can name the turn before its event arrives, with more in it.
    if (this.current?.id !== id) this.current = { id, state: "running", startedAt: stored.at };
  }

  end(id: string, event: EventBody, stored: StoredEvent): void {
    if (this.current?.id === id) this.current = undefined;
    const span = this.spans.findLast((one) => one.id === id);
    if (span) this.spans = this.spans.map((one) => (one === span ? ended(span, event, stored) : one));
  }
}

const started = (id: string, { seq, at }: StoredEvent): TurnSpan => ({ id, state: "running", first: seq, startedAt: at });

function ended(span: TurnSpan, { status, costUsd, error }: EventBody, { seq, at }: StoredEvent): TurnSpan {
  const said = typeof status === "string" ? status : "";
  return {
    ...span,
    state: ENDED_AS.get(said) ?? said,
    last: seq,
    endedAt: at,
    costUsd: typeof costUsd === "number" ? costUsd : undefined,
    error: typeof error === "string" ? error : undefined,
  };
}
