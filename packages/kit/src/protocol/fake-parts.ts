// The fake server's parts of a session's history: `last`, `before` and `countTurns`. The rule is `start` in
// crates/nexus-protocol/src/parts.rs, which real servers use.
import type { Json, JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";

/** The most events in a part. */
const EVENTS = 500;

/** The most bytes of the part a watch starts with, and of one answer. */
const WATCH_BYTES = 1 << 20;
const PAGE_BYTES = 512 << 10;

const kindOf = (stored: JsonObject) => (stored.event as JsonObject).kind;

/** Where the part starts that ends with the last of `events`: with a turn, or inside one that is too large. */
function partOf(events: readonly JsonObject[], turns: number, most: number, bytes: number): JsonObject {
  let [size, seen, earliest] = [0, 0, 1];
  let whole: number | undefined;
  let open: number | undefined;
  for (let seq = events.length; seq > 0; seq--) {
    const stored = events[seq - 1] as JsonObject;
    const kind = kindOf(stored);
    size += JSON.stringify(stored.event).length;
    const taken = events.length - seq;
    if (taken === most || (taken > 0 && size > bytes)) {
      const first = whole ?? open;
      return first === undefined ? { first: earliest, cut: true } : { first };
    }
    if ((kind === "turnStart" || kind === "turnEnd") && open !== undefined) {
      whole = open;
      open = undefined;
      if (++seen === Math.max(turns, 1)) return { first: whole };
    }
    if (kind === "turnStart" || (kind === "user" && open !== undefined)) open = seq;
    earliest = seq;
  }
  return { first: earliest };
}

/** `listSessionEvents` with `before` or `last`. Undefined: the call asks for neither. */
export function listPart(events: readonly JsonObject[], args: JsonObject): JsonObject | undefined {
  const { after = 0, before, last, limit, countTurns } = args;
  if (typeof before !== "number" && typeof last !== "number") {
    if (countTurns) throw new Refusal("invalid_request", "countTurns goes with before or last.", "countTurns");
    return undefined;
  }
  if (Number(after) > 0) throw new Refusal("invalid_request", "after does not go with before or last.", "after");
  const head = events.length;
  const end = typeof before === "number" ? Math.max(before - 1, 0) : head;
  if (end > head) throw new Refusal("seq_ahead", `before is past the last seq, ${head}.`, "before");
  const most = typeof limit === "number" ? Math.min(Math.max(limit, 1), EVENTS) : EVENTS;
  const part = partOf(events.slice(0, end), typeof last === "number" ? last : 10, most, PAGE_BYTES);
  const from = Number(part.first) - 1;
  if (countTurns) part.turnsBefore = events.slice(0, from).filter((stored) => kindOf(stored) === "turnStart").length;
  return { events: events.slice(from, end) as Json[], head, part };
}

/** Where a watch with `last` starts. Undefined: after `after`, as ever. */
export const watchPart = (events: readonly JsonObject[], { after = 0, last }: JsonObject): JsonObject | undefined =>
  typeof last === "number" && Number(after) === 0 ? partOf(events, last, EVENTS, WATCH_BYTES) : undefined;
