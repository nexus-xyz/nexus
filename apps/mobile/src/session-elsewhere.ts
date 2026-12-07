/**
 * What a cloud session's screen says when Gateway does not hold the session in the signed-in organization: a push for
 * another organization's session, or a switch while it was open. A push names no organization, and Gateway reads a
 * session only with a token of its organization, so the phone cannot look in the others without a switch. It offers
 * the person's other organizations to switch to; the screen reads the session again in the one they pick. No React
 * Native, so vitest runs it.
 */
import type { OrgSummary } from "@nexus/kit";
import { orderOrgs, orgLabel } from "./orgs";

export interface Elsewhere {
  title: string;
  body: string;
  /** The person's other organizations, Personal first, then by name. */
  choices: OrgSummary[];
}

/** `orgs` is null while the list loads, or when it did not load; `here` is the signed-in organization's name. */
export function sessionElsewhere(orgs: readonly OrgSummary[] | null, here: string | undefined): Elsewhere {
  const current = orgs?.find((org) => org.current);
  const name = current ? orgLabel(current) : here;
  const choices = orderOrgs((orgs ?? []).filter((org) => !org.current));
  const title = name ? `This session isn't in ${name}` : "This session isn't in this organization";
  const body = !orgs
    ? "It may be in another of your organizations."
    : !choices.length
      ? "It may have ended and been deleted, or it is not yours."
      : choices.length === 1
        ? `It may be in ${orgLabel(choices[0]!)}. Switch to open it there.`
        : "It may be in another of your organizations. Switch to one to open it there.";
  return { title, body, choices };
}
