import { describe, expect, it } from "vitest";
import { said, type SaidCard } from "./bot-said";

const QUEUED_AT = "2026-12-15T10:00:00Z";
const QUEUED_MS = 1_797_328_800_000;
const MINUTE = 60_000;
const at = (minutes: number) => QUEUED_MS + minutes * MINUTE;

const awake = { paused: false, pausedReason: null };
const held = (pausedReason: string | null) => ({ paused: true, pausedReason });

function card(fields: Partial<SaidCard> = {}): SaidCard {
  return { status: "queued", outcomeLine: null, queuedAt: QUEUED_AT, startedAt: null, message: "hi", ...fields };
}

function alone(bot: { paused: boolean; pausedReason: string | null }, run: SaidCard, nowMs: number) {
  return said(bot, run, [run], nowMs);
}

describe("said", () => {
  it("says needs your decision and an empty line when there is no outcome", () => {
    expect(alone(awake, card({ status: "needs_decision", outcomeLine: null }), at(1))).toEqual({
      word: "Needs your decision",
      line: null,
    });
  });

  it("keeps the outcome line when the run needs a decision", () => {
    expect(alone(awake, card({ status: "needs_decision", outcomeLine: "Pick a plan of work" }), at(1))).toEqual({
      word: "Needs your decision",
      line: "Pick a plan of work",
    });
  });

  it("lets an empty outcome string replace a null state line", () => {
    expect(alone(awake, card({ status: "needs_decision", outcomeLine: "" }), at(1))).toEqual({
      word: "Needs your decision",
      line: "",
    });
  });

  it("says a hand pause can be resumed", () => {
    for (const reason of ["owner", "admin"]) {
      expect(alone(held(reason), card(), at(60)), reason).toEqual({
        word: "On hold",
        line: "The bot is paused. Resume it to start this.",
      });
    }
  });

  it("says any other pause waits, with no resume", () => {
    for (const reason of ["kill_switch", "owner_left", "source_removed", "unknown", null]) {
      const line = alone(held(reason), card(), at(60));
      expect(line.word, String(reason)).toBe("On hold");
      expect(line.line, String(reason)).toBe("The bot is paused. This waits until the pause ends.");
      expect(line.line, String(reason)).not.toContain("Resume");
    }
  });

  it("leaves a queued run when the pause flag is off", () => {
    expect(alone({ paused: false, pausedReason: "owner" }, card(), at(0)).word).toBe("Queued");
  });

  it("lets a quota pause start a run that is already queued", () => {
    expect(alone(held("quota"), card(), at(0)).word).toBe("Queued");
    const overdue = alone(held("quota"), card(), at(60));
    expect(overdue.word).toBe("Not started");
    expect(overdue.line).toContain("for 1 hour.");
  });

  it("keeps a hand pause ahead of a running card", () => {
    const next = card();
    const running = card({ status: "running" });
    expect(said(held("owner"), next, [next, running], at(60)).word).toBe("On hold");
  });

  it("waits when another card is running and the bot is not held", () => {
    const next = card();
    const running = card({ status: "running" });
    expect(said(awake, next, [next, running], at(60))).toEqual({
      word: "Waiting",
      line: "It starts when the current run ends.",
    });
  });

  it("says a short queue starts soon, and an unreadable or backward clock is no wait", () => {
    expect(alone(awake, card(), at(0)).word).toBe("Queued");
    expect(alone(awake, card(), at(1)).word).toBe("Queued");
    expect(alone(awake, card(), at(0)).line).toBe("It starts soon.");
    expect(alone(awake, card(), at(-5)).word).toBe("Queued");
    expect(alone(awake, card({ queuedAt: "soon" }), at(60)).word).toBe("Queued");
  });

  it("reads the clock digits and ignores a zone suffix", () => {
    expect(alone(awake, card({ queuedAt: "2026-12-15T10:00:00+05:00" }), QUEUED_MS).word).toBe("Queued");
    expect(alone(awake, card({ queuedAt: "2026-12-15T10" }), QUEUED_MS).word).toBe("Not started");
  });

  it("names the wait in whole minutes, hours, or days", () => {
    const waits: [number, string][] = [
      [2, "2 minutes"],
      [119, "1 hour"],
      [300, "5 hours"],
      [1440, "1 day"],
      [2880, "2 days"],
    ];
    for (const [minutes, phrase] of waits) {
      const line = alone(awake, card(), at(minutes));
      expect(line.word, phrase).toBe("Not started");
      expect(line.line, phrase).toBe(
        `Nothing has started it for ${phrase}. It is still in line, so you don't need to send it again.`,
      );
    }
  });

  it("says a running run is working", () => {
    expect(alone(awake, card({ status: "running" }), at(1))).toEqual({
      word: "Working\u2026",
      line: "It is working on it.",
    });
  });

  it("says done with a null line, or with the outcome", () => {
    expect(alone(awake, card({ status: "done", outcomeLine: null }), at(1))).toEqual({ word: "Done", line: null });
    expect(alone(awake, card({ status: "done", outcomeLine: "opened 2 pull requests" }), at(1))).toEqual({
      word: "Done",
      line: "opened 2 pull requests",
    });
  });

  it("says failed at exactly six hours, and not started one second later", () => {
    expect(alone(awake, card({ status: "failed", startedAt: "2026-12-15T16:00:00Z" }), at(999)).word).toBe("Failed");
    expect(alone(awake, card({ status: "failed", startedAt: "2026-12-15T16:00:01Z" }), at(999))).toEqual({
      word: "Not started",
      line: "It waited more than 6 hours, so it did not run. Send the message again to retry.",
    });
  });

  it("adds the retry sentence when a failed or expired run has a message", () => {
    for (const status of ["failed", "expired"]) {
      const withMessage = alone(awake, card({ status, message: "hi" }), at(1));
      expect(withMessage.line, status).toBe("It stopped before it could answer. Send the message again to retry.");
      const trigger = alone(awake, card({ status, message: null }), at(1));
      expect(trigger.line, status).toBe("It stopped before it could answer.");
      expect(trigger.line, status).not.toContain("Send");
    }
  });

  it("lets an outcome line replace the retry sentence", () => {
    expect(alone(awake, card({ status: "failed", outcomeLine: "the build broke", message: "hi" }), at(1)).line).toBe(
      "the build broke",
    );
  });

  it("says cancelled and unknown with a null line", () => {
    expect(alone(awake, card({ status: "cancelled" }), at(1))).toEqual({ word: "Cancelled", line: null });
    expect(alone(awake, card({ status: "sleeping" }), at(1))).toEqual({ word: "Unknown state", line: null });
  });

  it("leaves a line unchanged when it contains a banned word", () => {
    for (const line of ["pay", "card", "Billing", "credits", "upgrade"]) {
      expect(alone(awake, card({ status: "needs_decision", outcomeLine: line }), at(1)), line).toEqual({
        word: "Needs your decision",
        line,
      });
    }
  });
});
