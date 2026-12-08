import { CoreError, type CloudHistoryEventPage, type CloudMachine, type CoreClient, type Session } from "@nexus/kit";
import { useFocusEffect } from "expo-router";
import { useCallback, useRef, useState } from "react";
import { AppState } from "react-native";
import { cloudError, cloudResting, cloudRows, historyAfter, nextHistory, sessionMissing, type CloudRow } from "./cloud-sessions";

const PAGE_SIZE = 100;
const POLL_MS = 5_000;
/** How often a session at rest is read: stopped, failed or asleep, only a message wakes it. */
const REST_POLL_MS = 30_000;

const holds = (session: Session, machineId: string, thread?: string) =>
  session.agent !== "desktop" && session.machine?.id === machineId && (!thread || session.threadId === thread);

/**
 * The session Gateway started on machine `machineId` (a push names the machine), or null for a desktop session's machine.
 * A Gateway session's machine shares its id's tail (`cs_x` runs on `cm_x`), so that one session is read first; the list
 * is the fallback.
 */
export async function ownerOf(core: Pick<CoreClient, "cloudSession" | "cloudSessions">, machineId: string, thread: string | undefined, signal: AbortSignal): Promise<string | null> {
  if (machineId.startsWith("cm_")) {
    const guess = await core.cloudSession(`cs_${machineId.slice(3)}`, signal).catch(() => undefined);
    if (guess && holds(guess, machineId, thread)) return guess.id;
  }
  const sessions = await core.cloudSessions(signal).then(({ sessions }) => sessions, () => []);
  return sessions.find((session) => holds(session, machineId, thread))?.id ?? null;
}

/**
 * One cloud session, read again every 5 seconds while its screen is in front and the app is active, and every 30 while
 * it rests. After the first read, a read asks only for the events after the last one held. `id` is a session Gateway
 * started (`cs_…`), or a desktop session's machine (`cm_…`) with its thread (`thread`, else the machine's session).
 * `row` is what the list says of it: where it runs, and whether its machine is up.
 */
export function useCloudSession(core: CoreClient, id: string, thread?: string) {
  const [session, setSession] = useState<Session>();
  const [machine, setMachine] = useState<CloudMachine>();
  const [error, setError] = useState("");
  // Gateway does not hold this session in the signed-in organization: a push or a switch brought it from another one.
  const [missing, setMissing] = useState(false);
  const [page, setPage] = useState<CloudHistoryEventPage>();
  const [historyError, setHistoryError] = useState("");
  const [loadingEarlier, setLoadingEarlier] = useState(false);
  const [pollCount, setPollCount] = useState(0);
  const request = useRef<AbortController | undefined>(undefined);
  const refreshNow = useRef<() => void>(() => undefined);
  // The page shown, for the next read's `after`. Set with the page, so a read right after another sees it.
  const held = useRef<CloudHistoryEventPage | undefined>(undefined);
  // A push names a machine and its thread. When Gateway started that session, it is read as the session (`cs_…`), so a
  // message goes through Gateway's route; `owner` is looked for once.
  const owner = useRef<string | null | undefined>(id.startsWith("cs_") ? id : undefined);
  const [ownerId, setOwnerId] = useState<string | null | undefined>(owner.current);
  const byMachine = !ownerId;

  const showHistory = (next: CloudHistoryEventPage | undefined) => {
    held.current = next;
    setPage(next);
  };
  const updateHistory = (next: CloudHistoryEventPage, earlier = false) => showHistory(nextHistory(held.current, next, earlier));

  /** The machine's thread: the one named, else the machine's session, else its most recent thread with history. */
  const threadOf = async (found: CloudMachine, signal: AbortSignal) => {
    if (thread) return thread;
    if (found.sessionId) return found.sessionId;
    const { threads } = await core.cloudHistoryThreads(found.id, signal);
    return threads[0]?.threadId ?? null;
  };

  /** Reads the session and its new events. Resolves whether the session rests. */
  const read = useCallback(async (signal: AbortSignal): Promise<boolean> => {
    let resting = false;
    try {
      let machineId: string | null;
      let threadId: string | null;
      if (owner.current === undefined) {
        owner.current = await ownerOf(core, id, thread, signal);
        if (signal.aborted) return false;
        setOwnerId(owner.current);
      }
      if (!owner.current) {
        const found = await core.cloudMachine(id, signal);
        if (signal.aborted) return false;
        setMachine(found);
        resting = cloudResting(undefined, found);
        machineId = found.id;
        threadId = await threadOf(found, signal);
      } else {
        const found = await core.cloudSession(owner.current, signal);
        if (signal.aborted) return false;
        setSession(found);
        resting = cloudResting(found, found.machine);
        machineId = found.machine?.id ?? null;
        threadId = found.threadId;
      }
      if (signal.aborted) return false;
      setError("");
      setMissing(false);
      if (!machineId || !threadId) { showHistory(undefined); return resting; }
      try {
        const after = historyAfter(held.current, machineId, threadId);
        let latest = await core.cloudHistoryEvents(machineId, threadId, after === undefined ? { limit: PAGE_SIZE } : { after, limit: PAGE_SIZE }, signal);
        // More came than one page holds: the latest page takes the held events' place.
        if (!signal.aborted && after !== undefined && latest.lastSeq !== null && (latest.events.at(-1)?.seq ?? after) !== latest.lastSeq) {
          latest = await core.cloudHistoryEvents(machineId, threadId, { limit: PAGE_SIZE }, signal);
        }
        if (!signal.aborted) { updateHistory(latest); setHistoryError(""); }
      } catch (error) {
        if (signal.aborted) return false;
        if (error instanceof CoreError && (error.status === 403 || error.status === 404)) showHistory(undefined);
        setHistoryError(cloudError(error, "session"));
      }
    } catch (error) {
      if (signal.aborted) return false;
      if (error instanceof CoreError && (error.status === 403 || error.status === 404)) { setSession(undefined); setMachine(undefined); showHistory(undefined); }
      setMissing(sessionMissing(error));
      setError(cloudError(error, "session"));
    }
    return resting;
  }, [core, id, thread]);

  const refresh = useCallback(() => refreshNow.current(), []);

  useFocusEffect(useCallback(() => {
    const controller = new AbortController();
    request.current = controller;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let running = false;
    let again = false;
    const poll = async () => {
      if (controller.signal.aborted || AppState.currentState !== "active") return;
      // A refresh asked for during a read (after Send, Allow or Stop) runs right after it.
      if (running) { again = true; return; }
      clearTimeout(timer);
      running = true;
      let resting = false;
      try { resting = await read(controller.signal); }
      finally {
        if (!controller.signal.aborted && AppState.currentState === "active") setPollCount((count) => count + 1);
        running = false;
        if (again) { again = false; void poll(); }
        else if (!controller.signal.aborted && AppState.currentState === "active") timer = setTimeout(() => void poll(), resting ? REST_POLL_MS : POLL_MS);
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
        if (error instanceof CoreError && (error.status === 403 || error.status === 404)) showHistory(undefined);
        setHistoryError(cloudError(error, "session"));
      }
    } finally { setLoadingEarlier(false); }
  };

  const found = byMachine ? machine : session;
  const base = found ? (byMachine ? cloudRows([], [{ ...machine!, sessionId: machine!.sessionId ?? page?.threadId ?? null }])[0] : cloudRows([session!], [])[0]) : undefined;
  // The thread the history was read from is the one the person steers.
  const row: CloudRow | undefined = base ? { ...base, threadId: page?.threadId ?? base.threadId, machineId: page?.machineId ?? base.machineId } : undefined;
  return { session, machine, row, error, missing, page, historyError, more, loadingEarlier, loadEarlier, refresh, pollCount };
}
