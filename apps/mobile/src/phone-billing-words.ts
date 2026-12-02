import { PAY_NOTICE_TITLE, type AfterTheFactNotice } from "@nexus/kit";

// The phone's words where the kit's, shared with the desktop and the web, tell an owner to pay, set up paying or fix
// a card. The phone says the fact with no action, the same in every storefront (App Review 3.1.1 and 5.6).

const TITLES: Readonly<Record<string, string>> = {
  [PAY_NOTICE_TITLE.billing_off]: "Models Nexus runs are off for this organization",
  [PAY_NOTICE_TITLE.card_needs_confirming]: "A payment is waiting for the bank's confirmation",
};

/** A notice's title as the phone says it: the kit's, unless the kit's asks for a payment. */
export const phoneTitle = (title: string): string => TITLES[title] ?? title;

const NOTHING_RUNS = "Nothing else runs on the card";

/**
 * An after-the-fact charge notice as the phone says it: the kit's, without "An owner fixes the card…", "…until an
 * owner adds another card" or "An owner confirms the charge on the bank's page". No final period, as the kit's.
 */
export function phoneChargeNotice(notice: AfterTheFactNotice | null): AfterTheFactNotice | null {
  if (!notice) return null;
  // A problem that stops no calls is the final charge's: paying after the fact is off (kit's `afterTheFactNotice`).
  const final = !notice.stopsCalls;
  switch (notice.phase) {
    case "failed":
      return final ? { ...notice, body: NOTHING_RUNS } : notice;
    case "needs_confirmation":
      return final ? { ...notice, body: `${NOTHING_RUNS}. The charge is waiting for the bank's confirmation` } : notice;
    case "disputed":
      return { ...notice, body: final ? NOTHING_RUNS : "Nexus-run AI the card pays is paused while a card payment is disputed. Credits and your own keys still work" };
    default:
      return notice;
  }
}
