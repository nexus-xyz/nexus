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

  it("names an organization's policy and who can change it", () => {
    expect(shownError(new CoreError(403, "forbidden", "web_session_viewer_off"))).toBe("Your organization turned off viewing sessions in a browser. An org admin can change it.");
  });

  it("shows anything else as written, and the fallback for no words", () => {
    expect(shownError(new Error("The computer is offline."))).toBe("The computer is offline.");
    expect(shownError("Not found")).toBe("Not found");
    expect(shownError(new Error(""))).toBe("Something went wrong. Try again.");
    expect(shownError(undefined, "Could not reach Cloud sessions.")).toBe("Could not reach Cloud sessions.");
  });
});
