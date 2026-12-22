// Plays the view models' limit fixtures, as crates/nexus-view-models/tests/limit.rs does.
import { describe, expect, it } from "vitest";

import limits from "../../../../crates/nexus-view-models/fixtures/limit.json";
import { limitBar, limitText } from "./limit";

describe("the usage limit's bar", () => {
  for (const { name, row, when, expect: wanted } of limits.cases) {
    it(name, () => {
      const bar = limitBar({ state: "running", archived: false, busy: false, openPrompts: 0, ...row });
      const shown = bar ? { text: limitText(bar, when ?? ""), atReset: bar.atReset ?? null } : null;
      expect(shown).toEqual(wanted);
    });
  }
});
