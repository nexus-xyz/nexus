import { CoreError, type CloudMachine, type CoreClient, type Session } from "@nexus/kit";
import { useCallback, useEffect, useRef, useState } from "react";
import { CLOUD_ON } from "./cloud-on";
import { cloudRows, cloudRowState, latestOf, type CloudListRow, type LatestEvent } from "./cloud-sessions";

export type { CloudListRow };

/** The most rows whose latest event the list reads at once: the live ones, newest first. */
const LATEST_READS = 12;

/** A list Gateway does not have (404), or that this organization may not read (403), is no list: no row, no error. */
const absent = (error: unknown) => error instanceof CoreError && (error.status === 404 || error.status === 403);

async function read(core: CoreClient, signal: AbortSignal): Promise<CloudListRow[]> {
  const [sessions, machines] = await Promise.all([
    core.cloudSessions(signal).then(({ sessions }) => sessions, (error: unknown): Session[] => { if (absent(error)) return []; throw error; }),
    core.cloudMachines(signal).then(({ machines }) => machines, (error: unknown): CloudMachine[] => { if (absent(error)) return []; throw error; }),
  ]);
  const rows = cloudRows(sessions, machines);
  const latest = new Map<string, LatestEvent | undefined>();
  await Promise.all(rows.filter((row) => row.live && row.machineId && row.threadId).slice(0, LATEST_READS).map(async (row) => {
    try {
      const page = await core.cloudHistoryEvents(row.machineId!, row.threadId!, { limit: 1 }, signal);
      const event = page.events.at(-1);
      latest.set(row.key, latestOf(event?.body, event?.at));
    } catch {
      // A history that does not read leaves the row's mark at its session's state.
    }
  }));
  return rows.map((row) => {
    const event = latest.get(row.key);
    const moved = event?.at && event.at > Date.parse(row.updatedAt) ? new Date(event.at).toISOString() : undefined;
    return { ...row, ...(moved ? { updatedAt: moved } : {}), state: cloudRowState(row, event) };
  });
}

/**
 * The person's cloud sessions for the drawer and the full list, read while `enabled` in a build with cloud sessions
 * (`cloud-on.ts`). `refresh` reads them again; a failed read keeps the last rows and says why.
 */
export function useCloudRows(core: CoreClient, enabled: boolean) {
  const [state, setState] = useState<{ core: CoreClient; rows: CloudListRow[]; error?: string }>({ core, rows: [] });
  const request = useRef<AbortController | undefined>(undefined);
  const refresh = useCallback(() => {
    request.current?.abort();
    const controller = new AbortController();
    request.current = controller;
    void read(core, controller.signal).then(
      (rows) => { if (!controller.signal.aborted) setState({ core, rows }); },
      (error: unknown) => {
        if (controller.signal.aborted) return;
        setState((previous) => ({ core, rows: previous.core === core ? previous.rows : [], error: error instanceof Error ? error.message : "Couldn't load your cloud sessions." }));
      },
    );
  }, [core]);
  useEffect(() => {
    if (!enabled || !CLOUD_ON) return;
    refresh();
    return () => request.current?.abort();
  }, [enabled, refresh]);
  const current = state.core === core ? state : { rows: [] as CloudListRow[], error: undefined };
  return { rows: current.rows, error: current.error, refresh };
}
