import type { CoreClient, SessionEvent } from "@nexus/kit";
import type { OpenedEvent } from "@nexus/kit/synced-sessions";
import type { InlineImage } from "@nexus/kit/synced-timeline";
import { useCallback, useEffect, useMemo, useRef } from "react";
import { leftOut, needsEarlier, outputShown, sessionOutput, SUMMARY_EARLIER_PAGES, type Preview, type SessionOutput } from "./session-output";
import { cloudPreviewLink } from "./session-preview";

/**
 * A session's output for its Summary (`session-output-summary.tsx`), from the timeline its screen already reads
 * (`syncedTimeline`). `running` is true while the agent works or waits on the person; a session that stopped, or whose
 * machine sleeps, is at rest. `machineId` is a cloud session's machine: its preview opens through a port link on it,
 * woken first when it sleeps. A computer session has none, so its preview has no link yet. `history` is a cloud
 * session's events as `cloudEventsToOpened` read them, for what they left out as too large.
 */
export function useSessionOutput({ core, timeline, running, machineId, history }: {
  core: Pick<CoreClient, "cloudMachine" | "wakeCloudMachine" | "cloudMachineLink">;
  timeline: { events: readonly SessionEvent[]; images: readonly InlineImage[] };
  running: boolean;
  machineId?: string | null;
  history?: { opened: readonly OpenedEvent[]; omitted: number };
}): { output: SessionOutput; atRest: boolean; openPreview?: (preview: Preview) => Promise<string> } {
  const left = useMemo(() => history && leftOut(history), [history]);
  const output = useMemo(() => sessionOutput(timeline, left), [timeline, left]);
  const atRest = useMemo(() => outputShown(running, timeline.events), [running, timeline.events]);
  const openPreview = useCallback((preview: Preview) => cloudPreviewLink(core, machineId!, preview), [core, machineId]);
  return { output, atRest, openPreview: machineId ? openPreview : undefined };
}

/**
 * Reads earlier history for the Summary of a session at rest, one page at a time, while the loaded events lack its pull
 * request or the turn that edited files (`needsEarlier`), up to {@link SUMMARY_EARLIER_PAGES} pages. `history` is the
 * screen's history (`useCloudSession`): `first` is the first loaded event's number, so a page that arrived reads again.
 */
export function useEarlierForSummary({ output, atRest }: { output: SessionOutput; atRest: boolean }, history: {
  more: boolean;
  loadingEarlier: boolean;
  loadEarlier: () => Promise<void>;
  first: number | undefined;
}) {
  const read = useRef(0);
  const wanted = atRest && needsEarlier(output);
  const { more, loadingEarlier, loadEarlier, first } = history;
  const load = useRef(loadEarlier);
  load.current = loadEarlier;
  useEffect(() => {
    if (!wanted || !more || loadingEarlier || read.current >= SUMMARY_EARLIER_PAGES) return;
    read.current += 1;
    void load.current();
  }, [wanted, more, loadingEarlier, first]);
}
