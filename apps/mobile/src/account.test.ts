import { describe, expect, it } from "vitest";
import { referralOffer, joinedLine, keyExpiry, keyLine, keysByPerson, referralLink, referredEmail } from "./account";

const NOW = Date.parse("2026-11-05T12:00:00Z");

describe("a key's expiry", () => {
  it("says never, a count of days inside a month, then the date, each as an expiry", () => {
    expect(keyExpiry(undefined, NOW)).toBe("Never expires");
    expect(keyExpiry("2026-11-11T12:00:00Z", NOW)).toBe("Expires in 6 days");
    expect(keyExpiry("2026-11-06T06:00:00Z", NOW)).toBe("Expires tomorrow");
    expect(keyExpiry("2027-02-01T12:00:00", NOW)).toBe("Expires 1 Feb 2027");
  });

  it("says when it expired, with the year only when it is another", () => {
    expect(keyExpiry("2026-10-01T12:00:00", NOW)).toBe("Expired 1 Oct");
    expect(keyExpiry("2025-10-01T12:00:00", NOW)).toBe("Expired 1 Oct 2025");
  });

  it("leads with the key's start", () => {
    expect(keyLine("nx_8f2k", undefined, NOW)).toBe("nx_8f2k… · Never expires");
  });
});

describe("everyone's keys", () => {
  const people = [
    { userId: "u_zoe", name: "Zoe" },
    { userId: "u_ana", email: "ana@acme.test" },
    { userId: "u_me", name: "Me" },
  ];

  it("groups by person, yours first as You, then the others by name", () => {
    const keys = [{ id: "1", userId: "u_zoe" }, { id: "2", userId: "u_me" }, { id: "3", userId: "u_ana" }, { id: "4", userId: "u_zoe" }];
    expect(keysByPerson(keys, people, "u_me").map((g) => [g.title, g.mine, g.keys.map((k) => k.id)])).toEqual([
      ["You", true, ["2"]],
      ["ana@acme.test", false, ["3"]],
      ["Zoe", false, ["1", "4"]],
    ]);
  });

  it("names someone it does not know Another member, never their id", () => {
    expect(keysByPerson([{ userId: "u_gone" }], people, "u_me")[0]?.title).toBe("Another member");
  });
});

describe("referrals", () => {
  it("builds the link on Nexus UI", () => {
    expect(referralLink("https://nexus.inc/", "k3f7 q2")).toBe("https://nexus.inc/r/k3f7%20q2");
  });

  it("dots a masked email, says Erased once the person is gone, and Email pending for a live one with none", () => {
    expect(referredEmail({ email: "j***@lumen.example", erased: false })).toBe("j•••@lumen.example");
    expect(referredEmail({ email: null, erased: true })).toBe("Erased");
    expect(referredEmail({ email: null, erased: false })).toBe("Email pending");
    expect(referredEmail({ email: null }), "an older Gateway").toBe("Erased");
  });

  it("counts the people who joined", () => {
    expect(joinedLine(4, false)).toBe("4 joined");
    expect(joinedLine(50, true)).toBe("50+ joined");
  });
});

describe("referral program state", () => {
  const program = {
    tier: 2,
    missions: 5,
    invitee: { plan: "pro", planName: "Pro", interval: "month", discountPercent: 30 },
    referrer: { creditUsdPerInvitee: 1, creditExpiresDays: 60, plan: "pro", planName: "Pro", freeMonthEvery: 4 },
    creditEarnedUsd: 3,
    pendingPayers: 0,
    confirmedPayers: 6,
    towardNextFreeMonth: 2,
    freeMonthsEarned: 1,
  };
  const list = {code:"invite",referred:[],invitesLeft:3,program};
  it("hides the offer and link while paused, preserving access to history", () => {
    const offer = referralOffer({...list, enabled:false}, "https://nexus.test");
    expect(offer.title).toBe("Referrals are paused");
    expect(offer.link).toBeUndefined();
    expect(offer.body).toContain("history");
  });
  it("states the Gateway's program as facts, with no purchase condition (App Review 3.1.1)", () => {
    const offer = referralOffer(list, "https://nexus.test");
    expect(offer.body).toBe("They get 30% off their first month of Pro after they finish 5 missions.");
    expect(offer.program).toEqual({
      tier: "Tier 2",
      facts: [
        "You get $1 of promotional credit for each person who finishes the missions. It expires after 60 days.",
        "You get a free month of Pro for every 4 people who qualify.",
      ],
      creditEarned: "$3",
      nextFreeMonth: "2 of 4",
    });
    expect(JSON.stringify(offer)).not.toMatch(/buy|purchase|upgrade|checkout|pay/i);
    expect(offer.link).toBe("https://nexus.test/r/invite");
  });
  it("shows no offer, and never the old terms, when the Gateway sends no program", () => {
    const older = {code:"old",rewardsActive:true,rewardUsdDecimal:"1.000000"};
    const old = referralOffer(older, "https://nexus.test");
    expect(old).toMatchObject({ title: "Invite people to Nexus", link: "https://nexus.test/r/old" });
    expect(old.program).toBeUndefined();
    expect(`${old.title} ${old.body}`).not.toMatch(/\$|credit|reward|Pro/);
  });
  it("on iOS, keeps the link and leaves out the offer (App Review 3.1.1 and 5.6.3)", () => {
    const ios = referralOffer(list, "https://nexus.test", false);
    expect(ios).toMatchObject({ title: "Invite people to Nexus", link: "https://nexus.test/r/invite" });
    expect(ios.program).toBeUndefined();
    expect(`${ios.title} ${ios.body}`).not.toMatch(/\$|credit|reward|buy|purchase|%/i);
    const paused = referralOffer({ ...list, enabled: false }, "https://nexus.test", false);
    expect(`${paused.title} ${paused.body}`).not.toMatch(/reward|credit/i);
  });
  it("shares /r/<handle> once handle links are on and the person has a handle, and the code link when not or on an older Gateway", () => {
    expect(referralOffer({...list,handle:"maya"}, "https://nexus.test", true, true).link).toBe("https://nexus.test/r/maya");
    expect(referralOffer({...list,handle:""}, "https://nexus.test", true, true).link).toBe("https://nexus.test/r/invite");
    expect(referralOffer(list, "https://nexus.test", true, true).link).toBe("https://nexus.test/r/invite");
  });
  it("keeps the code link while handle links are off, even when the Gateway sends a handle", () => {
    expect(referralOffer({...list,handle:"maya"}, "https://nexus.test").link).toBe("https://nexus.test/r/invite");
  });
  it("counts invitations only while sign-up is invite-only", () => {
    expect(referralOffer({code:"open"}, "https://nexus.test").invites).toBeUndefined();
    expect(referralOffer(list, "https://nexus.test").invites).toEqual({ text: "3 invitations left", left: null, share: null });
    expect(referralOffer({...list,invitesAllowed:10}, "https://nexus.test").invites).toEqual({ text: "7 of 10 invitations used", left: "3 left", share: 0.7 });
  });
  it("says every invitation is used, in the danger tone, and hides the link", () => {
    const offer = referralOffer({...list,invitesLeft:0,invitesAllowed:6}, "https://nexus.test");
    expect(offer.usedUp).toBe(true);
    expect(offer.title).toBe("You used all your invitations");
    expect(offer.body).toContain("All 6 invitations Nexus approved for you are used");
    expect(offer.invites).toEqual({ text: "6 of 6 invitations used", left: "None left", share: 1 });
    expect(offer.link).toBeUndefined();
    const never = referralOffer({...list,invitesLeft:0,invitesAllowed:0}, "https://nexus.test");
    expect([never.usedUp, never.title, never.invites]).toEqual([false, "Invitations come by approval", undefined]);
  });
  it("respects invitation allowance independently of rewards and handles older Gateways", () => {
    expect(referralOffer({...list,invitesLeft:0}, "https://nexus.test").link).toBeUndefined();
    expect(referralOffer({code:"old"}, "https://nexus.test").link).toBe("https://nexus.test/r/old");
  });
});
