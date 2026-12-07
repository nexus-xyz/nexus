import { afterTheFactNotice, PAY_NOTICE_TITLE, type AfterTheFact } from "@nexus/kit";
import { describe, expect, it } from "vitest";
import { phoneChargeNotice, phoneTitle } from "./phone-billing-words";

const after = (over: Partial<AfterTheFact>): AfterTheFact => ({
  enabled: true,
  limitUsd: "100.000000",
  monthSpentUsd: "12.000000",
  reservedUsd: "0",
  leftUsd: "88.000000",
  owedUsd: "12.000000",
  unpaidUsd: "12.000000",
  thresholdUsd: "10.000000",
  pending: false,
  failed: null,
  ...over,
});

const ACTION = /an owner|add|fix|confirm the charge|bank's page|pay as you go/i;

describe("the phone's billing words", () => {
  it("states a charge problem with no action for an owner, on or off", () => {
    for (const enabled of [true, false]) {
      for (const [phase, reason] of [["failed", "declined"], ["needs_confirmation", "authentication_required"], ["disputed", "disputed"]] as const) {
        const kit = afterTheFactNotice(after({ enabled, phase, failed: { reason, at: "2026-11-30T00:00:00Z" } }));
        const phone = phoneChargeNotice(kit);
        expect(phone?.phase, `${phase} ${enabled}`).toBe(phase);
        expect(phone?.title).toBe(kit?.title);
        expect(`${phone?.title}. ${phone?.body ?? ""}`, `${phase} ${enabled}`).not.toMatch(ACTION);
      }
    }
    expect(phoneChargeNotice(null)).toBeNull();
  });

  it("keeps a calm notice as the kit says it", () => {
    const charging = afterTheFactNotice(after({ phase: "charging", pending: true, chargeUsd: "12.000000" }));
    expect(phoneChargeNotice(charging)).toEqual(charging);
  });

  it("titles a notice without asking for a payment", () => {
    expect(phoneTitle(PAY_NOTICE_TITLE.billing_off)).toBe("Models Nexus runs are off for this organization");
    expect(phoneTitle(PAY_NOTICE_TITLE.card_needs_confirming)).toBe("A payment is waiting for the bank's confirmation");
    expect(phoneTitle(PAY_NOTICE_TITLE.charge_failed)).toBe(PAY_NOTICE_TITLE.charge_failed);
  });
});
