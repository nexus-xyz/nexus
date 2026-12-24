// The lists that `watchSessions` and `watchAccount` keep: rows to add or replace, and ids to remove.
import type { AccountChanged, Org, Project, SessionRow, SessionsChanged } from "../types";

/** Whether two values from a server's JSON say the same. */
function same(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== "object" || typeof b !== "object" || !a || !b || Array.isArray(a) !== Array.isArray(b)) return false;
  const [one, other] = [a as Record<string, unknown>, b as Record<string, unknown>];
  const keys = Object.keys(one);
  return keys.length === Object.keys(other).length && keys.every((key) => Object.hasOwn(other, key) && same(one[key], other[key]));
}

class Rows<Row extends { id: string }> {
  shown: readonly Row[] = [];
  loaded = false;
  /** The new list while its pages arrive. It replaces `shown` with the last page, so a view never sees half a list. */
  #next?: Row[];

  watchAgain(): void {
    this.#next = undefined;
  }

  /**
   * Answers whether `shown` changed. Only the rows of the push are compared, each with the one it replaces. One that
   * says the same stays the same object, so a view draws only what changed.
   */
  apply({ reset, more }: { reset?: boolean; more?: boolean }, rows: readonly Row[] = [], removed: readonly string[] = []): boolean {
    if (reset) this.#next ??= [];
    const shown = byId(this.shown);
    const next = this.#next ? byId(this.#next) : new Map(shown);
    for (const id of removed) next.delete(id);
    // A replaced row keeps its place, and a new one goes last.
    for (const row of rows) {
      const old = shown.get(row.id);
      next.set(row.id, old && same(old, row) ? old : row);
    }
    const list = [...next.values()];
    if (this.#next && more) {
      this.#next = list;
      return false;
    }
    const first = this.#next !== undefined && !this.loaded;
    if (this.#next) this.loaded = true;
    this.#next = undefined;
    const changed = list.length !== this.shown.length || list.some((row, index) => row !== this.shown[index]);
    if (changed) this.shown = list;
    return changed || first;
  }
}

const byId = <Row extends { id: string }>(rows: readonly Row[]) => new Map(rows.map((row) => [row.id, row]));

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
