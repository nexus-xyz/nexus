// The lists that `watchSessions` and `watchAccount` keep: rows to add or replace, and ids to remove.
import type { AccountChanged, Org, Project, SessionRow, SessionsChanged } from "../types";

/** Rows from the same server have their fields in the same order. A wrong "different" only draws once more. */
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

class Rows<Row extends { id: string }> {
  shown: readonly Row[] = [];
  loaded = false;
  /** The new list while its pages arrive. It replaces `shown` with the last page, so a view never sees half a list. */
  #next?: Row[];

  watchAgain(): void {
    this.#next = undefined;
  }

  /** Answers whether `shown` changed. */
  apply({ reset, more }: { reset?: boolean; more?: boolean }, rows: readonly Row[] = [], removed: readonly string[] = []): boolean {
    if (reset) this.#next ??= [];
    const next = change(this.#next ?? this.shown, rows, removed);
    if (!this.#next) {
      const changed = !same(next, this.shown);
      if (changed) this.shown = next;
      return changed;
    }
    this.#next = more ? next : undefined;
    if (more) return false;
    const changed = !this.loaded || !same(next, this.shown);
    this.loaded = true;
    this.shown = next;
    return changed;
  }
}

function change<Row extends { id: string }>(list: readonly Row[], rows: readonly Row[], removed: readonly string[]): Row[] {
  const byId = new Map(list.map((row) => [row.id, row]));
  for (const id of removed) byId.delete(id);
  // A replaced row keeps its place, and a new one goes last.
  for (const row of rows) byId.set(row.id, row);
  return [...byId.values()];
}

/**
 * The session rows a `watchSessions` subscription tells of, in the server's order. A new row goes last: an app sorts
 * them as it likes.
 */
export class SessionList {
  readonly #rows = new Rows<SessionRow>();

  get rows(): readonly SessionRow[] {
    return this.#rows.shown;
  }

  /** Whether the whole list arrived at least once. Before that, an empty list does not mean "no sessions". */
  get loaded(): boolean {
    return this.#rows.loaded;
  }

  /** The app watches the list again. The old rows stay until the whole new list is here. */
  watchAgain(): void {
    this.#rows.watchAgain();
  }

  /** Applies one push. Answers whether the shown rows changed. */
  apply(push: SessionsChanged): boolean {
    return this.#rows.apply(push, push.rows, push.removed);
  }
}

/** The organizations and projects a `watchAccount` subscription tells of. */
export class AccountList {
  readonly #orgs = new Rows<Org>();
  readonly #projects = new Rows<Project>();

  get orgs(): readonly Org[] {
    return this.#orgs.shown;
  }

  get projects(): readonly Project[] {
    return this.#projects.shown;
  }

  /** Whether the whole list arrived at least once. */
  get loaded(): boolean {
    return this.#orgs.loaded;
  }

  /** The app watches the account again. What is shown stays until the whole new list is here. */
  watchAgain(): void {
    this.#orgs.watchAgain();
    this.#projects.watchAgain();
  }

  /** Applies one push. Answers whether what is shown changed. */
  apply(push: AccountChanged): boolean {
    const orgs = this.#orgs.apply(push, push.orgs, push.removedOrgs);
    const projects = this.#projects.apply(push, push.projects, push.removedProjects);
    return orgs || projects;
  }
}
