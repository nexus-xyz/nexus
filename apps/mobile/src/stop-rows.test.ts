import type { SessionEvent } from "@nexus/kit";
import type { OpenedEvent } from "@nexus/kit/synced-sessions";
import { describe, expect, it } from "vitest";
import { continueShown, limitRow, limitStopOf, resetsSoon } from "./stop-rows";

const UTC = "UTC";
const now = Date.parse("2026-12-31T19:50:00Z");
const at11 = Date.parse("2026-12-31T23:00:00Z");
const tomorrow9 = Date.parse("2027-01-01T09:00:00Z");
const failed: SessionEvent[] = [{ kind: "user", text: "Audit it" }, { kind: "turnStart" }, { kind: "turnEnd", status: "error", error: "You've hit your limit" }];
const row = (stop: Parameters<typeof limitRow>[0], events = failed, running = false) => limitRow(stop, { agent: "claude", running, events, now, timeZone: UTC });

describe("limitRow", () => {
  it("says when the session goes on by itself, and offers to turn that off", () => {
    expect(row({ resetsAt: at11, scheduled: true, credits: false })).toEqual({
      text: "Claude plan used up. Continues at 11:00 PM.",
      continueNow: true,
      atReset: { label: "Don't continue at reset", on: false },
    });
  });

  it("says when the plan resets, and offers to go on then", () => {
    expect(row({ resetsAt: tomorrow9, scheduled: false, credits: false })).toEqual({
      text: "Claude plan used up. Resets tomorrow at 9:00 AM.",
      continueNow: true,
      atReset: { label: "Continue at reset", on: true },
    });
  });

  it("has only Continue now when nobody knows the reset time", () => {
    expect(row({ resetsAt: null, scheduled: false, credits: false })).toEqual({ text: "Claude plan used up.", continueNow: true });
  });

  it("offers no Continue now while only paid credits could go on before the reset", () => {
    expect(row({ resetsAt: at11, scheduled: true, credits: true })?.continueNow).toBe(false);
    // The last answer was whole: only what the person sends next waits, so nothing continues by itself.
    const done: SessionEvent[] = [{ kind: "turnStart" }, { kind: "turnEnd", status: "completed" }];
    expect(row({ resetsAt: at11, scheduled: true, credits: true }, done)).toEqual({ text: "Claude plan used up. Resets at 11:00 PM.", continueNow: false });
  });

  it("shows nothing while a turn runs, or with no stop", () => {
    expect(row({ resetsAt: at11, scheduled: true, credits: false }, failed, true)).toBeUndefined();
    expect(row(undefined)).toBeUndefined();
  });

  it("names the plan of Codex, and of an agent it does not know", () => {
    expect(limitRow({ resetsAt: null, scheduled: false, credits: false }, { agent: "codex", running: false, events: [], now })?.text).toBe("ChatGPT plan used up.");
  });
});

describe("resetsSoon", () => {
  it("names the day only when it is not today", () => {
    expect(resetsSoon(at11, now, UTC)).toBe("at 11:00 PM");
    expect(resetsSoon(tomorrow9, now, UTC)).toBe("tomorrow at 9:00 AM");
    expect(resetsSoon(Date.parse("2027-01-03T09:00:00Z"), now, UTC)).toBe("Sun at 9:00 AM");
    expect(resetsSoon(Date.parse("2027-01-20T09:00:00Z"), now, UTC)).toBe("Jan 20 at 9:00 AM");
  });
});

describe("limitStopOf", () => {
  const open = (seq: number, limited?: { resetsAt: number | null; scheduled: boolean; credits: boolean }): OpenedEvent =>
    ({ state: "open", seq, at: seq, thread: { localId: "t", title: "", projectName: "", projectPath: "", ...(limited ? { limited } : {}) }, event: { kind: "notice" } });

  it("reads the stop sealed with the newest event, in any order", () => {
    const stop = { resetsAt: at11, scheduled: false, credits: false };
    expect(limitStopOf([open(2, stop), open(1), { state: "no-key", seq: 3, at: 3 }])).toEqual(stop);
    // A message since cleared it.
    expect(limitStopOf([open(1, stop), open(2)])).toBeUndefined();
  });
});

describe("continueShown", () => {
  const stopped: SessionEvent[] = [{ kind: "user", text: "Go" }, { kind: "turnStart" }, { kind: "turnEnd", status: "interrupted" }];

  it("shows after an interrupted turn until the person writes again", () => {
    expect(continueShown(stopped, false, false)).toBe(true);
    expect(continueShown([...stopped, { kind: "notice", text: "later" }], false, false)).toBe(true);
    expect(continueShown([...stopped, { kind: "user", text: "next" }], false, false)).toBe(false);
  });

  it("gives way to a running turn and to the limit row, and ignores other endings", () => {
    expect(continueShown(stopped, true, false)).toBe(false);
    expect(continueShown(stopped, false, true)).toBe(false);
    expect(continueShown(failed, false, false)).toBe(false);
  });
});
