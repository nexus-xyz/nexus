import { applyChanges, applyReset, emptyMemoryState, enqueueEdit, settleOp, markAttempted, type ProjectMemoryState, type ProjectNote } from "@nexus/kit";
import { describe, expect, it } from "vitest";
import { reviewSeen, savedChange, writable } from "./project-memory-view";

const NOW = Date.parse("2026-12-19T12:00:00.000Z");
const note = (id: string, revision: number, body = `body of ${id}`): ProjectNote => ({ id, revision, title: id, body, tags: [], updatedAt: "2026-12-19T12:00:00.000Z" });
const synced = (...notes: ProjectNote[]): ProjectMemoryState =>
  applyChanges({ ...emptyMemoryState(), generation: 1 }, notes.map((n) => ({ kind: "upsert" as const, note: n })), "c1", NOW);
const draft = { title: "Mine", body: "my words", tags: [] };
const reset = (generation: number, canWrite: boolean) => ({ generation, canWrite, notes: [note("a", 1)], cursor: "s1", changes: [], changesCursor: "s2" });

describe("a save on the phone", () => {
  it("reports what came of it, so the editor closes only when the words were kept", () => {
    const opened = synced(note("a", 1));
    const seen = { revision: 1, generation: 1 };
    const save = (stored: ProjectMemoryState) => savedChange(stored, enqueueEdit(stored, { opId: "e", noteId: "a" }, draft, seen, NOW));
    expect(save(opened)).toBe("queued");
    // Write access went while the editor was open: nothing is kept, and the words stay in the editor.
    expect(save(applyReset(opened, reset(1, false), NOW))).toBe("refused");
    // The memory was purged while the editor was open: the words wait in review.
    expect(save(applyReset(opened, reset(2, true), NOW))).toBe("review");
  });

  it("offers writing only with a known generation, write access, no hold and memory on", () => {
    const ready = synced(note("a", 1));
    expect(writable(ready, "synced")).toBe(true);
    expect(writable(emptyMemoryState(), "synced")).toBe(false);
    expect(writable({ ...ready, canWrite: false }, "synced")).toBe(false);
    expect(writable({ ...ready, held: true }, "synced")).toBe(false);
    expect(writable(ready, "paused")).toBe(false);
  });

  it("applies a reviewed change again on the note review showed", () => {
    let state = markAttempted(enqueueEdit(synced(note("a", 1)), { opId: "e", noteId: "a" }, draft, { revision: 1, generation: 1 }, NOW), "e");
    state = settleOp(state, "e", { kind: "refused", reason: "changed", current: note("a", 3, "theirs") }, NOW);
    const conflict = state.conflicts[0]!;
    expect(reviewSeen(state, conflict, [{ ...note("a", 2), pending: false }])).toMatchObject({ revision: 3, generation: 1 });
  });
});
