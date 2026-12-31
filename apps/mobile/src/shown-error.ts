import { CoreError } from "@nexus/kit";
import { policyText } from "./computer-reasons";
import { explainRefusal } from "./plan";

/** What the phone says in place of a server's words about a limit that is reached: a fact, with no way to pay. */
export const LIMIT_REACHED = "This organization has reached its usage limit.";

/** What the phone says in place of any other server's words about paying: a fact, with no way to pay. */
export const UNAVAILABLE = "This isn't available to this organization right now.";

/** Gateway's codes for a limit that is reached. Their words name Billing or credits as the way on. */
const LIMIT_CODES: ReadonlySet<string> = new Set(["budget_exceeded", "usage_limit_reached", "credit_exhausted", "subsidy_exhausted", "cloud_trial_limit"]);

/**
 * Words that send a person to pay, or to where they would: buy credits, top up, upgrade a plan, add a card, open
 * Billing or pricing (Gateway's "an owner can add credit in billing", "change it in Billing (`nexus billing`)").
 */
const PAYING = /\b(?:buy\w*|bought|purchas\w*|pay|pays|paid|paying|payments?|credits?|billing|top[- ]?ups?|upgrad\w*|plans?|pricing|checkout|cards?|invoices?|subscri\w*)\b/i;

/** Words of a server's message that say a limit or an allowance ran out. */
const RAN_OUT = /\blimit|used up|exhausted|exceeded|ran out|run out|out of\b/i;

/** What the free use does not cover, or not now: Gateway's first words, and the fact the phone shows. */
const FREE_USE: ReadonlyArray<readonly [starts: string, shown: string]> = [
  ["the Free plan pays for open models", "Free use covers open models. Pick DeepSeek V4.1 Flash or GLM-5.3."],
  ["this month's free amount is used", "This month's free use is used up. DeepSeek V4.1 Flash still works, slower."],
  ["full speed on the Free plan is paused for everybody", "Free use at full speed is paused for everyone. DeepSeek V4.1 Flash still works, slower."],
  ["the Free plan now runs one session at a time", "Free use now runs one session at a time, and another one is running. Try again when it finishes."],
  ["today's free amount is used", "Today's free use is used up. Continue tomorrow."],
  ["this conversation is too long for what is left of today's free amount", "This conversation is too long for what's left of today's free use. Start a new one, or continue tomorrow."],
];

/** The error's code: a `CoreError`'s, or a stored error's (`{ code, message }`). */
function codeOf(e: unknown): string | undefined {
  if (e instanceof CoreError) return e.code;
  if (typeof e === "object" && e !== null && "code" in e && typeof e.code === "string") return e.code;
  return undefined;
}

/** The error's own words: an `Error`'s, a stored error's (`{ message }`) or a string. */
function messageOf(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  if (typeof e === "object" && e !== null && "message" in e && typeof e.message === "string") return e.message;
  return "";
}

/**
 * An error as the phone shows it. Gateway writes its words for the CLI and the web, and some send the person to pay
 * ("an owner can add credit in billing"); the phone shows none of those, the same in every storefront (App Review
 * 3.1.1 and 5.6). A known limit, or a message that mentions paying, becomes a plain fact; anything else is shown as
 * written. `fallback`: what to say when the error has no words.
 */
export function shownError(e: unknown, fallback = "Something went wrong. Try again."): string {
  const code = codeOf(e);
  const free = FREE_USE.find(([starts]) => messageOf(e).trim().startsWith(starts));
  if (free) return free[1];
  if (code && LIMIT_CODES.has(code)) return LIMIT_REACHED;
  // An organization policy names itself and who can change it.
  const policy = policyText(e);
  if (policy) return policy;
  const message = messageOf(e).trim();
  if (!message) return fallback;
  if (!PAYING.test(message)) return message;
  // The chat's reading of a refusal knows the codes and messages of a Nexus usage that is used up.
  const details = e instanceof CoreError ? e.details : undefined;
  const used = explainRefusal({ code, message, details }, { kind: "unknown" })?.usedUp;
  return used || RAN_OUT.test(message) ? LIMIT_REACHED : UNAVAILABLE;
}
