import type { Bot, RunCard, RunReason } from "@nexus/kit";
import { SLOW_START_MS } from "@/bot-rules";

/**
 * The one line under a run in a bot's chat, as the desktop's `bots_run_state.rs` words it. A finished run says nothing
 * of itself: its answer is the end. A run the person's plan pays for may wait on their computer, which only the desktop
 * app can start: the line says so.
 */
export type RunLine =
  | { kind: "none" }
  | { kind: "starting" }
  | { kind: "working" }
  | { kind: "note"; trouble: boolean; title: string; detail?: string; act?: "cancel" | "again" };

/** The longest a run waits and still starts. Gateway ends an older one, because its message is out of date. */
const MAX_WAIT_MS = 6 * 60 * 60_000;

const ms = (time: string | undefined) => {
  const at = time ? Date.parse(time) : NaN;
  return Number.isFinite(at) ? at : undefined;
};

/** "1 h 5 min", "3 min", "40 s". */
export function waitWords(ms: number): string {
  const minutes = Math.floor(ms / 60_000);
  if (minutes < 1) return `${Math.max(0, Math.round(ms / 1000))} s`;
  const hours = Math.floor(minutes / 60);
  return hours ? `${hours} h${minutes % 60 ? ` ${minutes % 60} min` : ""}` : `${minutes} min`;
}

/** Whether a pause holds `bot`'s queued runs. A quota pause stops new triggers only. */
function held(bot: Pick<Bot, "paused" | "pausedReason">): boolean {
  return bot.paused && bot.pausedReason !== "quota";
}

/** What a queued run the person's plan pays for waits for, as Gateway says on its card. */
function waitsFor(reason: RunReason): RunLine | undefined {
  switch (reason.code) {
    case "waiting_for_computer":
      return { kind: "note", trouble: false, title: "Waiting for your computer", detail: "It starts when Nexus is open on the computer with your plan." };
    case "no_plan":
      return { kind: "note", trouble: false, title: "Waiting for your Claude plan", detail: "Connect it in Nexus on your computer and keep the app open, or change billing there." };
    case "plan_unsupported":
      return { kind: "note", trouble: false, title: "No plan can run this agent in the cloud", detail: "Pick another agent, or who pays, in Nexus on your computer." };
    case "plan_used_up":
      return { kind: "note", trouble: false, title: "Your Claude plan is used up", detail: "This starts when the plan's allowance is back." };
    default:
      return undefined;
  }
}

/** The line under `card`'s run of `bot` at `now`. `cards` is the chat's, newest first, this one too. */
export function runLine(bot: Pick<Bot, "paused" | "pausedReason">, card: RunCard, cards: readonly RunCard[], now: number): RunLine {
  switch (card.status) {
    case "queued": {
      if (held(bot)) {
        const detail = bot.pausedReason === "owner" || bot.pausedReason === "admin" ? "It starts when you resume the bot." : "It starts when the pause ends.";
        return { kind: "note", trouble: false, title: "The bot is paused", detail, act: "cancel" };
      }
      const waiting = card.reason && waitsFor(card.reason);
      if (waiting) return waiting;
      // A bot runs one thing at a time, oldest first: a later message waits its turn.
      const busy = cards.some((other) => other.status === "running");
      const oldest = [...cards].reverse().find((other) => other.status === "queued");
      if (busy || (oldest && oldest.id !== card.id)) return { kind: "note", trouble: false, title: "Waiting its turn", act: "cancel" };
      const freed = Math.max(...cards.map((other) => ms(other.endedAt) ?? 0));
      const due = Math.max(ms(card.queuedAt) ?? now, freed);
      if (now - due < SLOW_START_MS) return { kind: "starting" };
      return { kind: "note", trouble: false, title: `Not started yet · ${waitWords(now - due)}`, detail: "It stays in line. You don't need to send it again.", act: "cancel" };
    }
    case "running":
      return { kind: "working" };
    case "needs_decision":
      return { kind: "note", trouble: false, title: "Needs your decision", detail: card.outcomeLine };
    case "cancelled":
      return card.startedAt ? { kind: "note", trouble: false, title: "It was cancelled", detail: card.outcomeLine } : { kind: "none" };
    case "failed":
    case "expired": {
      const again = card.message ? ("again" as const) : undefined;
      if (card.reason?.code === "budget_limit") {
        return { kind: "note", trouble: true, title: "You've reached your monthly limit", detail: "A Nexus budget refused this run.", act: again };
      }
      const started = ms(card.startedAt);
      const queued = ms(card.queuedAt);
      if (!started || card.reason?.code === "start_failed" || card.reason?.code === "cloud_unavailable") {
        return { kind: "note", trouble: true, title: "It did not start", detail: card.outcomeLine ?? "Nexus could not start its machine.", act: again };
      }
      if (queued !== undefined && started - queued > MAX_WAIT_MS) {
        return { kind: "note", trouble: true, title: "It did not start", detail: "It waited more than 6 hours.", act: again };
      }
      const ended = ms(card.endedAt);
      return { kind: "note", trouble: true, title: "It stopped before it could answer", detail: card.outcomeLine ?? (ended ? `After ${waitWords(ended - started)}.` : undefined), act: again };
    }
    default:
      return { kind: "none" };
  }
}
