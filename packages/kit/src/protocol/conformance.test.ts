// Plays every scenario in crates/nexus-protocol/conformance against the in-memory fake server. The Rust fake
// (crates/nexus-protocol-fake) plays the same files.
import { expect, it } from "vitest";
import { run } from "./conformance";
import { FakeServer } from "./fake-server";
import { scenarios } from "./scenarios";

it("finds the scenarios", () => {
  expect(scenarios.length).toBeGreaterThanOrEqual(44);
});

for (const scenario of scenarios) {
  it(scenario.name, () => run(scenario, new FakeServer()));
}
