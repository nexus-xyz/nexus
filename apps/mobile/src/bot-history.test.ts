import type { Bot, BotTrigger, RunCard } from "@nexus/kit";
import { describe, expect, it } from "vitest";
import { cost, historyDetail, outcome, took, when, wokeBy } from "./bot-history";
import { triggerTitle } from "./bot-triggers";

const bot: Pick<Bot, "paused" | "pausedReason"> = { paused: false };
const card = (fields: Partial<RunCard>): RunCard => ({
  id: "r", botId: "bot", status: "done", attempt: 1, readOnly: false, spendMicros: 0, queuedAt: "2026-12-23T11:00:00Z", sessions: [], ...fields,
});
const nightly: BotTrigger = { id: "t1", botId: "bot", kind: "time", enabled: true, prompt: "check CI", schedule: { everySeconds: 3600, timezone: "UTC" }, rest: {} };
const local = (...parts: [number, number, number, number, number]) => new Date(...parts).getTime();

describe("wokeBy", () => {
  it("names the run's trigger when the bot still has it, else the run's source", () => {
    expect(wokeBy({ triggerId: "t1", source: "time" }, [nightly])).toBe(triggerTitle(nightly));
    expect(wokeBy({ triggerId: "gone", source: "time" }, [nightly])).toBe("Schedule");
    expect(wokeBy({ triggerId: "gone" }, undefined)).toBe("A trigger");
  });

  it("quotes the message that woke it before its source", () => {
    expect(wokeBy({ message: "fix the build", source: "chat" }, [])).toBe("“fix the build”");
    expect(wokeBy({ source: "chat" }, [])).toBe("A message");
  });
});

describe("outcome", () => {
  const now = Date.parse("2026-12-23T11:00:10Z");

  it("puts the run's own outcome line first", () => {
    expect(outcome(bot, card({ status: "failed", outcomeLine: "Tests still fail" }), [], now)).toBe("Tests still fail");
  });

  it("says why a run waits, and what a live run does", () => {
    const queued = card({ status: "queued" });
    expect(outcome({ paused: true, pausedReason: "owner" }, queued, [queued], now)).toBe("The bot is paused");
    expect(outcome(bot, queued, [queued], now)).toBe("Waiting to start");
    expect(outcome(bot, card({ status: "running", startedAt: "2026-12-23T11:00:05Z" }), [], now)).toBe("Working…");
  });
});

describe("took", () => {
  it("is nothing before the start, the time so far while it runs, and start to end after", () => {
    const now = Date.parse("2026-12-23T11:10:00Z");
    expect(took({}, now)).toBeUndefined();
    expect(took({ startedAt: "2026-12-23T11:07:00Z" }, now)).toBe("3 min");
    expect(took({ startedAt: "2026-12-23T10:00:00Z", endedAt: "2026-12-23T11:05:00Z" }, now)).toBe("1 h 5 min");
  });
});

describe("cost", () => {
  it("hides nothing spent and rounds under a cent up to a word", () => {
    expect(cost(0)).toBeUndefined();
    expect(cost(4_000)).toBe("<$0.01");
    expect(cost(90_000)).toBe("$0.09");
  });
});

describe("when", () => {
  const now = local(2026, 0, 1, 12, 0);
  const iso = (...parts: [number, number, number, number, number]) => new Date(local(...parts)).toISOString();
  // Intl puts a narrow no-break space before AM and PM.
  const plain = (text: string) => text.replace(/\s/g, " ");

  it("says today and yesterday across a year's end, then the day and date", () => {
    expect(plain(when(iso(2026, 0, 1, 9, 5), now, "en-US"))).toBe("Today, 9:05 AM");
    expect(plain(when(iso(2025, 11, 31, 18, 21), now, "en-US"))).toBe("Yesterday, 6:21 PM");
    expect(plain(when(iso(2025, 11, 16, 17, 12), now, "en-US"))).toBe("Tue, Dec 16, 5:12 PM");
    expect(when("not a time", now)).toBe("");
  });

  it("follows the locale's clock", () => {
    expect(when(iso(2025, 11, 31, 18, 21), now, "en-GB")).toBe("Yesterday, 18:21");
  });
});

describe("historyDetail", () => {
  it("leaves out what a run that never started does not have", () => {
    const now = local(2026, 0, 1, 12, 0);
    const queued = card({ status: "queued", queuedAt: new Date(local(2026, 0, 1, 11, 0)).toISOString(), source: "manual" });
    expect(historyDetail(queued, [], now)).toMatch(/^Today, .+ · Run now$/);
  });
});
