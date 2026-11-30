import { describe, expect, it } from "vitest";
import { afterUndo, rememberedRow } from "./remembered";

const note = { id: "n1", text: "Prefers mornings" };

describe("Remembered with Undo (P-156)", () => {
  it("says what was kept, with Undo, and what happened after it", () => {
    expect(rememberedRow(note, "kept")).toEqual({ text: "Remembered: Prefers mornings", action: "Undo" });
    expect(rememberedRow(note, "forgetting")).toEqual({ text: "Remembered: Prefers mornings" });
    expect(rememberedRow(note, "forgotten")).toEqual({ text: "Forgotten." });
    expect(rememberedRow(note, "failed")).toEqual({ text: "Remembered: Prefers mornings. Undo did not go through.", action: "Try again" });
  });

  it("is forgotten once the call succeeds, even for a note already gone, and failed otherwise", () => {
    expect(afterUndo({ kind: "forgotten", count: 1 })).toBe("forgotten");
    expect(afterUndo({ kind: "forgotten", count: 0 })).toBe("forgotten");
    expect(afterUndo({ kind: "failed", failure: { status: 502 } } as never)).toBe("failed");
    expect(afterUndo(undefined)).toBe("failed");
  });
});
