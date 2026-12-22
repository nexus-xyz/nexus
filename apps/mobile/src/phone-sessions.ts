/**
 * Which sessions this phone shows: cloud sessions and chats. A computer's own sessions stay on that computer, so the
 * phone lists, opens and steers none of them. With the switch off: no sealed ("synced") sessions in the lists or
 * search, no Gateway session server for computers, no "Enable Remote control on this phone?", and no pairing,
 * approval, trust, device notice or recovery screen. A consent, a pairing, a pin or a last-opened computer session kept
 * by an earlier build does nothing. Cloud sessions keep their own path (`use-cloud-list.ts`, `cloud-store.ts`,
 * `use-cloud-session.ts`: `GET /v1/sessions` and cloud history), as before the session server served them.
 *
 * One switch, off. The code it turns off is removed in a later change.
 *
 * Pure TypeScript with no React Native import, so vitest runs it.
 */
export const COMPUTER_SESSIONS_ON_PHONE: boolean = false;

/** The Settings pages that only serve a computer's sessions on this phone (`settings-map.ts`). */
export const COMPUTER_SESSION_PAGES: readonly string[] = ["/computers", "/recover-device"];

/** The rows this phone lists: a computer's sessions (`synced`) are left out while the switch is off. */
export function phoneSessions<T extends { source: string }>(rows: readonly T[]): T[] {
  return COMPUTER_SESSIONS_ON_PHONE ? [...rows] : rows.filter((row) => row.source !== "synced");
}
