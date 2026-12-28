// The notes that a person's agents share, in the fake server, with the `sharedMemory` operations, as the Rust fake's
// (crates/nexus-protocol-fake/src/shared_memory.rs).
import type { JsonObject, Setup } from "./conformance";
import { Refusal } from "./fake-refusal";

/** The most notes in one `listNotes` page. */
const PAGE = 200;

/** The most notes that go with a cloud session, and the most bytes of their text. */
const CLOUD_NOTES = 100;
const CLOUD_NOTE_BYTES = 32 * 1024;

const EVERYWHERE: JsonObject = { kind: "everywhere" };

interface Kept {
  note: JsonObject;
  text: string;
}

/** What a watch said last, with the newest note first. */
export interface ToldNotes {
  on: boolean;
  notes: JsonObject[];
}

const bytesOf = (text: unknown) => new TextEncoder().encode(String(text)).length;

/** Why a start does not take these notes, or none when it does. */
export function cloudNotesProblem({ notes }: JsonObject): string | undefined {
  const all = notes as JsonObject[];
  if (all.length > CLOUD_NOTES) return "Too many notes go with this session.";
  if (all.reduce((sum, { text }) => sum + bytesOf(text), 0) > CLOUD_NOTE_BYTES) {
    return "The notes that go with this session are too long.";
  }
  if (all.some(({ name, description }) => [...String(name ?? "")].length > 80 || [...String(description ?? "")].length > 500)) {
    return "The name or the description of a note is too long.";
  }
  const folder = all.some(({ place }) => (place as JsonObject).kind === "folder");
  return folder ? "A note for a folder cannot go with a cloud session." : undefined;
}

const refused = (message: string, param: string) => new Refusal("invalid_request", message, param);
const same = (one: unknown, other: unknown) => JSON.stringify(one) === JSON.stringify(other);

const unconfirmed = (notes: number) =>
  new Refusal("confirmation_required", "The person did not agree to this many notes.", undefined, { notes });

/** A place as the fake keeps it. No folder of the fake's computer is in a repository. */
function placeOf(value: unknown, param: string): JsonObject {
  const place = value as JsonObject;
  if (place.kind === "folder") throw refused("Choose a folder in a Git repository.", param);
  return place.kind === "repository" ? { kind: "repository", repository: place.repository! } : EVERYWHERE;
}

function textOf(value: unknown): string {
  const text = String(value).trim();
  if (!text) throw refused("Enter text for the memory.", "text");
  return text;
}

function native({ agent, folder }: JsonObject): void {
  if (agent !== "claude" && agent !== "codex") throw refused("This agent keeps no memory that Nexus reads.", "agent");
  if (folder != null) placeOf({ kind: "folder" }, "folder");
}

export class FakeSharedMemory {
  private on: boolean;
  /** Oldest first. */
  private notes: Kept[] = [];
  /** The ids and the versions so far. */
  private counter = 0;

  constructor(notes: Setup["notes"], at: string) {
    this.on = notes !== undefined;
    for (const { text, place } of notes ?? []) this.save(text, place, at, "claude");
  }

  private save(text: string, place: JsonObject, savedAt: string, agent?: string): Kept {
    const id = `no_${this.counter + 1}`;
    const kept: Kept = { note: { id, savedBy: agent ? "agent" : "person", ...(agent && { agent }), savedAt }, text };
    this.put(kept, place);
    this.write(kept, text);
    this.notes.push(kept);
    return kept;
  }

  private write(kept: Kept, text: string): void {
    kept.text = text;
    kept.note = { ...kept.note, preview: text.split("\n")[0]!.slice(0, 80) };
    this.changed(kept);
  }

  private put(kept: Kept, place: JsonObject): void {
    const { placeName: _, ...note } = kept.note;
    const name = place.kind === "repository" && { placeName: String(place.repository).replace(/^remote:/, "") };
    kept.note = { ...note, place, ...name };
  }

  private changed(kept: Kept): void {
    kept.note = { ...kept.note, version: `v_${++this.counter}` };
  }

  /** An agent saves a note, or rewrites the one with the text `was`. */
  agentWrites({ text, was }: JsonObject, at: string): void {
    const kept = this.notes.find((kept) => kept.text === was);
    if (kept) this.write(kept, String(text));
    else this.save(String(text), EVERYWHERE, at, "claude");
  }

  told(): ToldNotes {
    return { on: this.on, notes: this.on ? this.notes.map(({ note }) => note).reverse() : [] };
  }

  private open(): void {
    if (!this.on) throw new Refusal("shared_memory_off", "Shared memory is off.");
  }

  private kept(id: unknown): Kept {
    const kept = this.notes.find(({ note }) => note.id === id);
    if (!kept) throw new Refusal("note_not_found", "There is no such note.", "note");
    return kept;
  }

  private within(place: JsonObject | undefined): Kept[] {
    return this.notes.filter(({ note }) => !place || same(note.place, place));
  }

  read(name: string, args: JsonObject): JsonObject {
    if (name === "readNotesForCloud") return this.forCloud(args);
    this.open();
    if (name === "listNotes") return this.list(args);
    if (name === "listNoteRepositories") return { repositories: this.repositories() };
    const { note, text } = this.kept(args.note);
    return { note, text };
  }

  private list({ query, place, cursor, limit }: JsonObject): JsonObject {
    const words = String(query ?? "").toLowerCase().split(/\s+/).filter(Boolean);
    const inside = this.within(place == null ? undefined : placeOf(place, "place")).reverse();
    const found = inside.filter(({ text }) => words.every((word) => text.toLowerCase().includes(word)));
    const start = Number(cursor ?? 0);
    if (!Number.isInteger(start)) throw refused("cursor is not the next of a page.", "cursor");
    const end = start + Math.min(Math.max(Number(limit ?? PAGE), 1), PAGE);
    const notes = found.slice(start, end).map(({ note }) => note);
    return { notes, total: found.length, ...(end < found.length && { next: String(end) }) };
  }

  /** The notes that go with a cloud session: the repository's first, and never the person's own. */
  private forCloud({ repository }: JsonObject): JsonObject {
    const key = repository == null ? undefined : `remote:${String(repository).replace(/^\w+:\/\//, "").replace(/\/?(\.git)?$/, "")}`;
    const newest = this.on ? [...this.notes].reverse() : [];
    const own = newest.filter(({ note }) => key !== undefined && same(note.place, { kind: "repository", repository: key }));
    const shared = newest.filter(({ note }) => same(note.place, EVERYWHERE) && note.savedBy !== "person");
    const notes: JsonObject[] = [];
    let bytes = 0;
    let leftOut = 0;
    for (const { note, text } of [...own, ...shared]) {
      if (notes.length === CLOUD_NOTES || bytes + bytesOf(text) > CLOUD_NOTE_BYTES) {
        leftOut += 1;
        continue;
      }
      bytes += bytesOf(text);
      const { preview: _, placeName: __, ...sent } = note;
      notes.push({ ...sent, text });
    }
    return { notes, leftOut };
  }

  private repositories(): JsonObject[] {
    const places = this.notes.map(({ note }) => note).filter((note) => note.placeName !== undefined);
    const first = places.filter((note, at) => places.findIndex((other) => same(other.place, note.place)) === at);
    return first.map(({ place, placeName }) => {
      const { repository } = place as { repository: string };
      return { repository, name: placeName!, notes: this.within(place as JsonObject).length };
    });
  }

  change(name: string, args: JsonObject, at: string): JsonObject {
    if (name === "setSharedMemory") {
      const count = this.notes.length;
      if (this.on && args.on !== true && args.confirmed !== true && count > 0) throw unconfirmed(count);
      this.on = args.on === true;
      return {};
    }
    this.open();
    switch (name) {
      case "addNote": {
        const { note } = this.save(textOf(args.text), placeOf(args.place, "place"), at);
        return { note: note.id!, version: note.version! };
      }
      case "changeNote":
        return this.changeOne(args);
      case "deleteNotes":
        return this.delete(args.notes as JsonObject[]);
      case "clearNotes": {
        const gone = this.within(args.place == null ? undefined : placeOf(args.place, "place"));
        if (gone.length !== args.count) throw unconfirmed(gone.length);
        this.notes = this.notes.filter((kept) => !gone.includes(kept));
        return {};
      }
      case "moveNotes":
        placeOf({ kind: "folder" }, "folder");
        return { notes: 0 };
      case "importNotes":
        native(args);
        return { notes: 0 };
      default: {
        const to = args.to as JsonObject;
        if (to.kind === "agent") native(to);
        const place = to.kind === "agent" ? EVERYWHERE : to.place;
        return { notes: this.within(place == null ? undefined : placeOf(place, "to")).length };
      }
    }
  }

  private changeOne({ note: id, version, change }: JsonObject): JsonObject {
    let kept = this.kept(id);
    if (kept.note.version !== version) {
      const current = { note: kept.note, text: kept.text };
      throw new Refusal("note_changed", "The note changed.", "version", { current });
    }
    const { kind, text, place } = change as JsonObject;
    if (kind === "edit") {
      this.write(kept, textOf(text));
    } else if (kind === "move") {
      this.put(kept, placeOf(place, "place"));
      this.changed(kept);
    } else {
      const { savedAt, agent } = kept.note;
      kept = this.save(kept.text, placeOf(place, "place"), String(savedAt), agent as string | undefined);
    }
    return { note: kept.note.id!, version: kept.note.version! };
  }

  private delete(named: JsonObject[]): JsonObject {
    const here = this.notes.filter(({ note }) => named.some((one) => one.note === note.id));
    const stale = here.filter(({ note }) => !named.some((one) => one.note === note.id && one.version === note.version));
    if (stale.length > 0) {
      const changed = stale.map(({ note }) => note);
      throw new Refusal("note_changed", "Some of the notes changed.", "notes", { changed });
    }
    this.notes = this.notes.filter((kept) => !here.includes(kept));
    return {};
  }
}

/** The next push of a watch on the notes, or none when nothing changed. */
export function notesChange(before: ToldNotes | undefined, now: ToldNotes): JsonObject | undefined {
  // Turned on or off: the app starts over.
  const reset = before?.on !== now.on;
  const old = reset ? [] : (before?.notes ?? []);
  const notes = now.notes.filter((note) => !old.some((other) => same(other, note)));
  const removed = old.filter((note) => !now.notes.some((other) => other.id === note.id)).map((note) => note.id!);
  if (!reset && notes.length + removed.length === 0) return undefined;
  return { reset, more: false, on: now.on, unreadable: 0, notes, removed };
}
