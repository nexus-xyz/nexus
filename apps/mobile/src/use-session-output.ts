import type { CoreClient, SessionEvent } from "@nexus/kit";
import type { InlineImage } from "@nexus/kit/synced-timeline";
import { useCallback, useMemo } from "react";
import { outputShown, sessionOutput, type Preview, type SessionOutput } from "./session-output";
import { cloudPreviewLink } from "./session-preview";

/**
 * A session's output for its Summary (`session-output-summary.tsx`), from the timeline its screen already reads
 * (`syncedTimeline`). `running` is true while the agent works or waits on the person; a session that stopped, or whose
 * machine sleeps, is at rest. `machineId` is a cloud session's machine: its preview opens through a port link on it,
 * woken first when it sleeps. A computer session has none, so its preview has no link yet.
 */
export function useSessionOutput({ core, timeline, running, machineId }: {
  core: Pick<CoreClient, "cloudMachine" | "wakeCloudMachine" | "cloudMachineLink">;
  timeline: { events: readonly SessionEvent[]; images: readonly InlineImage[] };
  running: boolean;
  machineId?: string | null;
}): { output: SessionOutput; atRest: boolean; openPreview?: (preview: Preview) => Promise<string> } {
  const output = useMemo(() => sessionOutput(timeline), [timeline]);
  const atRest = useMemo(() => outputShown(running, timeline.events), [running, timeline.events]);
  const openPreview = useCallback((preview: Preview) => cloudPreviewLink(core, machineId!, preview), [core, machineId]);
  return { output, atRest, openPreview: machineId ? openPreview : undefined };
}
