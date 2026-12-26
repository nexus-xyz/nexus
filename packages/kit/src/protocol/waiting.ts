/**
 * Resume: what lets the messages go that wait for the person. The phone's copy of
 * `crates/nexus-view-models/src/waiting.rs`; both play `crates/nexus-view-models/fixtures/waiting.json`. Change the
 * rule there and here together.
 */
import type { HeldBy } from "./types";

/** What Resume reads of a message that waits. `heldBy` is there from a server with the `queueHeldBy` feature. */
export interface Waits {
  held: boolean;
  heldBy?: HeldBy | null;
}

/**
 * Whether Resume lets a message that waits go. It leaves the one that a person holds, and one with a holder that this
 * version does not know: a person can still send it now. An older server does not say who holds it, and all go.
 */
export const goesWithResume = ({ held, heldBy }: Waits): boolean => held && (heldBy == null || heldBy === "engine");

/**
 * The place in `waiting` of the message that Resume sends with `sendNow`; the others that go with it follow it.
 * `waiting`: the messages that wait, the next one first, or for each one whether it is held. Undefined: Resume does not
 * show.
 */
export function resume(waiting: readonly (Waits | boolean)[], working: boolean, limited: boolean): number | undefined {
  if (working || limited) return undefined;
  const first = waiting.findIndex((message) => (typeof message === "boolean" ? message : goesWithResume(message)));
  return first < 0 ? undefined : first;
}
