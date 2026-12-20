/**
 * Project memory's outbox: the person's changes made while the app could not reach Gateway, or before it answered.
 *
 * - Each op keeps one `opId`, its `Idempotency-Key`, on every try. A lost answer is retried with the same key, and
 *   Gateway replays the first answer, so one change lands once.
 * - An edit or a delete names the revision it was made on (`base`, sent as `If-Match`). An op queued behind another op
 *   of the same note gets its base when that op settles, so changes go in order per note, oldest first.
 * - An op never tried yet may still change (a second edit replaces its words). One that was tried never changes, or
 *   its key would name another request.
 * - A refused op moves to review with the person's draft. A deleted note is never brought back by a queued edit.
 */
import {
  applyEvent,
  MEMORY_OP_MAX_AGE_MS,
  type MemoryConflict,
  type MemoryConflictReason,
  type MemoryOp,
  type ProjectMemoryState,
  type ProjectNote,
  type ProjectNoteDraft,
} from "./project-memory-sync";

const draftOf = (op: MemoryOp): ProjectNoteDraft | undefined => (op.kind === "delete" ? undefined : { title: op.title, body: op.body, tags: op.tags });
const opsOf = (state: ProjectMemoryState, noteId: string) => state.outbox.filter((op) => op.noteId === noteId);

/** A new note, queued. `noteId` and `opId` are fresh ids the caller made (UUIDs). */
export function enqueueCreate(state: ProjectMemoryState, ids: { opId: string; noteId: string }, draft: ProjectNoteDraft, now: number): ProjectMemoryState {
  return { ...state, outbox: [...state.outbox, { kind: "create", ...ids, ...draft, createdAt: now, attempted: false }] };
}

/** An edit of note `noteId`, queued; unchanged when the note is not there to edit, or a delete of it waits. */
export function enqueueEdit(state: ProjectMemoryState, ids: { opId: string; noteId: string }, draft: ProjectNoteDraft, now: number): ProjectMemoryState {
  const last = opsOf(state, ids.noteId).at(-1);
  if (last?.kind === "delete" || (!last && !state.notes[ids.noteId])) return state;
  if (last && !last.attempted) return { ...state, outbox: state.outbox.map((op) => (op === last ? { ...op, ...draft } : op)) };
  const base = last ? null : state.notes[ids.noteId]!.revision;
  return { ...state, outbox: [...state.outbox, { kind: "edit", ...ids, base, ...draft, createdAt: now, attempted: false }] };
}

/**
 * A delete of note `noteId`, queued. A note whose create never left the phone just goes, with nothing sent. Edits not
 * tried yet go too: the delete replaces them.
 */
export function enqueueDelete(state: ProjectMemoryState, ids: { opId: string; noteId: string }, now: number): ProjectMemoryState {
  const mine = opsOf(state, ids.noteId);
  if (mine.some((op) => op.kind === "create" && !op.attempted)) return { ...state, outbox: state.outbox.filter((op) => op.noteId !== ids.noteId) };
  const outbox = state.outbox.filter((op) => !(op.noteId === ids.noteId && op.kind === "edit" && !op.attempted));
  const last = outbox.filter((op) => op.noteId === ids.noteId).at(-1);
  if (last?.kind === "delete" || (!last && !state.notes[ids.noteId])) return { ...state, outbox };
  const base = last ? null : state.notes[ids.noteId]!.revision;
  return { ...state, outbox: [...outbox, { kind: "delete", ...ids, base, createdAt: now, attempted: false }] };
}

/** Every op older than `MEMORY_OP_MAX_AGE_MS` goes to review: it is sent again only as a new op, by the person. */
export function expireOps(state: ProjectMemoryState, now: number): ProjectMemoryState {
  let next = state;
  for (const op of state.outbox) {
    if (now - op.createdAt <= MEMORY_OP_MAX_AGE_MS || !next.outbox.includes(op)) continue;
    // A tried create whose note is here landed: what waits behind it starts from its revision 1.
    if (op.kind === "create" && op.attempted && next.notes[op.noteId]) next = dropAndAdvance(next, op, 1);
    else next = refuseNote(next, op.noteId, "expired", now);
  }
  return next;
}

/** The op to send next: the oldest that is not too old. Store the state it gives, and `markAttempted`, before sending. */
export function nextOp(state: ProjectMemoryState, now: number): { state: ProjectMemoryState; op: MemoryOp | undefined } {
  const fresh = expireOps(state, now);
  return { state: fresh, op: fresh.outbox[0] };
}

/** Op `opId` is about to be sent: from now on it never changes. */
export function markAttempted(state: ProjectMemoryState, opId: string): ProjectMemoryState {
  return { ...state, outbox: state.outbox.map((op) => (op.opId === opId ? { ...op, attempted: true } : op)) };
}

/** What Gateway said of one op. */
export type MemoryOpOutcome =
  /** A create or an edit landed: the note as it is now. */
  | { kind: "saved"; note: ProjectNote }
  /** A create or an edit landed, answered by a replay that carries only its revision: the op's own words stand. */
  | { kind: "landed"; revision: number }
  /** A delete landed: the note's final revision. */
  | { kind: "deleted"; revision: number }
  /** Refused: why, and what Gateway has now when it said (a note, or a deletion's revision). */
  | { kind: "refused"; reason: MemoryConflictReason; current?: ProjectNote; deletedAt?: number }
  /** No answer, or one to try again later with the same key: nothing changes. */
  | { kind: "retry" };

/** Op `opId`'s answer, applied. */
export function settleOp(state: ProjectMemoryState, opId: string, outcome: MemoryOpOutcome, now: number): ProjectMemoryState {
  const op = state.outbox.find((entry) => entry.opId === opId);
  if (!op || outcome.kind === "retry") return state;
  if (outcome.kind === "saved") return dropAndAdvance(applyEvent(state, { kind: "upsert", note: outcome.note }), op, outcome.note.revision);
  if (outcome.kind === "landed") {
    // The next pull brings the note as Gateway keeps it (its provenance and times); until then the op's words show.
    const words = draftOf(op);
    const kept = state.notes[op.noteId];
    const note = words ? { ...kept, id: op.noteId, revision: outcome.revision, ...words, updatedAt: new Date(now).toISOString() } : undefined;
    return dropAndAdvance(note ? applyEvent(state, { kind: "upsert", note }) : state, op, outcome.revision);
  }
  if (outcome.kind === "deleted") {
    const gone = applyEvent(state, { kind: "delete", id: op.noteId, revision: outcome.revision });
    return { ...gone, outbox: gone.outbox.filter((entry) => entry.noteId !== op.noteId) };
  }
  let next = state;
  if (outcome.current) next = applyEvent(next, { kind: "upsert", note: outcome.current });
  if (outcome.deletedAt !== undefined) next = applyEvent(next, { kind: "delete", id: op.noteId, revision: outcome.deletedAt });
  if (outcome.reason !== "forbidden") return refuseNote(next, op.noteId, outcome.reason, now, outcome.current);
  // No write of this person's can land here now: every waiting change goes to review, and the view turns read-only.
  const notes = [...new Set(next.outbox.map((entry) => entry.noteId))];
  return notes.reduce<ProjectMemoryState>((acc, noteId) => refuseNote(acc, noteId, "forbidden", now), { ...next, canWrite: false });
}

/** Drops a landed op and gives the next op of its note the revision it landed at. */
function dropAndAdvance(state: ProjectMemoryState, done: MemoryOp, revision: number): ProjectMemoryState {
  let advanced = false;
  const outbox = state.outbox.flatMap((op) => {
    if (op.opId === done.opId) return [];
    if (!advanced && op.noteId === done.noteId && op.kind !== "create") {
      advanced = true;
      return [op.base === null ? { ...op, base: revision } : op];
    }
    return [op];
  });
  return { ...state, outbox };
}

/**
 * Every waiting op of note `noteId` leaves the outbox. The person's latest words go to review, once. A refused delete
 * of a note that is deleted anyway needs no review.
 */
function refuseNote(state: ProjectMemoryState, noteId: string, reason: MemoryConflictReason, now: number, current?: ProjectNote): ProjectMemoryState {
  const mine = opsOf(state, noteId);
  if (!mine.length) return state;
  const outbox = state.outbox.filter((op) => op.noteId !== noteId);
  const final = mine.at(-1)!;
  if (reason === "deleted" && final.kind === "delete") return { ...state, outbox };
  const words = [...mine].reverse().map(draftOf).find(Boolean);
  // A refused delete keeps no words: its review offers to delete again or to let it go.
  const draft = final.kind === "delete" ? undefined : words;
  const conflict: MemoryConflict = { id: mine[0]!.opId, noteId, reason, ...(draft ? { draft } : {}), ...(current ? { current } : {}), at: now };
  return { ...state, outbox, conflicts: [...state.conflicts, conflict] };
}

/**
 * The outbox after a fresh snapshot (a reset): a tried create whose note is now there landed before, and the op behind
 * it starts from revision 1, the create's own; a change to a note the snapshot lacks is refused as deleted; an op too
 * old to send waits for the person (`expireOps`). The rest goes as it is, and Gateway checks each revision.
 */
export function reconcileOutbox(state: ProjectMemoryState, now: number): ProjectMemoryState {
  let next = state;
  for (const noteId of [...new Set(state.outbox.map((op) => op.noteId))]) {
    const first = opsOf(next, noteId)[0];
    if (!first) continue;
    if (first.kind === "create") {
      if (next.notes[noteId] && first.attempted) next = dropAndAdvance(next, first, 1);
      else if (next.gone[noteId]) next = refuseNote(next, noteId, "deleted", now);
    } else if (!next.notes[noteId]) next = refuseNote(next, noteId, "deleted", now);
  }
  return expireOps(next, now);
}

/** What the person may do with a change in review. */
export type MemoryConflictChoice = "discard" | "save-new" | "apply-again";

/**
 * The choices a review offers: let it go; save the words as a new note; or apply the change again over the note as it
 * is now, which needs the note to be there and the person to be able to write.
 */
export function conflictChoices(state: ProjectMemoryState, conflict: MemoryConflict): MemoryConflictChoice[] {
  const choices: MemoryConflictChoice[] = ["discard"];
  if (!state.canWrite) return choices;
  if (conflict.draft) choices.push("save-new");
  if (state.notes[conflict.noteId] && conflict.reason !== "invalid") choices.push("apply-again");
  return choices;
}

/** The person's choice for conflict `id`. `ids` are fresh ids for the op it queues (and the new note's). */
export function resolveConflict(state: ProjectMemoryState, id: string, choice: MemoryConflictChoice, ids: { opId: string; noteId: string }, now: number): ProjectMemoryState {
  const conflict = state.conflicts.find((entry) => entry.id === id);
  if (!conflict || !conflictChoices(state, conflict).includes(choice)) return state;
  const rest = { ...state, conflicts: state.conflicts.filter((entry) => entry !== conflict) };
  if (choice === "discard") return rest;
  if (choice === "save-new") return enqueueCreate(rest, ids, conflict.draft!, now);
  const target = { opId: ids.opId, noteId: conflict.noteId };
  return conflict.draft ? enqueueEdit(rest, target, conflict.draft, now) : enqueueDelete(rest, target, now);
}
