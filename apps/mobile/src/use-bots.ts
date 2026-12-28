import { botsOn, createBotsClient, type Bot, type BotsClient, type RunCard } from "@nexus/kit";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useCore, useStored } from "@/auth";
import { BOTS } from "@/bots-flag";
import { DRAWER_BOTS, sortBots } from "@/bot-rules";
import { transientError } from "@/connection-errors";

/** The bots client of the signed-in Gateway. */
export function useBotsClient(): BotsClient {
  const core = useCore();
  return useMemo(() => createBotsClient(core.request), [core]);
}

/**
 * Whether this sign-in shows bots: the build's switch (`bots-flag.ts`) and the Gateway's `features.bots`, as last time
 * until the Gateway answers, so the drawer does not move its rows when the answer lands. `load` false reads the cache.
 */
export function useBotsShown(load = true): boolean {
  const core = useCore();
  const cache = useStored<boolean>("cache", "bots-served");
  const [served, setServed] = useState(() => ({ core, on: cache.load() ?? false }));
  useEffect(() => {
    if (!BOTS || !load) return;
    let active = true;
    core.me().then(
      (me) => {
        if (!active) return;
        cache.save(botsOn(me));
        setServed({ core, on: botsOn(me) });
      },
      () => undefined,
    );
    return () => { active = false; };
  }, [core, cache, load]);
  return BOTS && (served.core === core ? served.on : cache.load() ?? false);
}

/** Whether the person is an owner or admin of the organization: they may change its company bots (`bots_menu.rs`). */
export function useOrgAdmin(): boolean {
  const core = useCore();
  const [admin, setAdmin] = useState(false);
  useEffect(() => {
    let active = true;
    core.me().then((me) => { if (active) setAdmin(me.role === "owner" || me.role === "admin"); }, () => undefined);
    return () => { active = false; };
  }, [core]);
  return admin;
}

/** How many of a bot's newest runs its status reads: a run under way may sit under newer queued ones. */
const STATUS_RUNS = 3;

/**
 * The person's bots for the drawer and the list: Nexus apart, the others in the desktop's order, and the newest runs
 * of each one shown, for its status word. Read each time `opened` turns true; the list from last time shows meanwhile.
 * A Gateway that refuses with a lasting error forgets the cached list.
 */
export function useBots(opened: boolean, all = false) {
  const shown = useBotsShown(opened);
  const bots = useBotsClient();
  const cache = useStored<Bot[]>("cache", "bots");
  const [list, setList] = useState<Bot[]>(() => cache.load() ?? []);
  const [runs, setRuns] = useState<Record<string, RunCard[]>>({});
  const [error, setError] = useState<string>();
  const [loading, setLoading] = useState(false);
  const generation = useRef(0);

  const refresh = useCallback(() => {
    if (!shown) return;
    const mine = (generation.current += 1);
    setLoading(true);
    bots.list().then(
      (read) => {
        if (mine !== generation.current) return;
        cache.save(read);
        setList(read);
        setError(undefined);
        const { nexus, others } = sortBots(read);
        const wanted = [...(nexus ? [nexus] : []), ...(all ? others : others.slice(0, DRAWER_BOTS))];
        void Promise.all(
          wanted.map((bot) => bots.runs(bot.id, { limit: STATUS_RUNS }).then((page) => [bot.id, page.runs] as const, () => [bot.id, undefined] as const)),
        ).then((pairs) => {
          if (mine !== generation.current) return;
          setRuns(Object.fromEntries(pairs.filter((pair): pair is readonly [string, RunCard[]] => !!pair[1])));
        });
      },
      (e: unknown) => {
        if (mine !== generation.current) return;
        if (!transientError(e)) {
          cache.remove();
          setList([]);
        }
        setError(e instanceof Error ? e.message : String(e));
      },
    ).finally(() => { if (mine === generation.current) setLoading(false); });
  }, [shown, bots, cache, all]);

  useEffect(() => {
    // The organization changed under it: its cache is another's.
    setList(cache.load() ?? []);
    setRuns({});
  }, [cache]);
  useEffect(() => { if (opened) refresh(); }, [opened, refresh]);

  const sorted = useMemo(() => sortBots(list), [list]);
  return { shown, ...sorted, runs, error, loading, refresh };
}
