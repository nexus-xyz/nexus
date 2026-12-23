/**
 * Resume: what lets the messages go that wait for the person. The phone's copy of
 * `crates/nexus-view-models/src/waiting.rs`; both play `crates/nexus-view-models/fixtures/waiting.json`. Change the
 * rule there and here together.
 */

/**
 * The place in `held` of the message that Resume sends with `sendNow`; the others follow it. `held` says of each
 * message that waits, the next one first, whether it is held. Undefined: Resume does not show.
 */
export function resume(held: readonly boolean[], working: boolean, limited: boolean): number | undefined {
  if (working || limited) return undefined;
  const first = held.indexOf(true);
  return first < 0 ? undefined : first;
}
