/**
 * What a Code session does now, in the words the desktop puts over its composer (GPUI `composer.rs`, `code_dock.rs`):
 * "Working 1m 20s" or "Waiting for you". Pure: no React Native, so vitest runs it.
 */
import type { OpenedEvent } from "@nexus/kit/synced-sessions";
import { duration } from "./code-timeline";

/** When the current turn started, in milliseconds since 1970: its `turnStart` event's time. Null before one. */
export function turnStartedAt(events: readonly OpenedEvent[]): number | null {
  for (let i = events.length - 1; i >= 0; i--) {
    const event = events[i]!;
    if (event.state === "open" && (event.event.kind === "turnStart" || event.event.kind === "user")) {
      return event.event.kind === "turnStart" ? event.at : null;
    }
  }
  return null;
}

/**
 * The activity line: "Waiting for you" while an approval or a question is open, "Working" with the turn's elapsed
 * time while the agent runs, and nothing at rest. Waiting outranks working, as on the desktop.
 */
export function activityText({ running, waiting, since, now }: { running: boolean; waiting: boolean; since: number | null; now: number }): string | null {
  if (waiting) return "Waiting for you";
  if (!running) return null;
  return since === null || now < since ? "Working" : `Working ${duration(now - since)}`;
}
