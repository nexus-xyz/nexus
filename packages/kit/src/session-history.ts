import type { ChatSessionSummary } from "./api";
import type { CoreClient } from "./core-client";

/** A session in the person's history: a chat. A client lists cloud sessions apart, from `GET /v1/sessions`. */
export interface UnifiedSession { source: "chat"; id: string; updatedAt: string; chat: ChatSessionSummary }

export interface ChatHistoryPage {
  sessions: UnifiedSession[];
  more: boolean;
  /** Why the page is partial. The next call reads from the same place. */
  error?: string;
}

/** A session's key in pins and the drawer's layout. A cloud session's (`cloud:<machine or cs_…>`) is its row's key. */
export const sessionKey = (session: { source: UnifiedSession["source"] | "cloud"; id: string }): string => `${session.source}:${session.id}`;

export function compareSessions(a: Pick<UnifiedSession, "source" | "id" | "updatedAt">, b: Pick<UnifiedSession, "source" | "id" | "updatedAt">): number {
  const moved = Date.parse(b.updatedAt) - Date.parse(a.updatedAt);
  return moved || (sessionKey(a) < sessionKey(b) ? 1 : sessionKey(a) > sessionKey(b) ? -1 : 0);
}

interface Position { cursor: string | undefined; done: boolean; rows: UnifiedSession[]; seen: ReadonlySet<string> }
const start = (): Position => ({ cursor: undefined, done: false, rows: [], seen: new Set() });
const cancelled = () => Object.assign(new Error("Session history loading was cancelled."), { name: "AbortError" });

/** The person's chats, newest activity first. A page that fails leaves the pager where it was. */
export function createChatHistory(core: Pick<CoreClient, "chatSessions">) {
  let position = start();
  let generation = 0;
  let pending: Promise<ChatHistoryPage> | undefined;

  const read = async ({ limit = 50, signal }: { limit?: number; signal?: AbortSignal } = {}): Promise<ChatHistoryPage> => {
    const count = Math.max(1, Math.min(100, Math.floor(limit)));
    const reading = generation;
    const seen = new Set(position.seen);
    let { cursor, done } = position;
    let rows = [...position.rows];
    const sessions: UnifiedSession[] = [];
    const check = () => { if (signal?.aborted || reading !== generation) throw cancelled(); };

    check();
    while (sessions.length < count) {
      if (!rows.length && !done) {
        try {
          const page = await core.chatSessions({ cursor, limit: Math.max(50, count) }, signal);
          const next = page.nextCursor || undefined;
          if (page.sessions.some((chat) => !Number.isFinite(Date.parse(chat.updatedAt))) || (next && (next === cursor || !page.sessions.length))) throw new Error("Session history returned an invalid page.");
          rows = page.sessions.map((chat) => ({ source: "chat", id: chat.id, updatedAt: chat.updatedAt, chat }));
          cursor = next;
          done = !next;
        } catch (reason) {
          check();
          return { sessions, more: true, error: reason instanceof Error ? reason.message : "Session history could not load." };
        }
        check();
      }
      const row = rows.shift();
      if (!row) break;
      const key = sessionKey(row);
      if (!seen.has(key)) { sessions.push(row); seen.add(key); }
    }
    position = { cursor, done, rows, seen };
    return { sessions, more: rows.length > 0 || !done };
  };

  return {
    next(options: { limit?: number; signal?: AbortSignal } = {}): Promise<ChatHistoryPage> {
      if (!pending) {
        const tracked = read(options).finally(() => { if (pending === tracked) pending = undefined; });
        pending = tracked;
      }
      return pending;
    },
    reset(): void { generation++; position = start(); pending = undefined; },
  };
}
