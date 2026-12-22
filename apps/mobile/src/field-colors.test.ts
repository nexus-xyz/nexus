import { describe, expect, it } from "vitest";
import { fieldColors } from "./field-colors";

const theme = { foreground: "#1c1c1e", selection: "rgba(28,28,30,0.2)" };
const ink = "#1c2c38";

describe("field colors", () => {
  it("keeps Android selection at theme.selection when the style color is a string", () => {
    const colors = fieldColors(ink, theme, "android");
    expect(colors.selectionColor).toBe(theme.selection);
    expect(colors.cursorColor).toBe(ink);
    expect(colors.selectionHandleColor).toBe(ink);
  });

  it("uses the style color as the iOS selection, because iOS draws the caret from it", () => {
    expect(fieldColors(ink, theme, "ios").selectionColor).toBe(ink);
  });

  it("falls back to the foreground when the style has no string color", () => {
    const android = fieldColors(undefined, theme, "android");
    expect(android.selectionColor).toBe(theme.selection);
    expect(android.cursorColor).toBe(theme.foreground);
    const ios = fieldColors(undefined, theme, "ios");
    expect(ios.selectionColor).toBe(theme.foreground);
    expect(ios.cursorColor).toBe(theme.foreground);
  });
});
