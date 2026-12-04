/**
 * Settings opens as a page sheet on iPhone, as ChatGPT's and Claude's do: the chat or sidebar under it scales back, a
 * swipe down closes it, and the pages Settings drills into push inside the sheet. The whole `(main)` stack is the sheet
 * when it opens for Settings, not Settings alone: react-native-screens puts a page pushed after a sheet in the same
 * stack under the sheet. Opened for any other page, `(main)` still slides in full screen (`(app)/_layout.tsx`), and
 * Android keeps Material's full-screen push.
 *
 * The `(main)` route Expo Router pushes holds no trace of the page it opened at (no nested state, no path), so the
 * link that opens Settings says so first (`markSettingsSheet`), and the stack's route decides once, on its first
 * render, and keeps that while pages push and pop inside it. No React Native, so vitest runs it.
 */

/** How long a mark waits for the stack it was made for: the push renders well within it. */
const MARK_MS = 1000;

let markedUntil = 0;
const decided = new Map<string, boolean>();

/** Call right before navigating to Settings: the `(main)` stack pushed next is the sheet. */
export function markSettingsSheet(now = Date.now()): void {
  markedUntil = now + MARK_MS;
}

/** Whether the `(main)` route `key` is the Settings sheet on `os`: decided the first time it is asked, then kept. */
export function isSettingsSheet(key: string, os: string, now = Date.now()): boolean {
  const known = decided.get(key);
  if (known !== undefined) return known;
  const sheet = os === "ios" && now <= markedUntil;
  markedUntil = 0;
  decided.set(key, sheet);
  return sheet;
}
