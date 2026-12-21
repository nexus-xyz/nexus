import { describe, expect, it } from "vitest";
import type { ReferralProgram } from "./api";
import { missionRows, missionsCount, missionsDiscountText, programProgress, programTerms, referralProgram, referredMissionsText } from "./referral-program";

const tier1: ReferralProgram = {
  tier: 1,
  foundingUser: true,
  missions: 5,
  invitee: { plan: "plus", interval: "month", discountPercent: 50 },
  referrer: { creditUsdPerInvitee: 1.5, creditExpiresDays: 60, plan: "plus", freeMonthEvery: 3 },
  creditEarnedUsd: 4.5,
  pendingPayers: 1,
  confirmedPayers: 2,
  towardNextFreeMonth: 2,
  freeMonthsEarned: 0,
};

describe("referralProgram", () => {
  it("reads the Gateway's program", () => {
    expect(referralProgram({ program: tier1 })).toBe(tier1);
  });

  it("shows no offer on an older Gateway, a paused program or a program it cannot read", () => {
    expect(referralProgram({}), "an older Gateway sends no program").toBeNull();
    expect(referralProgram({ program: tier1, enabled: false })).toBeNull();
    expect(referralProgram({ program: { ...tier1, invitee: { ...tier1.invitee, discountPercent: 0 } } })).toBeNull();
    expect(referralProgram({ program: { ...tier1, referrer: { ...tier1.referrer, freeMonthEvery: 0 } } })).toBeNull();
    expect(referralProgram({ program: { tier: 1 } as ReferralProgram })).toBeNull();
  });
});

describe("programTerms", () => {
  it("states each fact with the Gateway's amounts and nothing at sign-up", () => {
    const terms = programTerms(tier1);
    expect(terms.tier).toBe("Founding User · tier 1");
    expect(terms.invitee).toBe("They get 50% off their first month of Plus after they finish 5 missions.");
    expect(terms.credit).toBe("You get $1.50 of promotional credit for each person who finishes the missions. It expires after 60 days.");
    expect(terms.freeMonth).toBe("You get a free month of Plus for every 3 people who become paying customers.");
    const tier3 = programTerms({ ...tier1, tier: 3, foundingUser: false, invitee: { ...tier1.invitee, discountPercent: 15 }, referrer: { ...tier1.referrer, creditUsdPerInvitee: 0.5, freeMonthEvery: 5 } });
    expect([tier3.tier, tier3.invitee, tier3.credit, tier3.freeMonth].join(" ")).toMatch(/^Tier 3 .*15% off.*\$0\.50 .*every 5 people/);
  });

  it("on the phone, names no payment condition", () => {
    expect(programTerms(tier1, true).freeMonth).toBe("You get a free month of Plus for every 3 people who qualify.");
  });
});

describe("programProgress", () => {
  it("shows the credit earned and the next free month as 2 of 3", () => {
    expect(programProgress(tier1)).toEqual({ creditEarned: "$4.50", nextFreeMonth: "2 of 3", freeMonthsEarned: 0 });
    const missing = { ...tier1 } as Partial<ReferralProgram>;
    delete missing.creditEarnedUsd;
    delete missing.towardNextFreeMonth;
    expect(programProgress(missing as ReferralProgram)).toMatchObject({ creditEarned: "$0", nextFreeMonth: "0 of 3" });
  });
});

describe("referredMissionsText", () => {
  it("counts a person's missions, and says nothing without a program or a count", () => {
    expect(referredMissionsText({ missionsDone: 3, missionsComplete: false }, tier1)).toBe("3 of 5 missions");
    expect(referredMissionsText({ missionsDone: 5, missionsComplete: true }, tier1)).toBe("Missions done");
    expect(referredMissionsText({}, tier1), "an older Gateway").toBeNull();
    expect(referredMissionsText({ missionsDone: 3 }, null)).toBeNull();
  });
});

describe("missions", () => {
  const list = {
    missions: [
      { key: "real_task", done: true, achievedAt: "2026-12-20T10:00:00.000Z" },
      { key: "five_sessions", done: false },
      { key: "a_newer_mission", done: false },
    ],
    done: 1,
    total: 5,
    referral: { discountPercent: 50, unlocked: false, used: false },
  };

  it("names the missions it knows and leaves out a newer Gateway's", () => {
    expect(missionRows(list)).toEqual([
      { key: "real_task", label: "Finish a real task with an agent", done: true },
      { key: "five_sessions", label: "Run five agent sessions on three different days", done: false },
    ]);
    expect(missionsCount(list)).toBe("1 of 5 done");
  });

  it("says what the missions unlock only for a person who joined through a person's link", () => {
    expect(missionsDiscountText(list)).toBe("Finish all 5 missions to unlock 50% off your first month of Plus.");
    expect(missionsDiscountText({ ...list, referral: { discountPercent: 50, unlocked: true, used: false } })).toBe("You unlocked 50% off your first month of Plus.");
    expect(missionsDiscountText({ ...list, referral: { discountPercent: 50, unlocked: true, used: true } })).toBe("You used your 50% off your first month of Plus.");
    expect(missionsDiscountText({ total: 5 })).toBeNull();
  });
});
