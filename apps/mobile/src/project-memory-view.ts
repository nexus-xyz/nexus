import { seenOf, type MemoryConflict, type MemorySeen, type ProjectMemoryState, type ProjectNoteRow } from "@nexus/kit";
import type { SyncResult } from "./project-memory-sync-task";

/** How the memory view stands: syncing, or how the last sync ended. */
export type MemoryStatus = SyncResult | "syncing";

/**
 * Whether the person may write here now: the copy knows its generation, may write, is not held, and memory is not
 * paused, off or forgotten. Write actions show only then.
 */
export function writable(state: ProjectMemoryState, status: MemoryStatus): boolean {
  return state.generation !== null && state.canWrite && !state.held && status !== "paused" && status !== "off" && status !== "forgotten";
}

/**
 * What a save came to, from the stored copy before and after it: queued (the outbox or review changed), kept for review
 * (a new conflict holds the words), or refused (nothing changed, so nothing was kept: the editor stays open with its
 * words).
 */
export function savedChange(before: ProjectMemoryState, after: ProjectMemoryState): "queued" | "review" | "refused" {
  if (after.conflicts.length > before.conflicts.length) return "review";
  const same = (a: unknown, b: unknown) => a === b || JSON.stringify(a) === JSON.stringify(b);
  return same(after.outbox, before.outbox) && same(after.conflicts, before.conflicts) ? "refused" : "queued";
}

/**
 * What an "Apply again" is based on: the note as review showed it (`conflict.current`), else the live row, with the
 * row's newest waiting op.
 */
export function reviewSeen(state: ProjectMemoryState, conflict: MemoryConflict, rows: readonly ProjectNoteRow[]): MemorySeen {
  const row = rows.find((entry) => entry.id === conflict.noteId);
  const seen: MemorySeen = row ? seenOf(state, row) : { revision: 0, generation: state.generation };
  return conflict.current ? { ...seen, revision: conflict.current.revision } : seen;
}
