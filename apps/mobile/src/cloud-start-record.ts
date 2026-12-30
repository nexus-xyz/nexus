import { useMemo, useSyncExternalStore } from "react";
import { useAuth } from "./auth";
import { load, removeNow, saveNow } from "./store";

/**
 * The names of the files a person added to a cloud start, kept on the phone until the files are sent: never their
 * contents. The files themselves live in memory (`cloud-start-files.ts`), so after the app closes, only this record can
 * say that they did not arrive. `waiting`: the machine was not ready yet. `failed`: the phone could not send them.
 * `unknown`: the send began, and no answer said how it ended.
 */
export type StartRecord = { names: string[]; state: "waiting" | "failed" | "unknown" };
export type StartRecords = {
  load: (id: string) => StartRecord | undefined;
  save: (id: string, record: StartRecord) => void;
  remove: (id: string) => void;
};

let version = 0;
const listeners = new Set<() => void>();
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
};
const changed = () => {
  version += 1;
  for (const listener of listeners) listener();
};

/** The signed-in organization's records, one key for each session. Sign-out removes them (`forgetAll`). */
export function useStartRecords(): StartRecords {
  const { org } = useAuth();
  return useMemo(() => {
    const key = (id: string) => `draft:${org}:cloud-start-files:${id}`;
    // Written before it returns: a send must not begin while the phone still holds "waiting".
    const write = (change: () => void) => {
      try { change(); } catch { /* Storage refused it: the files still go out, only the later notice is lost. */ }
      changed();
    };
    return {
      load: (id) => org ? load<StartRecord>(key(id)) : undefined,
      save: (id, record) => { if (org) write(() => saveNow(key(id), record)); },
      remove: (id) => { if (org) write(() => removeNow(key(id))); },
    };
  }, [org]);
}

/** Session `id`'s record, read again when any record changes. */
export function useStartRecord(records: StartRecords, id: string): StartRecord | undefined {
  const now = useSyncExternalStore(subscribe, () => version, () => version);
  // `now` says when a record changed.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  return useMemo(() => records.load(id), [records, id, now]);
}

/** "a.png, b.pdf and c.txt"; more than three files are two names "and N more". */
function listed(names: readonly string[]): string {
  if (names.length > 3) return `${names.slice(0, 2).join(", ")} and ${names.length - 2} more`;
  return names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : names[0] ?? "";
}

/** What the session's screen says of files that did not arrive, or may not have. It names no loss it does not know. */
export function lostFilesText({ names, state }: StartRecord): { title: string; body: string } {
  const one = names.length === 1;
  const it = one ? "it" : "them";
  const files = one ? names[0]! : `${names.length} files`;
  const list = one ? "." : `: ${listed(names)}.`;
  if (state === "unknown") return {
    title: `${files} may not have been sent`,
    body: `The phone got no answer, so the agent may not have ${it}${list} Check the transcript before you attach ${it} again.`,
  };
  const why = state === "waiting" ? "The app closed before the machine was ready" : `The phone couldn't send ${it}`;
  return { title: `${files} ${one ? "wasn't" : "weren't"} sent`, body: `${why}, so the agent doesn't have ${it}${list}` };
}
