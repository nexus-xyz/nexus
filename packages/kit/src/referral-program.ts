/**
 * The referral program's words, one source for the phone; the desktop app copies them
 * (`crates/nexus-desktop-pages/src/referral_program.rs`). Every amount comes from the Gateway (`program` of
 * `GET /v1/referrals`, `referral` of `GET /v1/missions`), never from the client. A Gateway that sends no program gets
 * no offer: no amount, and no old terms.
 */
import type { Mission, MissionList, ReferralList, ReferralProgram, ReferredPerson } from "./api";
import { BILLING_TERMS } from "./billing-words";
import { budgetText } from "./money";

/** What a referrer's mission credit is, in the glossary's words. */
const CREDIT_NAME = BILLING_TERMS.promotionalCredit.toLowerCase();

const isCount = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value) && value >= 0;
const isName = (value: unknown): value is string => typeof value === "string" && value.trim() !== "";
const countOr0 = (value: unknown) => (isCount(value) ? Math.floor(value) : 0);

/**
 * "first month of Plus" with the Gateway's `planName`, else "first paid month". The plan id never names the plan: its
 * display name depends on the prices in force. `interval` is "month" when the Gateway does not say.
 */
export function firstPeriodText(planName: unknown, interval: unknown): string {
  const period = isName(interval) ? interval.trim() : "month";
  return isName(planName) ? `first ${period} of ${planName.trim()}` : `first paid ${period}`;
}

/** "a free month of Plus" with the Gateway's `planName`, else "a free month of a paid plan". */
const freeMonthText = (planName: unknown) => (isName(planName) ? `a free month of ${planName.trim()}` : "a free month of a paid plan");

/** Dollars as the apps show them: "$1.50", "$1". */
const usdText = (usd: number) => budgetText(Math.round(usd * 1_000_000));

/**
 * The program, or null when the Gateway sends none (an older Gateway), sends one this build cannot read, or the program
 * is paused. Null means the page shows no offer.
 */
export function referralProgram(list: Pick<ReferralList, "enabled" | "program">): ReferralProgram | null {
  const program = list.program;
  if (list.enabled === false || !program || typeof program !== "object") return null;
  const { invitee, referrer } = program;
  if (!invitee || !referrer) return null;
  const readable =
    isCount(program.missions) && program.missions > 0 &&
    isCount(invitee.discountPercent) && invitee.discountPercent > 0 && invitee.discountPercent <= 100 &&
    isCount(referrer.creditUsdPerInvitee) && isCount(referrer.creditExpiresDays) &&
    isCount(referrer.freeMonthEvery) && referrer.freeMonthEvery > 0;
  return readable ? program : null;
}

/** The offer, one fact per line. */
export interface ProgramTerms {
  title: string;
  /** "Founding User · tier 1", or "Tier 3". */
  tier: string;
  /** What the new person gets. */
  invitee: string;
  /** The credit you get for each new person who finishes every mission. */
  credit: string;
  /** The free month you get for a group of paying people. */
  freeMonth: string;
}

/**
 * The offer for this tier. `phone` leaves out the payment condition: the phone says only that a person qualifies
 * (App Review 3.1.1). Nothing comes at sign-up.
 */
export function programTerms(program: ReferralProgram, phone = false): ProgramTerms {
  const { invitee, referrer, missions } = program;
  const every = referrer.freeMonthEvery;
  const freeMonth = freeMonthText(referrer.planName);
  return {
    title: isName(referrer.planName) ? `Invite people, earn credit and free months of ${referrer.planName.trim()}` : "Invite people, earn credit and free months",
    tier: program.foundingUser ? `Founding User · tier ${program.tier}` : `Tier ${program.tier}`,
    invitee: `They get ${invitee.discountPercent}% off their ${firstPeriodText(invitee.planName, invitee.interval)} after they finish ${missions} missions.`,
    credit: `You get ${usdText(referrer.creditUsdPerInvitee)} of ${CREDIT_NAME} for each person who finishes the missions. It expires after ${referrer.creditExpiresDays} days.`,
    freeMonth: phone
      ? `You get ${freeMonth} for every ${every} people who qualify.`
      : `You get ${freeMonth} for every ${every} people who become paying customers.`,
  };
}

/** Your progress: the credit earned ("$4.50"), and the next free month as "2 of 3". */
export function programProgress(program: ReferralProgram): { creditEarned: string; nextFreeMonth: string; freeMonthsEarned: number } {
  const every = program.referrer.freeMonthEvery;
  return {
    creditEarned: usdText(isCount(program.creditEarnedUsd) ? program.creditEarnedUsd : 0),
    nextFreeMonth: `${Math.min(countOr0(program.towardNextFreeMonth), every)} of ${every}`,
    freeMonthsEarned: countOr0(program.freeMonthsEarned),
  };
}

/** One person's missions: "3 of 5 missions", "Missions done", or null when the Gateway does not say. */
export function referredMissionsText(person: Pick<ReferredPerson, "missionsDone" | "missionsComplete">, program: ReferralProgram | null): string | null {
  if (!program) return null;
  if (person.missionsComplete === true) return "Missions done";
  if (!isCount(person.missionsDone)) return null;
  return `${Math.min(Math.floor(person.missionsDone), program.missions)} of ${program.missions} missions`;
}

/** Each mission's words. A key this build does not know (a newer Gateway's) is left out. */
export const MISSION_LABELS: Record<string, string> = {
  real_task: "Finish a real task with an agent",
  five_sessions: "Run five agent sessions on three different days",
  cloud_session: "Start a Cloud session",
  assistant: "Use the assistant",
  outside_model: "Use a model outside your own subscriptions",
};

/** The missions this build can name, in the Gateway's order. */
export function missionRows(list: Pick<MissionList, "missions">): { key: string; label: string; done: boolean }[] {
  const missions: Mission[] = Array.isArray(list.missions) ? list.missions : [];
  return missions.flatMap((mission) => {
    const label = mission && MISSION_LABELS[mission.key];
    return label ? [{ key: mission.key, label, done: mission.done === true }] : [];
  });
}

/** "1 of 5 done". */
export function missionsCount(list: Pick<MissionList, "missions" | "done" | "total">): string {
  const total = isCount(list.total) && list.total > 0 ? Math.floor(list.total) : missionRows(list).length;
  const done = isCount(list.done) ? Math.min(Math.floor(list.done), total) : missionRows(list).filter((row) => row.done).length;
  return `${done} of ${total} done`;
}

/**
 * What the missions unlock for a person who joined through a person's link, or null for anyone else. The discount
 * applies to the first period of the Gateway's plan only.
 */
export function missionsDiscountText(list: Pick<MissionList, "referral" | "total">): string | null {
  const referral = list.referral;
  if (!referral || !isCount(referral.discountPercent) || referral.discountPercent <= 0) return null;
  const off = `${referral.discountPercent}% off your ${firstPeriodText(referral.planName, referral.interval)}`;
  if (referral.used) return `You used your ${off}.`;
  if (referral.unlocked) return `You unlocked ${off}.`;
  const total = isCount(list.total) && list.total > 0 ? Math.floor(list.total) : null;
  return `Finish ${total ? `all ${total}` : "every"} missions to unlock ${off}.`;
}
