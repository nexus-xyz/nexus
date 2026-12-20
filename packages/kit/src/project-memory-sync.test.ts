import { describe, expect, it } from "vitest";
import { conflictChoices, enqueueCreate, enqueueDelete, enqueueEdit, markAttempted, nextOp, reconcileOutbox, resolveConflict, settleOp } from "./project-memory-outbox";
import {
  applyChanges,
  emptyMemoryState,
  forgetNotes,
  MEMORY_OFFLINE_WINDOW_MS,
  needsSnapshot,
  noteTitle,
  replaceWithSnapshot,
  searchNotes,
  visibleNotes,
  type ProjectMemoryState,
  type ProjectNote,
} from "./project-memory-sync";

const DAY = 24 * 60 * 60 * 1000;
const NOW = Date.parse("2026-12-19T12:00:00.000Z");
const note = (id: string, revision: number, body = `body of ${id}`): ProjectNote => ({ id, revision, title: id, body, tags: [], updatedAt: new Date(NOW - 1000 * (10 - revision)).toISOString() });
const withNotes = (...notes: ProjectNote[]): ProjectMemoryState => applyChanges(emptyMemoryState(), notes.map((n) => ({ kind: "upsert", note: n })), "c1", NOW);
const draft = (body: string) => ({ title: "Mine", body, tags: [] });

describe("feed", () => {
  it("applies a page twice with the same result, and never brings back a deleted note", () => {
    const page = [{ kind: "upsert" as const, note: note("a", 2) }, { kind: "delete" as const, id: "b", revision: 3 }];
    const once = applyChanges(withNotes(note("a", 1), note("b", 2)), page, "c2", NOW);
    expect(applyChanges(once, page, "c2", NOW)).toEqual(once);
    // An upsert older than the delete, as a replayed or late page carries it.
    const late = applyChanges(once, [{ kind: "upsert", note: note("b", 2) }], "c3", NOW);
    expect(late.notes.b).toBeUndefined();
    expect(late.gone.b).toBe(3);
    expect(late.cursor).toBe("c3");
  });

  it("keeps a deleted ID deleted, even for a newer upsert, and never shows words queued for it", () => {
    let state = applyChanges(withNotes(note("a", 1)), [{ kind: "delete", id: "a", revision: 2 }], "c2", NOW);
    state = applyChanges(state, [{ kind: "upsert", note: note("a", 7) }], "c3", NOW);
    expect(state.notes.a).toBeUndefined();
    const queued = enqueueCreate(state, { opId: "c", noteId: "a" }, draft("words"), NOW);
    expect(visibleNotes(queued)).toEqual([]);
  });

  it("asks for a snapshot with no cursor, or after the offline window", () => {
    expect(needsSnapshot(emptyMemoryState(), NOW)).toBe(true);
    const synced = withNotes(note("a", 1));
    expect(needsSnapshot(synced, NOW + 29 * DAY)).toBe(false);
    expect(needsSnapshot(synced, NOW + MEMORY_OFFLINE_WINDOW_MS + 1)).toBe(true);
  });
});

describe("Mobile edits offline while Desktop deletes", () => {
  it("keeps the note deleted and the rejected draft for review, whatever arrives first", () => {
    const offline = enqueueEdit(withNotes(note("n", 3)), { opId: "op1", noteId: "n" }, draft("my words"), NOW);
    expect(nextOp(offline, NOW).op).toMatchObject({ kind: "edit", base: 3 });

    // The feed brings Desktop's delete first; the edit then gets 409 note_deleted.
    const fedFirst = applyChanges(offline, [{ kind: "delete", id: "n", revision: 4 }], "c2", NOW);
    const refused = settleOp(markAttempted(fedFirst, "op1"), "op1", { kind: "refused", reason: "deleted", deletedAt: 4 }, NOW);
    // The send arrives first; the feed brings the delete after.
    const sentFirst = applyChanges(settleOp(markAttempted(offline, "op1"), "op1", { kind: "refused", reason: "deleted", deletedAt: 4 }, NOW), [{ kind: "upsert", note: note("n", 3) }, { kind: "delete", id: "n", revision: 4 }], "c2", NOW);

    for (const state of [refused, sentFirst]) {
      expect(state.notes.n).toBeUndefined();
      expect(visibleNotes(state)).toEqual([]);
      expect(state.outbox).toEqual([]);
      expect(state.conflicts).toMatchObject([{ noteId: "n", reason: "deleted", draft: { body: "my words" } }]);
      // The note stays deleted: the review can only let the words go or save them as a new note.
      expect(conflictChoices(state, state.conflicts[0]!)).toEqual(["discard", "save-new"]);
    }
    const saved = resolveConflict(refused, "op1", "save-new", { opId: "op2", noteId: "n2" }, NOW);
    expect(saved.outbox).toMatchObject([{ kind: "create", noteId: "n2", body: "my words" }]);
  });
});

describe("Successful write response is lost", () => {
  it("retries with the same key and payload, and the replayed answer lands once", () => {
    const queued = markAttempted(enqueueCreate(emptyMemoryState(), { opId: "op1", noteId: "n" }, draft("words"), NOW), "op1");
    const lost = settleOp(queued, "op1", { kind: "retry" }, NOW);
    expect(nextOp(lost, NOW).op).toEqual(nextOp(queued, NOW).op);
    // A later edit made meanwhile never changes the op that was sent.
    const edited = enqueueEdit(lost, { opId: "op2", noteId: "n" }, draft("more"), NOW);
    expect(edited.outbox.map((op) => [op.opId, op.kind === "delete" ? "" : op.body])).toEqual([["op1", "words"], ["op2", "more"]]);
    const replayed = settleOp(edited, "op1", { kind: "saved", note: note("n", 1, "words") }, NOW);
    const again = applyChanges(replayed, [{ kind: "upsert", note: note("n", 1, "words") }], "c2", NOW);
    expect(Object.keys(again.notes)).toEqual(["n"]);
    // The edit behind it now names the create's revision.
    expect(nextOp(again, NOW).op).toMatchObject({ opId: "op2", base: 1 });
  });

  it("keeps its own words when the replay carries only the revision", () => {
    const sent = markAttempted(enqueueEdit(withNotes(note("n", 2)), { opId: "op1", noteId: "n" }, draft("mine"), NOW), "op1");
    const landed = settleOp(sent, "op1", { kind: "landed", revision: 3 }, NOW);
    expect(landed.notes.n).toMatchObject({ revision: 3, body: "mine", title: "Mine" });
    expect(landed.outbox).toEqual([]);
  });
});

describe("old changes", () => {
  it("sends no op older than 29 days, of any kind, and moves it to review", () => {
    let state = withNotes(note("a", 1), note("b", 1));
    state = enqueueEdit(state, { opId: "old", noteId: "a" }, draft("old words"), NOW - 29 * DAY - 1);
    state = enqueueDelete(state, { opId: "new", noteId: "b" }, NOW);
    const { state: next, op } = nextOp(state, NOW);
    expect(op).toMatchObject({ opId: "new" });
    expect(next.conflicts).toMatchObject([{ noteId: "a", reason: "expired", draft: { body: "old words" } }]);
    // A fresh choice of the person's sends it again, as a new op.
    expect(resolveConflict(next, "old", "apply-again", { opId: "fresh", noteId: "unused" }, NOW).outbox.map((o) => o.opId)).toEqual(["new", "fresh"]);
  });

  it("counts an old tried create whose note is here as landed, not expired", () => {
    let state = markAttempted(enqueueCreate(emptyMemoryState(), { opId: "c", noteId: "n" }, draft("x"), NOW - 30 * DAY), "c");
    state = enqueueEdit(applyChanges(state, [{ kind: "upsert", note: note("n", 1, "x") }], "c2", NOW - 30 * DAY), { opId: "e", noteId: "n" }, draft("y"), NOW);
    const { state: next, op } = nextOp(state, NOW);
    expect(next.conflicts).toEqual([]);
    expect(op).toMatchObject({ opId: "e", base: 1 });
  });
});

describe("A device misses the retention window", () => {
  it("replaces the cache from the snapshot and reconciles the outbox", () => {
    let state = withNotes(note("kept", 2), note("stale", 1), note("edited", 1));
    state = enqueueEdit(state, { opId: "e1", noteId: "edited" }, draft("edit of a note deleted since"), NOW);
    state = markAttempted(enqueueCreate(state, { opId: "c1", noteId: "landed" }, draft("landed"), NOW), "c1");
    state = enqueueEdit(state, { opId: "e2", noteId: "landed" }, draft("after it"), NOW);
    state = markAttempted(enqueueCreate(state, { opId: "c2", noteId: "old" }, draft("old"), NOW - 31 * DAY), "c2");

    const reset = reconcileOutbox(replaceWithSnapshot(state, [note("kept", 5), note("landed", 3)], "s1", NOW), NOW);
    expect(Object.keys(reset.notes).sort()).toEqual(["kept", "landed"]);
    expect(reset.gone.stale).toBe(1);
    expect(reset.cursor).toBe("s1");
    // The create landed before: the edit behind it starts from revision 1, so another writer's change is a conflict.
    expect(reset.outbox).toMatchObject([{ opId: "e2", base: 1 }]);
    expect(reset.conflicts.map((c) => [c.noteId, c.reason])).toEqual([["edited", "deleted"], ["old", "expired"]]);
    // An answer that comes late cannot bring back a note the snapshot dropped.
    expect(applyChanges(reset, [{ kind: "upsert", note: note("stale", 1) }], "s2", NOW).notes.stale).toBeUndefined();
  });
});

describe("Access or a bot grant is revoked", () => {
  it("forgets the notes and holds the person's changes", () => {
    const state = enqueueEdit(withNotes(note("a", 1)), { opId: "op1", noteId: "a" }, draft("x"), NOW);
    const forgotten = forgetNotes(state);
    expect(forgotten.notes).toEqual({});
    expect(forgotten.cursor).toBeNull();
    expect(forgotten.outbox).toEqual(state.outbox);
    expect(needsSnapshot(forgotten, NOW)).toBe(true);
  });

  it("moves every waiting change to review when writing is refused, and keeps the cache", () => {
    let state = withNotes(note("a", 1), note("b", 1));
    state = enqueueEdit(state, { opId: "op1", noteId: "a" }, draft("x"), NOW);
    state = enqueueDelete(state, { opId: "op2", noteId: "b" }, NOW);
    const refused = settleOp(markAttempted(state, "op1"), "op1", { kind: "refused", reason: "forbidden" }, NOW);
    expect(refused.canWrite).toBe(false);
    expect(refused.outbox).toEqual([]);
    expect(refused.conflicts.map((c) => [c.noteId, c.draft?.body])).toEqual([["a", "x"], ["b", undefined]]);
    expect(Object.keys(refused.notes).sort()).toEqual(["a", "b"]);
    expect(conflictChoices(refused, refused.conflicts[0]!)).toEqual(["discard"]);
  });
});

describe("outbox", () => {
  it("hides a pending delete and marks pending changes", () => {
    let state = withNotes(note("a", 1), note("b", 1));
    state = enqueueDelete(state, { opId: "d", noteId: "a" }, NOW);
    state = enqueueEdit(state, { opId: "e", noteId: "b" }, draft("new words"), NOW);
    state = enqueueCreate(state, { opId: "c", noteId: "c" }, draft("fresh"), NOW);
    const rows = visibleNotes(state);
    expect(rows.map((row) => [row.id, row.pending, row.body])).toEqual([["c", true, "fresh"], ["b", true, "new words"]]);
    expect(searchNotes(rows, "body of a")).toEqual([]);
  });

  it("merges an edit into one not tried yet, and drops a note never sent when it is deleted", () => {
    let state = withNotes(note("a", 1));
    state = enqueueEdit(state, { opId: "e1", noteId: "a" }, draft("one"), NOW);
    state = enqueueEdit(state, { opId: "e2", noteId: "a" }, draft("two"), NOW);
    expect(state.outbox).toMatchObject([{ opId: "e1", body: "two", base: 1 }]);
    const unsent = enqueueDelete(enqueueCreate(state, { opId: "c", noteId: "n" }, draft("x"), NOW), { opId: "d", noteId: "n" }, NOW);
    expect(unsent.outbox.map((op) => op.opId)).toEqual(["e1"]);
  });

  it("refuses an edit of a note it does not have, and keeps a changed note's draft to apply again", () => {
    expect(enqueueEdit(emptyMemoryState(), { opId: "e", noteId: "x" }, draft("x"), NOW).outbox).toEqual([]);
    const state = markAttempted(enqueueEdit(withNotes(note("a", 1)), { opId: "e", noteId: "a" }, draft("mine"), NOW), "e");
    const changed = settleOp(state, "e", { kind: "refused", reason: "changed", current: note("a", 2, "theirs") }, NOW);
    expect(changed.notes.a?.body).toBe("theirs");
    expect(conflictChoices(changed, changed.conflicts[0]!)).toEqual(["discard", "save-new", "apply-again"]);
    expect(resolveConflict(changed, "e", "apply-again", { opId: "e2", noteId: "unused" }, NOW).outbox).toMatchObject([{ opId: "e2", noteId: "a", base: 2, body: "mine" }]);
  });
});

describe("noteTitle", () => {
  it("takes the given title, else the first line with words, cut to 200 characters", () => {
    expect(noteTitle("  Given ", "body")).toBe("Given");
    expect(noteTitle("", "\n  \n  First line \nsecond")).toBe("First line");
    expect([...noteTitle("", "é".repeat(300))].length).toBe(200);
  });
});
