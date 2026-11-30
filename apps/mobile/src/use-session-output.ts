import type { CoreClient, SessionEvent } from "@nexus/kit";
import type { InlineImage } from "@nexus/kit/synced-timeline";
import { useCallback, useMemo } from "react";
import { forwardedUrl, outputShown, sessionOutput, type Preview, type SessionOutput } from "./session-output";

/**
 * A session's output for its Summary (`session-output-summary.tsx`), from the timeline its screen already reads
 * (`syncedTimeline`). `running` is the session's own state: a synced thread's `running` status, or a cloud session that is
 * `running` or `starting`. `machineId` is a cloud session's machine: its preview opens through a port link on it. A
 * computer session has none, so its preview has no link yet.
 */
export function useSessionOutput({ core, timeline, running, machineId }: {
  core: Pick<CoreClient, "cloudMachineLink">;
  timeline: { events: readonly SessionEvent[]; images: readonly InlineImage[] };
  running: boolean;
  machineId?: string | null;
}): { output: SessionOutput; atRest: boolean; openPreview?: (preview: Preview) => Promise<string> } {
  const output = useMemo(() => sessionOutput(timeline), [timeline]);
  const atRest = useMemo(() => outputShown(running, timeline.events), [running, timeline.events]);
  const openPreview = useCallback(async (preview: Preview) => {
    // A link lasts only until the machine sleeps, so each Open asks for a fresh one.
    const link = await core.cloudMachineLink(machineId!, { kind: "port", port: preview.port });
    return forwardedUrl(link.url, preview);
  }, [core, machineId]);
  return { output, atRest, openPreview: machineId ? openPreview : undefined };
}
