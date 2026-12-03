import { CoreError, type CloudHistoryEventPage, type CloudMachine, type CoreClient, type Session } from "@nexus/kit";
import { mergeCloudHistoryEvents } from "@nexus/kit/cloud-session-helpers";
import { useFocusEffect } from "expo-router";
import { useCallback, useRef, useState } from "react";
import { AppState } from "react-native";
import { cloudError, cloudRows, type CloudRow } from "./cloud-sessions";

const PAGE_SIZE = 100;
const POLL_MS = 5_000;

/**
 * One cloud session, read again every 5 seconds while its screen is in front and the app is active. `id` is a session
 * Gateway started (`cs_…`), or a desktop session's machine (`cm_…`) with its thread (`thread`, else the machine's
 * session). `row` is what the list says of it: where it runs, and whether its machine is up.
 */
export function useCloudSession(core: CoreClient, id: string, thread?: string) {
  const [session, setSession] = useState<Session>();
  const [machine, setMachine] = useState<CloudMachine>();
  const [error, setError] = useState("");
  const [page, setPage] = useState<CloudHistoryEventPage>();
  const [historyError, setHistoryError] = useState("");
  const [loadingEarlier, setLoadingEarlier] = useState(false);
  const request = useRef<AbortController | undefined>(undefined);
  const refreshNow = useRef<() => void>(() => undefined);
  // A push names a machine and its thread. When Gateway started that session, it is read as the session (`cs_…`), so a
  // message goes through Gateway's route; `owner` is looked for once.
  const owner = useRef<string | null | undefined>(id.startsWith("cs_") ? id : undefined);
  const [ownerId, setOwnerId] = useState<string | null | undefined>(owner.current);
  const byMachine = !ownerId;

  const updateHistory = (next: CloudHistoryEventPage, earlier = false) => {
    setPage((held) => {
      const sameThread = held?.machineId === next.machineId && held.threadId === next.threadId;
      if (earlier && (!sameThread || !held.enabled)) return held;
      if (!next.enabled || !sameThread || !held.events.length) return next;
      if (next.firstSeq === null && !earlier) return next;
      const first = next.events[0]?.seq;
      const last = held.events.at(-1)?.seq;
      if (!earlier && first !== undefined && last !== undefined && first > last + 1) return next;
      return {
        ...(earlier ? held : next),
        events: mergeCloudHistoryEvents(held.events, next.events).filter((event) => next.firstSeq === null || event.seq >= next.firstSeq),
      };
    });
  };

  /** The machine's thread: the one named, else the machine's session, else its most recent thread with history. */
  const threadOf = async (found: CloudMachine, signal: AbortSignal) => {
    if (thread) return thread;
    if (found.sessionId) return found.sessionId;
    const { threads } = await core.cloudHistoryThreads(found.id, signal);
    return threads[0]?.threadId ?? null;
  };

  const read = useCallback(async (signal: AbortSignal) => {
    try {
      let machineId: string | null;
      let threadId: string | null;
      if (owner.current === undefined) {
        const sessions = await core.cloudSessions(signal).then(({ sessions }) => sessions, () => []);
        if (signal.aborted) return;
        owner.current = sessions.find((session) => session.machine?.id === id && (!thread || session.threadId === thread))?.id ?? null;
        setOwnerId(owner.current);
      }
      if (!owner.current) {
        const found = await core.cloudMachine(id, signal);
        if (signal.aborted) return;
        setMachine(found);
        machineId = found.id;
        threadId = await threadOf(found, signal);
      } else {
        const found = await core.cloudSession(owner.current, signal);
        if (signal.aborted) return;
        setSession(found);
        machineId = found.machine?.id ?? null;
        threadId = found.threadId;
      }
      if (signal.aborted) return;
      setError("");
      if (!machineId || !threadId) { setPage(undefined); return; }
      try {
        const latest = await core.cloudHistoryEvents(machineId, threadId, { limit: PAGE_SIZE }, signal);
        if (!signal.aborted) { updateHistory(latest); setHistoryError(""); }
      } catch (error) {
        if (signal.aborted) return;
        if (error instanceof CoreError && (error.status === 403 || error.status === 404)) setPage(undefined);
        setHistoryError(cloudError(error));
      }
    } catch (error) {
      if (signal.aborted) return;
      if (error instanceof CoreError && (error.status === 403 || error.status === 404)) { setSession(undefined); setMachine(undefined); setPage(undefined); }
      setError(cloudError(error));
    }
  }, [core, id, thread]);

  const refresh = useCallback(() => refreshNow.current(), []);

  useFocusEffect(useCallback(() => {
    const controller = new AbortController();
    request.current = controller;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let running = false;
    const poll = async () => {
      if (running || controller.signal.aborted || AppState.currentState !== "active") return;
      clearTimeout(timer);
      running = true;
      try { await read(controller.signal); }
      finally {
        running = false;
        if (!controller.signal.aborted && AppState.currentState === "active") timer = setTimeout(() => void poll(), POLL_MS);
      }
    };
    refreshNow.current = () => { void poll(); };
    void poll();
    const listener = AppState.addEventListener("change", () => {
      if (AppState.currentState === "active") void poll();
      else clearTimeout(timer);
    });
    return () => { controller.abort(); clearTimeout(timer); listener.remove(); };
  }, [read]));

  const before = page?.events[0]?.seq;
  const more = before !== undefined && page?.firstSeq != null && before > page.firstSeq;
  const loadEarlier = async () => {
    const signal = request.current?.signal;
    if (!more || loadingEarlier || !page || !signal || signal.aborted) return;
    setLoadingEarlier(true);
    try {
      const older = await core.cloudHistoryEvents(page.machineId, page.threadId, { before, limit: PAGE_SIZE }, signal);
      if (!signal.aborted) { updateHistory(older, true); setHistoryError(""); }
    } catch (error) {
      if (!signal.aborted) {
        if (error instanceof CoreError && (error.status === 403 || error.status === 404)) setPage(undefined);
        setHistoryError(cloudError(error));
      }
    } finally { setLoadingEarlier(false); }
  };

  const found = byMachine ? machine : session;
  const base = found ? (byMachine ? cloudRows([], [{ ...machine!, sessionId: machine!.sessionId ?? page?.threadId ?? null }])[0] : cloudRows([session!], [])[0]) : undefined;
  // The thread the history was read from is the one the person steers.
  const row: CloudRow | undefined = base ? { ...base, threadId: page?.threadId ?? base.threadId, machineId: page?.machineId ?? base.machineId } : undefined;
  return { session, machine, row, error, page, historyError, more, loadingEarlier, loadEarlier, refresh };
}
