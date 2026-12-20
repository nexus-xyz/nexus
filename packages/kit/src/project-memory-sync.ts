/**
 * Project memory's local copy, for an app that keeps one offline (the phone): the notes, the deleted notes' last
 * revisions, the feed cursor, the outbox and the drafts that need review. It is plain data with pure functions, so an
 * app stores it as one value: the applied revisions and the next cursor are then written together, in one write.
 *
 * Gateway is the authority. The cursor is opaque: the client never reads a position from it. An event applies only
 * when its revision is newer than what the copy knows of that note, live or deleted, so a page applied twice, or an
 * old upsert after a delete, changes nothing. The outbox's rules are in `project-memory-outbox.ts`.
 */

/** Where a note came from, as Gateway labels it. */
export type ProjectNoteSource = "human" | "session" | "bot" | "imported";

/** One project note at one revision. */
export interface ProjectNote {
  id: string;
  revision: number;
  title: string;
  body: string;
  tags: string[];
  /** RFC 3339. */
  updatedAt: string;
  source?: ProjectNoteSource;
}

/** What the feed says of one note: its new state, or its deletion. */
export type ProjectNoteEvent = { kind: "upsert"; note: ProjectNote } | { kind: "delete"; id: string; revision: number };

/** A note's content as the person writes it. */
export interface ProjectNoteDraft {
  title: string;
  body: string;
  tags: string[];
}

/** The longest title Gateway keeps. */
export const NOTE_TITLE_CHARS = 200;

/**
 * A note's title, as every client makes it: the one the person gave, else the first line of the text with words in it,
 * cut to `NOTE_TITLE_CHARS`. Empty when the note has no words at all.
 */
export function noteTitle(title: string, body: string): string {
  const given = title.trim();
  const line = given || (body.split(/\r?\n/).find((text) => text.trim()) ?? "").trim();
  return [...line].slice(0, NOTE_TITLE_CHARS).join("");
}

/** One change waiting to reach Gateway. `opId` is its `Idempotency-Key`, the same on every try. */
export type MemoryOp =
  | ({ kind: "create"; opId: string; noteId: string; createdAt: number; attempted: boolean } & ProjectNoteDraft)
  | ({ kind: "edit"; opId: string; noteId: string; base: number | null; createdAt: number; attempted: boolean } & ProjectNoteDraft)
  | { kind: "delete"; opId: string; noteId: string; base: number | null; createdAt: number; attempted: boolean };

/**
 * Why a change came back for review: the note was deleted, changed since it was read, the person may not write here,
 * the create is older than Gateway keeps its receipts, or Gateway refused the change itself (out of bounds).
 */
export type MemoryConflictReason = "deleted" | "changed" | "forbidden" | "expired" | "invalid";

/** A refused change, kept with its draft until the person decides. */
export interface MemoryConflict {
  /** The refused op's id, which names the conflict. */
  id: string;
  noteId: string;
  reason: MemoryConflictReason;
  /** The person's draft; absent for a refused delete. */
  draft?: ProjectNoteDraft;
  /** The note as Gateway has it now, when it said. */
  current?: ProjectNote;
  at: number;
}

export interface ProjectMemoryState {
  v: 1;
  cursor: string | null;
  /** When the copy last read the feed or a snapshot (ms since 1970). */
  syncedAt: number | null;
  notes: Record<string, ProjectNote>;
  /** The deleted notes' last revisions, so an older upsert never brings one back. */
  gone: Record<string, number>;
  outbox: MemoryOp[];
  conflicts: MemoryConflict[];
  /** False once Gateway refused a write for lack of access. */
  canWrite: boolean;
}

/** How long Gateway keeps the feed, deletions and receipts: a copy older than this starts from a snapshot. */
export const MEMORY_OFFLINE_WINDOW_MS = 30 * 24 * 60 * 60 * 1000;

/**
 * The oldest change the client still sends: a day inside the window, so its receipt and its base revision are still
 * there when it lands. An older one waits for the person in review.
 */
export const MEMORY_OP_MAX_AGE_MS = 29 * 24 * 60 * 60 * 1000;

export const emptyMemoryState = (): ProjectMemoryState => ({ v: 1, cursor: null, syncedAt: null, notes: {}, gone: {}, outbox: [], conflicts: [], canWrite: true });

/** Whether the copy must start from a snapshot: it never read one, or it was away longer than Gateway remembers. */
export function needsSnapshot(state: ProjectMemoryState, now: number): boolean {
  return state.cursor === null || state.syncedAt === null || now - state.syncedAt > MEMORY_OFFLINE_WINDOW_MS;
}

/** The newest revision the copy knows of note `id`, live or deleted; 0 when it knows none. */
export function knownRevision(state: Pick<ProjectMemoryState, "notes" | "gone">, id: string): number {
  return Math.max(state.notes[id]?.revision ?? 0, state.gone[id] ?? 0);
}

/**
 * One event, applied only when it is newer than what the copy knows. A deletion is final for its note ID: no upsert of
 * that ID applies after it, whatever its revision (Gateway never reuses a deleted ID).
 */
export function applyEvent(state: ProjectMemoryState, event: ProjectNoteEvent): ProjectMemoryState {
  const id = event.kind === "upsert" ? event.note.id : event.id;
  const revision = event.kind === "upsert" ? event.note.revision : event.revision;
  if (revision <= knownRevision(state, id) || (event.kind === "upsert" && state.gone[id] !== undefined)) return state;
  const notes = { ...state.notes };
  const gone = { ...state.gone };
  if (event.kind === "upsert") notes[id] = event.note;
  else {
    delete notes[id];
    gone[id] = revision;
  }
  return { ...state, notes, gone };
}

/** A page of the feed and the cursor after it, as one new state: store it in one write. */
export function applyChanges(state: ProjectMemoryState, events: readonly ProjectNoteEvent[], cursor: string, now: number): ProjectMemoryState {
  return { ...events.reduce(applyEvent, state), cursor, syncedAt: now };
}

/**
 * A whole snapshot and its cursor: the copy's notes become the snapshot's. A cached note the snapshot lacks was
 * deleted, or is no longer readable: it goes, and is remembered as gone at its known revision, so a late answer
 * cannot bring it back. Then the outbox is reconciled (`reconcileOutbox` in `project-memory-outbox.ts`).
 */
export function replaceWithSnapshot(state: ProjectMemoryState, notes: readonly ProjectNote[], cursor: string, now: number): ProjectMemoryState {
  const fresh: Record<string, ProjectNote> = {};
  for (const note of notes) fresh[note.id] = note;
  const gone: Record<string, number> = {};
  for (const [id, revision] of Object.entries(state.gone)) if (!fresh[id]) gone[id] = revision;
  for (const [id, note] of Object.entries(state.notes)) if (!fresh[id]) gone[id] = Math.max(gone[id] ?? 0, note.revision);
  return { ...state, notes: fresh, gone, cursor, syncedAt: now };
}

/**
 * The copy after its access ended: the notes, the deletions and the cursor go. The outbox and the drafts in review
 * stay, held: they are the person's own words, Gateway checks each write when it arrives, and sign-out clears them.
 */
export function forgetNotes(state: ProjectMemoryState): ProjectMemoryState {
  return { ...state, notes: {}, gone: {}, cursor: null, syncedAt: null };
}

/** A row the view shows: the note with the person's pending change on it. */
export interface ProjectNoteRow {
  id: string;
  title: string;
  body: string;
  tags: string[];
  updatedAt: string;
  source?: ProjectNoteSource;
  /** A change of the person's has not reached Gateway yet. */
  pending: boolean;
}

/** The notes as the person sees them: newest first, pending changes on them, and a pending delete hidden. */
export function visibleNotes(state: ProjectMemoryState): ProjectNoteRow[] {
  const latest = new Map<string, MemoryOp>();
  for (const op of state.outbox) latest.set(op.noteId, op);
  const rows: ProjectNoteRow[] = [];
  for (const note of Object.values(state.notes)) {
    const op = latest.get(note.id);
    if (op?.kind === "delete") continue;
    rows.push(op ? { ...note, title: op.title, body: op.body, tags: op.tags, pending: true } : { ...note, pending: false });
  }
  for (const op of latest.values()) {
    // A deleted note's ID never shows again: words refused for it live in review only.
    if (op.kind === "delete" || state.notes[op.noteId] || state.gone[op.noteId] !== undefined) continue;
    // A create not answered yet; an edit of a note the copy no longer has stays in the outbox until it is refused.
    if (op.kind === "create") rows.push({ id: op.noteId, title: op.title, body: op.body, tags: op.tags, updatedAt: new Date(op.createdAt).toISOString(), pending: true });
  }
  return rows.sort((a, b) => (a.pending === b.pending ? b.updatedAt.localeCompare(a.updatedAt) : a.pending ? -1 : 1));
}

/** The rows that hold every word of `query`, in title, body or tags, any case. An empty query keeps every row. */
export function searchNotes(rows: readonly ProjectNoteRow[], query: string): ProjectNoteRow[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [...rows];
  return rows.filter((row) => {
    const text = `${row.title}\n${row.body}\n${row.tags.join(" ")}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
}
