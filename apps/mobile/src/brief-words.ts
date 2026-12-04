import type { AgentBrief } from "@nexus/kit";
import { clock } from "./assistant-thread";

/**
 * The morning brief on the phone (A1, A2·A), without React Native: today's brief is the first message of
 * the thread, the one Slack's DM got that morning (`GET /agent/brief/today`, the kit's `briefRead`).
 */

/** The time in the brief's "Nexus · 08:02" header, or none when the agent API sent no valid time. */
export function briefTime(brief: Pick<AgentBrief, "at">): string | undefined {
  const at = Date.parse(brief.at);
  return Number.isNaN(at) ? undefined : clock(at);
}

/** What VoiceOver reads for the brief: the head, each line, then the errands. */
export function briefLabel(brief: AgentBrief): string {
  return [brief.head, ...brief.lines, brief.errands].filter(Boolean).join(" ");
}

