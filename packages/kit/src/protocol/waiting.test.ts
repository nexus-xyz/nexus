// Plays the view models' Resume fixtures, as crates/nexus-view-models/tests/waiting.rs does.
import { describe, expect, it } from "vitest";

import file from "../../../../crates/nexus-view-models/fixtures/waiting.json";
import { goesWithResume, resume } from "./waiting";

describe("Resume", () => {
  for (const { name, held, heldBy, goes, working, limited, expect: wanted } of file.cases) {
    const waiting = held.map((held, at) => ({ held, heldBy: heldBy?.[at] }));
    it(name, () => {
      expect(resume(waiting, working ?? false, limited ?? false) ?? null).toBe(wanted);
      if (goes) expect(waiting.map(goesWithResume)).toEqual(goes);
      else expect(resume(held, working ?? false, limited ?? false) ?? null).toBe(wanted);
    });
  }
});
