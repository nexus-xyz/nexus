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

  start(id: string, { seq, at }: StoredEvent): void {
    this.spans = [...this.spans, { id, state: "running", first: seq, startedAt: at }];
    // `sessionLive` can name the turn before its event arrives, with more in it.
    if (this.current?.id !== id) this.current = { id, state: "running", startedAt: at };
  }

  end(id: string, { status, costUsd, error }: EventBody, { seq, at }: StoredEvent): void {
    if (this.current?.id === id) this.current = undefined;
    const span = this.spans.findLast((one) => one.id === id);
    if (!span) return;
    const said = typeof status === "string" ? status : "";
    const ended: TurnSpan = {
      ...span,
      state: ENDED_AS.get(said) ?? said,
      last: seq,
      endedAt: at,
      costUsd: typeof costUsd === "number" ? costUsd : undefined,
      error: typeof error === "string" ? error : undefined,
    };
    this.spans = this.spans.map((one) => (one === span ? ended : one));
  }
}
