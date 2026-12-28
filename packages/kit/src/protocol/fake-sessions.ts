// The fake server's session list and message queue: what a `watchSessions` push holds, and what `changeQueuedMessage`
// does to the messages that wait.
import type { Json, JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";

/** The most rows in one `sessionsChanged` push. */
const ROWS = 100;

/** A message that waits for its turn, by the turn's id. */
export interface QueuedMessage {
  id: string;
  text: string;
  /** A person holds this one. */
  byPerson?: boolean;
  /** The turn before it was stopped or failed. */
  byEnd?: boolean;
}

/** Whether a message waits until a person lets it go. */
export const isHeld = ({ byPerson, byEnd }: QueuedMessage): boolean => !!byPerson || !!byEnd;

/** The queue once a person goes on: what a stopped or failed turn held waits no more. */
export const goOn = (queue: QueuedMessage[]): QueuedMessage[] => queue.map((queued) => ({ ...queued, byEnd: false }));

/** What a watch on the list needs: its filter, and each row it sent last, as JSON by id. */
export interface ListWatch {
  filter: JsonObject;
  sent: Map<string, string>;
}

/** Whether a list with this filter has the row. */
export function listed(row: JsonObject, { project, state, archived }: JsonObject): boolean {
  return (
    (typeof project !== "string" || row.project === project) &&
    (!Array.isArray(state) || state.length === 0 || state.includes(row.state as Json)) &&
    (typeof archived !== "boolean" || (row.archived === true) === archived)
  );
}

/** The first pushes of a list: every row, in pages. An empty list is one empty page. */
export function listPages(rows: JsonObject[]): JsonObject[] {
  const pages = Math.max(Math.ceil(rows.length / ROWS), 1);
  return Array.from({ length: pages }, (_, page) => ({
    reset: page === 0,
    more: page + 1 < pages,
    rows: rows.slice(page * ROWS, (page + 1) * ROWS),
    removed: [],
  }));
}

/** What changed since the last push, which this remembers as sent. Undefined: nothing. */
export function listChange(watch: ListWatch, now: JsonObject[]): JsonObject | undefined {
  const rows = now.filter((row) => watch.sent.get(String(row.id)) !== JSON.stringify(row));
  const ids = new Set(now.map((row) => String(row.id)));
  const removed = [...watch.sent.keys()].filter((id) => !ids.has(id));
  if (rows.length === 0 && removed.length === 0) return undefined;
  watch.sent = new Map(now.map((row) => [String(row.id), JSON.stringify(row)]));
  return { reset: false, more: false, rows, removed };
}

/** The queue after `change`, and the state of the message's turn when the change ends it. */
export function changeQueue(
  queue: QueuedMessage[],
  id: string,
  change: JsonObject,
): { queue: QueuedMessage[]; turn?: "interrupted" } {
  const message = queue.find((queued) => queued.id === id);
  if (!message) throw new Refusal("invalid_request", "This message does not wait in the queue any more.", "message");
  const others = queue.filter((queued) => queued !== message);
  switch (change.kind) {
    case "edit":
      return { queue: queue.map((queued) => (queued === message ? { ...message, text: String(change.text) } : queued)) };
    case "move": {
      const position = Number(change.position);
      if (position < 1) throw new Refusal("invalid_request", "A place in the queue starts at 1.", "change");
      return { queue: [...others.slice(0, position - 1), message, ...others.slice(position - 1)] };
    }
    case "hold":
      return { queue: queue.map((queued) => (queued === message ? { ...message, byPerson: change.held === true } : queued)) };
    case "sendNow":
      // What a stopped or failed turn held goes on after it.
      return {
        queue: [
          { ...message, byPerson: false, byEnd: false },
          ...goOn(others),
        ],
      };
    case "cancel":
      return { queue: others, turn: "interrupted" };
    default:
      throw new Refusal("invalid_request", "This is not a change to a queued message.", "change");
  }
}
