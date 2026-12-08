import type { CloudMachine, CoreClient, Session } from "@nexus/kit";
import { useCallback, useEffect, useSyncExternalStore } from "react";
import { useStored } from "./auth";
import { cloudOff } from "./cloud-off";
import { cloudError, cloudRows, cloudRowState, latestOf, type CloudListRow, type LatestEvent } from "./cloud-sessions";

export type { CloudListRow };

/** The most rows whose latest event the list reads at once: the live ones, newest first. */
const LATEST_READS = 12;

/**
 * The person's cloud sessions, as every screen sees them. `availability` comes from `GET /v1/sessions`: `off` where this
 * person can't use cloud sessions (`cloud-off.ts`), `error` when the last read failed. A failed read keeps the last rows,
 * and `error` says why.
 */
export interface CloudView {
  availability: "unknown" | "ready" | "off" | "error";
  rows: CloudListRow[];
  error?: string;
  loading: boolean;
}

type Listed<T> = { ok: true; value: T[] } | { ok: false; off: boolean; error: unknown };

const listed = <T>(read: Promise<T[]>): Promise<Listed<T>> =>
  read.then((value) => ({ ok: true as const, value }), (error: unknown) => ({ ok: false as const, off: cloudOff(error), error }));

async function withLatest(core: CoreClient, sessions: Session[], machines: CloudMachine[], signal: AbortSignal): Promise<CloudListRow[]> {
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

/** One read of both lists, as the next view. A list that is off adds no rows; any other failure keeps `held`'s rows. */
export async function readCloud(core: CoreClient, held: CloudView, signal: AbortSignal): Promise<CloudView> {
  const [sessions, machines] = await Promise.all([
    listed(core.cloudSessions(signal).then(({ sessions }) => sessions)),
    listed(core.cloudMachines(signal).then(({ machines }) => machines)),
  ]);
  const failed = [sessions, machines].find((list): list is Extract<Listed<unknown>, { ok: false }> => !list.ok && !list.off);
  if (failed) return { ...held, availability: held.availability === "ready" ? "ready" : "error", error: cloudError(failed.error), loading: false };
  const rows = await withLatest(core, sessions.ok ? sessions.value : [], machines.ok ? machines.value : [], signal);
  return { availability: sessions.ok ? "ready" : "off", rows, loading: false };
}

type Store = { view: CloudView; request?: AbortController; listeners: Set<() => void> };
const stores = new WeakMap<CoreClient, Store>();

/** The rows this device read last, for this organization: shown at once on a cold start, and while offline. */
type CachedRow = Omit<CloudListRow, "agent"> & { agent?: CloudListRow["agent"] };
type Cache = { load: () => CachedRow[] | undefined; save: (rows: CloudListRow[]) => void };

function storeOf(core: CoreClient, cache: Cache): Store {
  let store = stores.get(core);
  if (!store) {
    const rows = (cache.load() ?? []).map((row) => ({ ...row, agent: row.agent ?? null }));
    store = { view: { availability: "unknown", rows, loading: false }, listeners: new Set() };
    stores.set(core, store);
  }
  return store;
}

function publish(store: Store, view: CloudView) {
  store.view = view;
  for (const listener of store.listeners) listener();
}

/** Reads the lists again, unless a read is on its way already. */
function refreshStore(core: CoreClient, cache: Cache) {
  const store = storeOf(core, cache);
  if (store.request) return;
  const controller = new AbortController();
  store.request = controller;
  publish(store, { ...store.view, loading: true });
  void readCloud(core, store.view, controller.signal).then((view) => {
    store.request = undefined;
    publish(store, view);
    if (!view.error) cache.save(view.rows);
  });
}

/**
 * The person's cloud sessions and whether they can start one, shared by the drawer, Chats, Run on and New Cloud
 * session: one read serves all of them. It reads when `enabled` turns on; `refresh` reads again.
 */
export function useCloud(core: CoreClient, enabled: boolean): CloudView & { refresh: () => void } {
  const cache = useStored<CachedRow[]>("cache", "cloud-rows");
  const store = storeOf(core, cache);
  const subscribe = useCallback((listener: () => void) => {
    store.listeners.add(listener);
    return () => { store.listeners.delete(listener); };
  }, [store]);
  const getSnapshot = useCallback(() => store.view, [store]);
  const view = useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
  const refresh = useCallback(() => refreshStore(core, cache), [core, cache]);
  useEffect(() => { if (enabled) refresh(); }, [enabled, refresh]);
  return { ...view, refresh };
}
