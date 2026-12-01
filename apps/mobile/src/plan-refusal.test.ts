import { describe, expect, it } from "vitest";
import { PAYMENT_REFUSAL, refusalWords } from "./plan";

describe("an Assistant refusal's words", () => {
  it("replaces words that send the person to pay", () => {
    for (const detail of [
      "Your Nexus credits ran out: buy more in Billing (`nexus billing`).",
      "An owner raises the limit or buys credits in Billing.",
      "The card was declined. An owner adds another card in Billing.",
      "Pick a plan to keep going.",
      "The invoice for October is unpaid.",
    ]) {
      expect(refusalWords(detail), detail).toBe(PAYMENT_REFUSAL);
    }
  });

  it("keeps other refusals as the agent said them", () => {
    const policy = "Your organization's policy doesn't allow sending email to people outside it.";
    expect(refusalWords(policy)).toBe(policy);
  });

  it("says no way to pay in its own words", () => {
    expect(PAYMENT_REFUSAL).not.toMatch(/\b(?:buy|add a card|pick a plan|pay it|upgrade)\b/i);
  });
});
