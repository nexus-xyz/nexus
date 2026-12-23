import { CoreError, type CoreClient, type SessionEvent } from "@nexus/kit";
import { cloudEventsToOpened } from "@nexus/kit/cloud-session-helpers";
import { syncedTimeline } from "@nexus/kit/synced-timeline";
import { useEffect, useState } from "react";

/**
 * What a bot's run answered: the text its agent wrote in the run's own cloud session, after the last prompt. The desktop
 * draws the run's whole transcript (`crates/nexus-desktop-models/src/bots_runs.rs`); the phone shows the answer, and
 * Open shows the session's transcript (`cloud-sessions/[id]`). The events come from Gateway's stored history, so reading
 * never wakes the run's machine.
 */
export type RunAnswer =
  | { kind: "reading" }
  | { kind: "answer"; text: string; error?: string }
  /** Gateway refused the session (a company bot's run, or one gone), or it keeps no history. */
  | { kind: "closed" }
  | { kind: "failed" };

/** The run's answer in `events`: the top-level text after the last prompt, and an error the turn ended with. */
export function answerOf(events: readonly SessionEvent[]): { text: string; error?: string } {
  const last = events.findLastIndex((event) => event.kind === "user");
  const after = events.slice(last + 1);
  const text = after
    .flatMap((event) => (event.kind === "text" && !event.parent && event.text.trim() ? [event.text.trim()] : []))
    .join("\n\n");
  const ended = after.findLast((event) => event.kind === "turnEnd");
  const failure = after.findLast((event) => event.kind === "error");
  const error = ended?.kind === "turnEnd" && ended.status === "error" ? ended.error ?? (failure?.kind === "error" ? failure.text : undefined) : undefined;
  return error ? { text, error } : { text };
}

/** How often a live run's answer is read again. */
const FOLLOW_MS = 3_000;
const PAGE = 100;

/** The answer of the run whose session is `session`, read again while `live`. None without a session yet. */
export function useRunAnswer(core: CoreClient, session: string | undefined, live: boolean): RunAnswer | undefined {
  const [answer, setAnswer] = useState<RunAnswer>();
  useEffect(() => {
    if (!session) return setAnswer(undefined);
    const controller = new AbortController();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const read = async () => {
      try {
        const known = await core.cloudSession(session, controller.signal);
        const machine = known.machine?.id;
        // The machine or the agent is still starting: there is no history to read yet.
        if (!machine || !known.threadId) {
          setAnswer((now) => now ?? { kind: "reading" });
        } else {
          const page = await core.cloudHistoryEvents(machine, known.threadId, { limit: PAGE }, controller.signal);
          if (controller.signal.aborted) return;
          if (!page.enabled) return setAnswer({ kind: "closed" });
          const timeline = syncedTimeline(cloudEventsToOpened(page.events, { threadId: known.threadId }).opened);
          setAnswer({ kind: "answer", ...answerOf(timeline.events) });
        }
      } catch (error) {
        if (controller.signal.aborted) return;
        if (error instanceof CoreError && error.status >= 403 && error.status <= 405) return setAnswer({ kind: "closed" });
        setAnswer((now) => (now?.kind === "answer" ? now : { kind: "failed" }));
      }
      if (live && !controller.signal.aborted) timer = setTimeout(() => void read(), FOLLOW_MS);
    };
    void read();
    return () => {
      controller.abort();
      if (timer) clearTimeout(timer);
    };
  }, [core, session, live]);
  return answer;
}
