// Plays every scenario in crates/nexus-protocol/conformance against the in-memory fake server. The Rust fake
// (crates/nexus-protocol-fake) plays the same files.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, it } from "vitest";
import { run, type Scenario } from "./conformance";
import { FakeServer } from "./fake-server";

const DIR = fileURLToPath(new URL("../../../../crates/nexus-protocol/conformance/", import.meta.url));

function files(dir: string): string[] {
  return readdirSync(dir)
    .sort()
    .flatMap((name) => {
      const path = join(dir, name);
      if (statSync(path).isDirectory()) return files(path);
      return name.endsWith(".json") ? [path] : [];
    });
}

const scenarios = files(DIR).map((path) => JSON.parse(readFileSync(path, "utf8")) as Scenario);

it("finds the scenarios", () => {
  expect(scenarios.length).toBeGreaterThanOrEqual(15);
});

for (const scenario of scenarios) {
  it(scenario.name, () => run(scenario, new FakeServer()));
}
