import type { createCoreClient } from "@nexus/kit";
import { compareSessions, createUnifiedHistory, sessionKey, type UnifiedSession as HistorySession } from "@nexus/kit/session-history";
import { useCallback, useMemo, useRef, useState } from "react";

export { sessionKey };
/** A session this phone's history holds: a chat. Cloud sessions come from their own list (`cloud-store.ts`). */
export type UnifiedSession = Extract<HistorySession, { source: "chat" }>;
type Core = ReturnType<typeof createCoreClient>;
export function sessionHref(session: Pick<UnifiedSession, "id" | "source">) {
  return { pathname: "/session/[id]" as const, params: { id: session.id, source: session.source } };
}
export const sessionTitle = (session: UnifiedSession): string => session.chat.title || "Untitled";

/** Each consumer owns its pager. A refresh that fails keeps the sessions already shown. */
export function useSessionHistory(core: Core, limit = 50) {
  const pager = useMemo(() => createUnifiedHistory(core, false, false), [core]);
  const [state, setState] = useState<{ owner: typeof pager; sessions: UnifiedSession[]; more: boolean; error?: string }>({ owner: pager, sessions: [], more: true });
  const active = state.owner === pager ? state : { owner: pager, sessions: [], more: true };
  const [loading, setLoading] = useState(false);
  const owner = useMemo(() => ({ pager, revision: 0, pending: false }), [pager]);
  const current = useRef(owner);
  current.current = owner;
  const load = useCallback(async (reset: boolean, quiet = false) => {
    if (current.current !== owner || (owner.pending && (!reset || quiet))) return;
    const generation = reset ? ++owner.revision : owner.revision;
    if (reset) pager.reset();
    owner.pending = true;
    setLoading(true);
    try {
      const page = await pager.next({ limit });
      if (current.current !== owner || generation !== owner.revision) return;
      const read = page.sessions.filter((session): session is UnifiedSession => session.source === "chat");
      setState((previous) => {
        const retained = previous.owner !== pager || (reset && !page.errors.length) ? [] : previous.sessions;
        const sessions = [...new Map([...retained, ...read].map((session) => [sessionKey(session), session])).values()].sort(compareSessions);
        return { owner: pager, sessions, more: page.more, error: page.errors.map((error) => error.message).join("\n") || undefined };
      });
    } catch (e) {
      if (current.current === owner && generation === owner.revision) setState((previous) => ({ ...(previous.owner === pager ? previous : { owner: pager, sessions: [], more: true }), error: e instanceof Error ? e.message : String(e) }));
    } finally {
      if (current.current === owner && generation === owner.revision) { owner.pending = false; setLoading(false); }
    }
  }, [pager, owner, limit]);
  const remove = (session: Pick<UnifiedSession, "source" | "id">) => setState((previous) => previous.owner === pager ? { ...previous, sessions: previous.sessions.filter((row) => sessionKey(row) !== sessionKey(session)) } : previous);
  return { ...active, loading, remove, refresh: useCallback(() => { void load(true); }, [load]), refreshQuiet: useCallback(() => { void load(true, true); }, [load]), loadMore: () => active.more && void load(false) };
}
