// Plays the view models' Resume fixtures, as crates/nexus-view-models/tests/waiting.rs does.
import { describe, expect, it } from "vitest";

import file from "../../../../crates/nexus-view-models/fixtures/waiting.json";
import { resume } from "./waiting";

describe("Resume", () => {
  for (const { name, held, working, limited, expect: wanted } of file.cases) {
    it(name, () => expect(resume(held, working ?? false, limited ?? false) ?? null).toBe(wanted));
  }
});
