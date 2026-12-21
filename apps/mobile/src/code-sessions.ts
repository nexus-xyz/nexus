/** Words for a coding session's agent and cost, for its rows and its timeline. No React Native, so vitest runs it. */
import { AGENT_CATALOG, amountOrNull, usdText } from "@nexus/kit";

/** An agent's name for people, from the kit's agent catalog. Nexus's own agent is not in it. An id the kit does not know stays as it is. */
export function agentName(agent: string | null): string | null {
  if (!agent) return null;
  if (agent === "nexus") return "Nexus";
  return AGENT_CATALOG.find((entry) => entry.agent === agent)?.name ?? agent;
}

/** A decimal string of dollars as the phone shows money, or null when it is none or not a number. */
export function costText(decimal: string | null | undefined): string | null {
  const micros = amountOrNull(decimal, null);
  return micros === null || micros === 0 ? null : usdText(micros);
}
