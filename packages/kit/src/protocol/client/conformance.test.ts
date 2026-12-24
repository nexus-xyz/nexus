// Plays the scenarios through the real client, over each transport, against the in-memory fake server.
import { describe, expect, it } from "vitest";
import { run, type Scenario } from "../conformance";
import { scenarios } from "../scenarios";
import { ClientTarget } from "./client-target";
import { WIRES } from "./wires";

/**
 * The scenarios the client cannot play yet: they need a subscription it does not offer, or work that an app does for
 * the agent. Take a name out when it does. The Rust client has the same list, in its tests' support module.
 */
const NOT_YET = [
  "session-list",
  "account",
  "session-details",
  "nested-sessions",
  "computer-offline",
  "watch-projects",
  "clone-project",
  "terminal-shell",
  "terminal-resume",
  "terminal-kept-bytes",
  "terminal-lagged",
  "terminal-exit",
  "terminal-shared-command",
  "tools-list",
  "ui-prompt",
  "ui-ends",
  "ui-who-answers",
  "workspace-watch-changes",
  "workspace-shared-repository",
  "workspace-shared-no-repository",
  "workspace-owner-only",
];

function needsMore({ needs, steps }: Scenario): boolean {
  if (needs?.includes("tools")) return true;
  const calls = steps.map((step) => ("send" in step ? String(step.send.call ?? "") : ""));
  return calls.some((call) => call.startsWith("watch") && call !== "watchSession");
}

it("plays every scenario but those that need what the client lacks", () => {
  expect(scenarios.filter(needsMore).map(({ name }) => name)).toEqual(NOT_YET);
});

const played = scenarios.filter((scenario) => !needsMore(scenario));

describe.each(WIRES)("over a %s", (_, wire) => {
  it.each(played.map((scenario) => [scenario.name, scenario] as const))("%s", async (_name, scenario) => {
    const target = new ClientTarget(wire());
    try {
      await run(scenario, target);
    } finally {
      target.stop();
    }
  });
});
