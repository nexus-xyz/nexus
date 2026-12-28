// Plays every scenario through the real client, over each transport, against the in-memory fake server.
import { describe, it } from "vitest";
import { run } from "../conformance";
import { scenarios } from "../scenarios";
import { ClientTarget } from "./client-target";
import { WIRES } from "./wires";

describe.each(WIRES)("over a %s", (_, wire) => {
  it.each(scenarios.map((scenario) => [scenario.name, scenario] as const))("%s", async (_name, scenario) => {
    const target = new ClientTarget(wire());
    try {
      await run(scenario, target);
    } finally {
      target.stop();
    }
  });
});
