import { CoreError } from "@nexus/kit";
import type { BotRunCard } from "@nexus/kit";
import { describe, expect, it } from "vitest";
import { botPausedLine, pauseByHand, botsErrorLine, botsUnavailable, keepMark, openRun, rowMark, sentRun } from "./bot-open";
import { said } from "./bot-said";
import { shownError } from "./shown-error";

const QUEUED_AT = "2026-12-15T10:00:00Z";
const QUEUED_MS = 1_797_328_800_000;
const awake = { paused: false, pausedReason: null };

function run(fields: Pick<BotRunCard, "id" | "status"> & Partial<BotRunCard>): BotRunCard {
  return { outcomeLine: null, queuedAt: QUEUED_AT, startedAt: null, message: null, ...fields };
}

describe("one open run", () => {
  it("picks the first card of a newest-first session", () => {
    const open = openRun(
      awake,
      [run({ id: "new", status: "needs_decision", message: "Watch the build" }), run({ id: "old", status: "done" })],
      QUEUED_MS,
    );
    expect(open?.card.id).toBe("new");
    expect(open?.waking).toBe("Watch the build");
    expect(open?.words).toEqual({ word: "Needs your decision", line: null });
  });

  it("has no waking line and no words when the session has no card", () => {
    expect(openRun(awake, [], QUEUED_MS)).toBeNull();
  });

  it("still reads said when the open card has no waking message", () => {
    const open = openRun(awake, [run({ id: "quiet", status: "done" })], QUEUED_MS);
    expect(open?.waking).toBeNull();
    expect(open?.words).toEqual({ word: "Done", line: null });
  });

  it("reads a queued open run against the rest of the chat", () => {
    const open = openRun(
      awake,
      [run({ id: "next", status: "queued" }), run({ id: "current", status: "running" })],
      QUEUED_MS,
    );
    expect(open?.words.word).toBe("Waiting");
  });

  it("replaces the open card with only the card Send returns", () => {
    const returned = run({ id: "reply", status: "queued", message: "thanks" });
    const running = run({ id: "current", status: "running" });
    const open = sentRun(awake, returned, QUEUED_MS);
    expect(open.card).toBe(returned);
    expect(open.waking).toBe("thanks");
    expect(open.words).toEqual(said(awake, returned, [returned], QUEUED_MS));
    expect(open.words).not.toEqual(said(awake, returned, [running, returned], QUEUED_MS));
  });
});

describe("the row mark", () => {
  it("says Needs you when the newest run waits", () => {
    expect(rowMark([{ status: "needs_decision" }, { status: "queued" }])).toBe("Needs you");
  });

  it("sets no mark when the newest run is queued", () => {
    expect(rowMark([{ status: "queued" }, { status: "needs_decision" }])).toBeNull();
    expect(rowMark([])).toBeNull();
  });

  it("keeps Needs you after Send returns a queued card", () => {
    expect(keepMark("Needs you", { status: "queued" })).toBe("Needs you");
    expect(keepMark(null, { status: "needs_decision" })).toBeNull();
  });
});

describe("bots are not available yet", () => {
  it("returns that sentence and takes no arguments", () => {
    expect(botsUnavailable()).toBe("Bots are not available yet.");
    expect(botsUnavailable()).not.toMatch(/\d/);
    expect(botsUnavailable.length).toBe(0);
  });

  it("selects that sentence for a missing route, and shownError for any other status", () => {
    for (const status of [404, 405, 501]) {
      const error = new CoreError(status, `status ${status}`);
      expect(botsErrorLine(status, error), String(status)).toBe("Bots are not available yet.");
      expect(botsErrorLine(status, error), String(status)).not.toMatch(/\d/);
    }
    const down = new CoreError(500, "The computer is offline.");
    expect(botsErrorLine(500, down)).toBe(shownError(down));
    expect(botsErrorLine(500, down)).not.toBe("Bots are not available yet.");
  });
});

describe("a paused bot", () => {
  it("says it is paused in the phone's words when Send is refused with 409 bot_paused", () => {
    const refused = new CoreError(409, "the bot is paused: resume it first", "bot_paused");
    expect(botsErrorLine(409, refused)).toBe("This bot is paused.");
    expect(botsErrorLine(409, refused)).toMatch(/paused/);
    expect(botsErrorLine(409, refused)).not.toMatch(/resume/i);
  });

  it("uses the open bot's pause reason on 409 bot_paused: Resume only for a hand pause", () => {
    const refused = new CoreError(409, "the bot is paused: resume it first", "bot_paused");
    expect(botsErrorLine(409, refused, "owner")).toBe(botPausedLine("owner"));
    expect(botsErrorLine(409, refused, "admin")).toBe("This bot is paused. Resume it to send a message.");
    expect(botsErrorLine(409, refused, null)).toBe("This bot is paused. Resume it to send a message.");
    expect(botsErrorLine(409, refused, "quota")).toBe("This bot is paused. This waits until the pause ends.");
    expect(botsErrorLine(409, refused, "kill_switch")).not.toMatch(/resume/i);
  });

  it("ignores the pause reason for errors that are not bot_paused", () => {
    const other = new CoreError(409, "The bot changed.", "conflict");
    expect(botsErrorLine(409, other, "quota")).toBe(shownError(other));
    const missing = new CoreError(404, "not found");
    expect(botsErrorLine(404, missing, "owner")).toBe("Bots are not available yet.");
  });

  it("keeps the usual line for another 409", () => {
    const other = new CoreError(409, "The bot changed.", "conflict");
    expect(botsErrorLine(409, other)).toBe(shownError(other));
  });
});

describe("the paused line", () => {
  it("offers Resume for a hand pause, and says any other pause waits", () => {
    expect(botPausedLine()).toBe("This bot is paused. Resume it to send a message.");
    expect(botPausedLine("owner")).toBe("This bot is paused. Resume it to send a message.");
    expect(botPausedLine("admin")).toBe("This bot is paused. Resume it to send a message.");
    expect(botPausedLine("quota")).toBe("This bot is paused. This waits until the pause ends.");
    expect(botPausedLine("kill_switch")).not.toMatch(/Resume/);
  });

  it("never sends the person to Nexus desktop", () => {
    for (const reason of [undefined, null, "owner", "admin", "quota", "kill_switch", "owner_left", "source_removed"]) {
      expect(botPausedLine(reason), String(reason)).not.toMatch(/desktop/i);
    }
  });

  it("lets Resume lift only a pause set by hand", () => {
    expect(pauseByHand("owner")).toBe(true);
    expect(pauseByHand("admin")).toBe(true);
    for (const reason of [null, undefined, "quota", "kill_switch", "owner_left", "source_removed", "holiday"]) {
      expect(pauseByHand(reason), String(reason)).toBe(false);
    }
  });
});
