// Streamed text: what each delta does to its item, before the item's final event replaces it.
import type { Delta, TextKind } from "../types";

/** One item's text so far: an answer or a thinking block that still streams. */
export interface Partial {
  /** The id its final event will carry. */
  readonly id: string;
  readonly text: string;
  /** The sub-agent's tool call the text belongs to. Absent: the main answer. */
  readonly parent?: string;
  /** Whether it is an answer or the agent's thinking. Absent: the server does not say. */
  readonly kind?: TextKind;
}

export class Partials {
  items: readonly Partial[] = [];
  /** Items whose final event is stored. Later deltas for them are old. */
  readonly #finished = new Set<string>();
  /** Items a bad `offset` broke. They show nothing until their next whole text. */
  readonly #broken = new Set<string>();

  /** The item's final event arrived. */
  finish(id: string): void {
    this.#remove(id);
    this.#broken.delete(id);
    this.#finished.add(id);
  }

  /**
   * The main agent's turn ended, so none of its text streams on. This drops a partial whose final event came as
   * `omitted`, which names no item. A sub-agent can work on after the turn.
   */
  endTurn(): void {
    this.items = this.items.filter((item) => item.parent !== undefined);
  }

  /** `sessionLive`: these texts stream now, and no others. */
  replace(partials: readonly Delta[]): void {
    this.items = [];
    this.#broken.clear();
    for (const partial of partials) this.apply({ ...partial, offset: undefined });
  }

  /** Applies one delta. Answers whether the shown text changed. */
  apply({ id, text, offset, parent, kind }: Delta): boolean {
    if (this.#finished.has(id)) return false;
    const item = this.items.find((one) => one.id === id);
    if (offset === undefined || offset === null) {
      this.#broken.delete(id);
      return text === "" ? this.#remove(id) : this.#set({ id, text, parent: parent ?? undefined, kind: kind ?? undefined });
    }
    if (this.#broken.has(id)) return false;
    if (!item) {
      // Nothing to follow. From 0, the text is whole all the same.
      if (offset > 0) this.#broken.add(id);
      return offset === 0 && text !== "" && this.#set({ id, text, parent: parent ?? undefined, kind: kind ?? undefined });
    }
    if (offset > item.text.length || cutsCharacter(item.text, offset)) {
      this.#broken.add(id);
      return this.#remove(id);
    }
    return text !== "" && this.#set({ ...item, text: item.text.slice(0, offset) + text });
  }

  #set(next: Partial): boolean {
    const old = this.items.find(({ id }) => id === next.id);
    if (old?.text === next.text && old.parent === next.parent && old.kind === next.kind) return false;
    this.items = old ? this.items.map((item) => (item === old ? next : item)) : [...this.items, next];
    return true;
  }

  #remove(id: string): boolean {
    const before = this.items.length;
    this.items = this.items.filter((item) => item.id !== id);
    return this.items.length !== before;
  }
}

/** Whether `at` is inside a surrogate pair. */
function cutsCharacter(text: string, at: number): boolean {
  return /^[\uD800-\uDBFF][\uDC00-\uDFFF]$/.test(text.slice(Math.max(at - 1, 0), at + 1));
}
