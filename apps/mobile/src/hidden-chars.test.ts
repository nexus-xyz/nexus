import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { showHidden } from "./hidden-chars";

describe("hidden characters, as the desktop writes them out", () => {
  const fixture: Array<{ name: string; text: string; shown: string }> =
    JSON.parse(readFileSync(new URL("../../../crates/nexus-session-types/fixtures/hidden_chars.json", import.meta.url), "utf8"));

  it.each(fixture)("$name", ({ text, shown }) => {
    expect(showHidden(text)).toBe(shown);
  });
});
