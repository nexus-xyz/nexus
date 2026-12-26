// What an agent asks the person for beside its prompts, as the Rust fake has it (crates/nexus-protocol-fake/src/requests.rs).
// A scenario makes the agent ask for anything (`emit` with `request`), or run one of two app actions (`emit` with
// `runs`): `session.archive`, which can be undone, and `session.delete`, which asks first.
import type { Json, JsonObject } from "./conformance";
import { Refusal } from "./fake-refusal";

/** How long an undo stays. */
const KEEP_MS = 30 * 60_000;

/** The requests that wait and the changes that can be undone, of one session. */
export class FakeAsks {
  /** `deletes`: the session that a yes deletes. */
  private asked: { request: JsonObject; deletes?: string }[] = [];
  private undoable: { action: JsonObject; archived: string[]; deadline: number }[] = [];

  /** Both lists, as `sessionLive` and `sessionRequests` say them. */
  get now(): { requests: Json[]; actions: Json[] } {
    return { requests: this.asked.map(({ request }) => request), actions: this.undoable.map(({ action }) => action) };
  }

  asks(request: JsonObject, deletes?: string): void {
    this.asked.push(deletes === undefined ? { request } : { request, deletes });
  }

  /** Whether the agent's proposal of a custom agent with this id waits. */
  proposes(id: string): boolean {
    return this.asked.some(({ request }) => request.id === id && request.kind === "customAgent");
  }

  proposalEnds(id: string): void {
    this.asked = this.asked.filter(({ request }) => request.id !== id || request.kind !== "customAgent");
  }

  /** The agent archived these sessions. Answers what it did, in words. */
  archived(run: string, ids: string[], clock: number, time: (clock: number) => string): string {
    const text = `archived ${ids.length} session${ids.length === 1 ? "" : "s"}`;
    const deadline = clock + KEEP_MS;
    const action = { run, action: "session.archive", text, at: time(clock), until: time(deadline) };
    this.undoable.push({ action, archived: ids, deadline });
    return text;
  }

  /** The person's answer. Answers the session that it deletes. */
  answer({ request, answer }: JsonObject): string | undefined {
    const { kind } = answer as JsonObject;
    const takes = kind === "approve" || kind === "decline" ? "runAction" : "startSession";
    const found = this.asked.find((asked) => asked.request.id === request && asked.request.kind === takes);
    if (!found) throw new Refusal("prompt_not_open", `Request ${String(request)} is not open.`, "request");
    this.asked = this.asked.filter((asked) => asked !== found);
    return kind === "approve" ? found.deletes : undefined;
  }

  /** Takes a change back, once. Answers the sessions that it archived. */
  undo(run: Json | undefined, clock: number): string[] {
    this.undoable = this.undoable.filter(({ deadline }) => deadline > clock);
    const found = this.undoable.find(({ action }) => action.run === run);
    if (!found) throw new Refusal("invalid_request", "This change can't be undone any more.");
    this.undoable = this.undoable.filter((kept) => kept !== found);
    return found.archived;
  }
}
