import { COMPUTER_SESSIONS_ON_PHONE } from "./phone-sessions";

export const LAST_SESSION_PLACE = "last-session";

export type SessionPlace = { id: string; source: "chat" | "synced" };

export function launchSession(saved: SessionPlace | undefined) {
  if (!saved || typeof saved.id !== "string" || !/^[a-z0-9_-]{1,160}$/i.test(saved.id)) return "/session/new" as const;
  // A computer's session opens only while the phone shows them (`phone-sessions.ts`).
  if (saved.source !== "chat" && (saved.source !== "synced" || !COMPUTER_SESSIONS_ON_PHONE)) return "/session/new" as const;
  return { pathname: "/session/[id]" as const, params: { id: saved.id, source: saved.source } };
}
