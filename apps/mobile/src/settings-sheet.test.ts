import { describe, expect, it } from "vitest";
import { isSettingsSheet, markSettingsSheet } from "./settings-sheet";

describe("settings sheet", () => {
  it("is the stack pushed right after Settings was marked, on iOS", () => {
    markSettingsSheet(1_000);
    expect(isSettingsSheet("main-1", "ios", 1_100)).toBe(true);
  });

  it("keeps its decision while the stack lives, and spends the mark", () => {
    markSettingsSheet(1_000);
    expect(isSettingsSheet("main-2", "ios", 1_100)).toBe(true);
    expect(isSettingsSheet("main-2", "ios", 9_000)).toBe(true);
    expect(isSettingsSheet("main-3", "ios", 1_200)).toBe(false);
  });

  it("is a full-screen page without a mark, after a stale one, and on Android", () => {
    expect(isSettingsSheet("main-4", "ios", 1_000)).toBe(false);
    markSettingsSheet(1_000);
    expect(isSettingsSheet("main-5", "ios", 5_000)).toBe(false);
    markSettingsSheet(1_000);
    expect(isSettingsSheet("main-6", "android", 1_100)).toBe(false);
  });
});
