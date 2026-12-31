import { CoreError } from "@nexus/kit";
import { describe, expect, it } from "vitest";
import { LIMIT_REACHED, UNAVAILABLE, shownError } from "./shown-error";

describe("an error as the phone shows it", () => {
  it("says a known limit as a fact, whatever Gateway wrote", () => {
    for (const code of ["budget_exceeded", "usage_limit_reached", "credit_exhausted", "subsidy_exhausted", "cloud_trial_limit"]) {
      expect(shownError(new CoreError(402, "Your budget is used. An owner can add credit in billing.", code)), code).toBe(LIMIT_REACHED);
    }
    expect(shownError({ code: "budget_exceeded", message: "Raise it in Billing" })).toBe(LIMIT_REACHED);
  });

  it("says what the free use does not cover, or not now, with no way to pay", () => {
    for (const [message, words] of [
      ["the Free plan pays for open models: pick deepseek-v4.1-flash or glm-5.3, or get a plan", "Free use covers open models."],
      ["this month's free amount is used: pick deepseek-v4.1-flash, which goes on slower, or wait until 2027-02-01", "This month's free use is used up."],
      ["full speed on the Free plan is paused for everybody until 2027-02-01: pick deepseek-v4.1-flash, which goes on slower", "Free use at full speed is paused for everyone."],
      ["the Free plan now runs one session at a time, and another one is running: try again when it finishes", "Free use now runs one session at a time"],
      ["today's free amount is used: it is back at 2027-01-02T00:00:00.000Z", "Today's free use is used up."],
      ["this conversation is too long for what is left of today's free amount: start a new one, or wait until 2027-01-02T00:00:00.000Z", "This conversation is too long for what's left of today's free use."],
    ] as const) {
      const shown = shownError(new CoreError(402, message, "subsidy_exhausted"));
      expect(shown).toContain(words);
      expect(shown).not.toMatch(/billing|credit|buy|top up|upgrade|\bplan|pricing|checkout|card/i);
    }
  });

  it("never shows words that send the person to pay", () => {
    for (const message of [
      "This organization is out of credits. An owner can add credit in billing.",
      "The usage limit is reached: change it in Billing (`nexus billing`).",
      "Buy more credits to keep going.",
      "Top up to continue.",
      "Upgrade your plan to use this model.",
      "See pricing.",
      "Finish checkout first.",
      "Add a card to continue.",
    ]) {
      const shown = shownError(new Error(message));
      expect(shown, message).not.toMatch(/billing|credit|buy|top up|upgrade|plan|pricing|checkout|card/i);
      expect([LIMIT_REACHED, UNAVAILABLE], message).toContain(shown);
    }
    expect(shownError(new Error("This organization is out of credits. An owner can add credit in billing."))).toBe(LIMIT_REACHED);
    expect(shownError(new Error("Add a card to continue."))).toBe(UNAVAILABLE);
  });

  it("reads a used-up Nexus usage the way the chat does", () => {
    expect(shownError(new CoreError(402, "Only $0.00 of the Nexus credits is left; buy more in Billing.", "payment_required"))).toBe(LIMIT_REACHED);
    expect(shownError(new CoreError(402, "The card payment failed. Update the card in Billing.", "payment_failed"))).toBe(UNAVAILABLE);
  });

  it("shows anything else as written, and the fallback for no words", () => {
    expect(shownError(new Error("The computer is offline."))).toBe("The computer is offline.");
    expect(shownError("Not found")).toBe("Not found");
    expect(shownError(new Error(""))).toBe("Something went wrong. Try again.");
    expect(shownError(undefined, "Could not reach Cloud sessions.")).toBe("Could not reach Cloud sessions.");
  });
});
