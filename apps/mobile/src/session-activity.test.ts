import type { OpenedEvent } from "@nexus/kit/synced-sessions";
import { describe, expect, it } from "vitest";
import { activityText, turnStartedAt } from "./session-activity";

describe("when the current turn started", () => {
  const open = (seq: number, at: number, kind: string): OpenedEvent => ({ state: "open", seq, at, thread: {} as never, event: { kind } });
  it("is the latest turn's start, and none once you wrote again", () => {
    expect(turnStartedAt([open(1, 10, "user"), open(2, 20, "turnStart"), open(3, 30, "text")])).toBe(20);
    expect(turnStartedAt([open(1, 10, "turnStart"), open(2, 40, "user")])).toBeNull();
    expect(turnStartedAt([{ state: "no-key", seq: 1, at: 5 }])).toBeNull();
  });
});

describe("the activity line", () => {
  it("says Waiting for you over Working, and nothing at rest", () => {
    expect(activityText({ running: true, waiting: true, since: 0, now: 90_000 })).toBe("Waiting for you");
    expect(activityText({ running: false, waiting: true, since: null, now: 0 })).toBe("Waiting for you");
    expect(activityText({ running: true, waiting: false, since: 0, now: 83_000 })).toBe("Working 1m 23s");
    expect(activityText({ running: true, waiting: false, since: null, now: 0 })).toBe("Working");
    expect(activityText({ running: false, waiting: false, since: 0, now: 1 })).toBeNull();
  });
});
