import { describe, expect, it } from "vitest";
import { agentName, costText } from "./code-sessions";

describe("a session's words", () => {
  it("names every agent for people, and keeps an id it does not know", () => {
    expect(["claude", "nexus", "antigravity", "opencode", "grok", "future-agent"].map(agentName))
      .toEqual(["Claude Code", "Nexus", "Antigravity", "OpenCode", "Grok", "future-agent"]);
    expect(agentName(null)).toBeNull();
  });

  it("writes money as the rest of the app does, and nothing for none", () => {
    expect(costText("1.5")).toBe("$1.50");
    expect(costText("0")).toBeNull();
    expect(costText("nope")).toBeNull();
  });
});
