import type { ControlledFrom, RemoteAsk, RemoteView } from '@shared/contract'

// What Remote control asks the person, one question at a time and in the GPUI app's words
// (crates/nexus-workbench/src/device_link/consent.rs, turn_on.rs, session_sync/control.rs).

export type Question =
  /** "Enable Remote control on this computer?": once, after a sign-in. */
  | { kind: 'consent' }
  /** A device the person signed in on asks to control this computer. */
  | { kind: 'control'; ask: RemoteAsk }
  /** A phone asks to turn Remote control on, while it is off. */
  | { kind: 'turn-on'; ask: RemoteAsk }

export const CONSENT_TITLE = 'Enable Remote control on this computer?'
export const CONSENT_BODY = "Nexus servers store your sessions, encrypted at rest and in transit, so any device you sign in on can show and control them. Nexus staff can't read them except to keep the service running or when the law requires it."
export const SIGN_IN_AGAIN = 'Sign in again first: Remote control asks for a sign-in within the last 18 hours.'
export const CONTROL_BODY = 'It can start sessions here, send messages, answer approvals and stop turns. Allow it only if you just signed in on it. You can remove it in Settings › This computer › Remote control.'
export const TURN_ON_BODY = 'Turn on Remote control to start and control sessions on this computer from your phone. You can turn it off in Settings › This computer › Remote control.'

/** "just now", "2 min ago", "3 h ago": as the engine says it (session_sync/control.rs `ago`). */
export function ago(at: number, now = Date.now()): string {
  const minutes = Math.floor(Math.max(0, now - at) / 60_000)
  if (minutes < 1) return 'just now'
  if (minutes < 60) return `${minutes} min ago`
  if (minutes < 1440) return `${Math.floor(minutes / 60)} h ago`
  return minutes < 2880 ? '1 day ago' : `${Math.floor(minutes / 1440)} days ago`
}

/** How long after a device's command ran here its session says so (session_sync/control.rs). */
export const CONTROLLED_RECENTLY_MS = 10 * 60_000

/** "Controlled from iPhone · 2 min ago", or null once that is no longer recent. */
export function controlledLine(from: ControlledFrom | null | undefined, now = Date.now()): string | null {
  if (!from || now - from.at >= CONTROLLED_RECENTLY_MS) return null
  return `Controlled from ${from.name?.trim() || 'another device'} · ${ago(from.at, now)}`
}

/** "Chrome on macOS", or what stands in for a device that Gateway names nothing. */
export const nameOf = (ask: RemoteAsk, otherwise = 'a device') => ask.name?.trim() || (ask.browser ? 'a browser' : otherwise)

export function titleOf(question: Question): string {
  if (question.kind === 'consent') return CONSENT_TITLE
  if (question.kind === 'control') return `Allow ${nameOf(question.ask)} to control this computer?`
  const name = question.ask.name?.trim()
  return name ? `${name} wants to use this computer` : 'Your phone wants to use this computer'
}

/** The key under which "Later" and "Not now" hold a question for this run. A new ask of the same device asks again. */
export const keyOf = (question: Question) => (question.kind === 'consent' ? 'consent' : `${question.kind}:${question.ask.deviceId}:${question.ask.askedAt}`)

/**
 * What to ask now, or null. A device that waits for the person comes first, then a phone that wants Remote control on,
 * then the question of the whole feature. `held`: what the person put off in this run.
 */
export function nextQuestion(view: RemoteView | null | undefined, held: ReadonlySet<string>): Question | null {
  const control = view?.control
  if (!view || view.blocked || !control?.available) return null
  const open = (question: Question) => !held.has(keyOf(question))
  for (const ask of control.asks ?? []) if (open({ kind: 'control', ask })) return { kind: 'control', ask }
  for (const ask of control.turnOnAsks ?? []) if (open({ kind: 'turn-on', ask })) return { kind: 'turn-on', ask }
  // An organization that keeps sessions end-to-end encrypted is never asked, and nor is one that has not said yet.
  if (control.consent === undefined && control.endToEnd === false && open({ kind: 'consent' })) return { kind: 'consent' }
  return null
}
