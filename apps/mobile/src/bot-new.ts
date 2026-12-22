import type { CreateBotBody } from "@nexus/kit";
import type { LookKey } from "./bot-look";

/**
 * The phone's New bot check. It follows `NewBot::request` for name, job, and agent.
 * The body leaves out pays, limits, triggers, and a runner. It sends the chosen look as `avatar`.
 */

export const BOT_AGENTS = [
  { id: "claude", label: "Claude Code" },
  { id: "codex", label: "Codex" },
] as const;

export type BotAgent = (typeof BOT_AGENTS)[number]["id"];

export type BotOwner = "person" | "company";

export interface NewBotDraft {
  name: string;
  job: string;
  /** The chosen coding agent. It is checked against `BOT_AGENTS`. */
  agent: string;
  owner: BotOwner;
  look: LookKey;
}

type Trimmed = { name: string; job: string; agent: string };

const isBotAgent = (agent: string): agent is BotAgent => BOT_AGENTS.some((item) => item.id === agent);

/** The checks, in order. The first one that fails gives the line. */
const RULES: readonly { fails: (draft: Trimmed) => boolean; line: string }[] = [
  { fails: ({ name }) => name === "", line: "Give the bot a name." },
  { fails: ({ job }) => job === "", line: "Say what the bot's job is." },
  { fails: ({ agent }) => !isBotAgent(agent), line: "Pick a coding agent." },
];

export function newBotRequest(draft: NewBotDraft): { ok: true; body: CreateBotBody } | { ok: false; line: string } {
  const trimmed: Trimmed = { name: draft.name.trim(), job: draft.job.trim(), agent: draft.agent.trim() };
  const failed = RULES.find((rule) => rule.fails(trimmed));
  return failed || !isBotAgent(trimmed.agent)
    ? { ok: false, line: failed?.line ?? "Pick a coding agent." }
    : {
        ok: true,
        body: {
          name: trimmed.name,
          job: trimmed.job,
          ownerKind: draft.owner === "company" ? "company" : "person",
          agent: trimmed.agent,
          runsOn: "cloud",
          avatar: draft.look,
        },
      };
}
