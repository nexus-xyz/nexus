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

type Cache<T> = { load: () => T | undefined; save: (value: T) => void };
/** The rows this device read last, for this organization: shown at once on a cold start, and while offline. */
type CachedRow = Omit<CloudListRow, "agent" | "sleptBecause"> & Partial<Pick<CloudListRow, "agent" | "sleptBecause">>;
type RowCache = { load: () => CachedRow[] | undefined; save: (rows: CloudListRow[]) => void };
type Store = {
  view: CloudView;
  cache: RowCache;
  endedCache: Cache<string[]>;
  request?: AbortController;
  listeners: Set<() => void>;
  forgotten: Set<string>;
};
const stores = new WeakMap<CoreClient, Store>();

function storeOf(core: CoreClient, cache: RowCache, endedCache: Cache<string[]>): Store {
  let store = stores.get(core);
  if (!store) {
    const forgotten = new Set(endedCache.load());
    const cached = (cache.load() ?? []).map((row) => ({ ...row, agent: row.agent ?? null, sleptBecause: row.sleptBecause ?? null }));
    const rows = listedRows(forgotten, cached);
    store = { view: { availability: "unknown", rows, loading: false }, cache, endedCache, listeners: new Set(), forgotten };
    stores.set(core, store);
  }
  store.cache = cache;
  store.endedCache = endedCache;
  return store;
}

function publish(store: Store, view: CloudView) {
  store.view = view;
  for (const listener of store.listeners) listener();
}

function listedRows(forgotten: Set<string>, rows: CloudListRow[]): CloudListRow[] {
  if (!forgotten.size) return rows;
  return rows.filter(({ key, sessionId }) => !forgotten.has(key) && (!sessionId || !forgotten.has(`cloud:${sessionId}`)));
}

/** Remove an ended row now and read again after the deletion. */
export function forgetCloudRow(core: CoreClient, key: string, sessionId?: string | null) {
  const store = stores.get(core);
  if (!store) return;
  store.forgotten.add(key);
  // Gateway can still list the session with no machine after deletion, under its session key.
  if (sessionId) store.forgotten.add(`cloud:${sessionId}`);
  store.endedCache.save([...store.forgotten]);
  store.request?.abort();
  store.request = undefined;
  const rows = listedRows(store.forgotten, store.view.rows);
  store.cache.save(rows);
  publish(store, { ...store.view, rows, loading: false });
  refreshStore(core, store);
}

/** Reads the lists again, unless a read is on its way already. */
function refreshStore(core: CoreClient, store: Store) {
  if (store.request) return;
  for (const key of store.endedCache.load() ?? []) store.forgotten.add(key);
  const controller = new AbortController();
  store.request = controller;
  publish(store, { ...store.view, loading: true });
  void readCloud(core, store.view, controller.signal).then((view) => {
    if (controller.signal.aborted) return;
    store.request = undefined;
    const rows = listedRows(store.forgotten, view.rows);
    if (!view.error) store.cache.save(rows);
    publish(store, { ...view, rows });
  });
}

/**
 * The person's cloud sessions and whether they can start one, shared by the drawer, Chats, Run on and New Cloud
 * session: one read serves all of them. It reads when `enabled` turns on; `refresh` reads again.
 */
export function useCloud(core: CoreClient, enabled: boolean): CloudView & { refresh: () => void } {
  const cache = useStored<CachedRow[]>("cache", "cloud-rows");
  const endedCache = useStored<string[]>("cache", "ended-cloud-rows");
  const store = storeOf(core, cache, endedCache);
  const subscribe = useCallback((listener: () => void) => {
    store.listeners.add(listener);
    return () => { store.listeners.delete(listener); };
  }, [store]);
  const getSnapshot = useCallback(() => store.view, [store]);
  const view = useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
  const refresh = useCallback(() => refreshStore(core, store), [core, store]);
  useEffect(() => { if (enabled) refresh(); }, [enabled, refresh, cache]);
  return { ...view, refresh };
}
