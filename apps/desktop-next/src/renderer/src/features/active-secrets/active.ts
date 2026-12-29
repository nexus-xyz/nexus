import type { ActiveSecret } from '@shared/contract'

/** A secret file, with when it is gone on this computer's clock. */
export interface Held extends Omit<ActiveSecret, 'ms'> {
  until: number
}

export const heldFrom = (secrets: ActiveSecret[], now: number): Held[] => secrets.map(({ ms, ...one }) => ({ ...one, until: now + ms }))

/** What is still there. A file that could not be deleted stays past its time. */
export const stillHeld = (held: Held[], now: number) => held.filter((one) => one.failed || one.until > now)

/** Whole minutes, rounded up, until the last one. */
export function timeLeft(ms: number): string {
  const secs = Math.max(1, Math.ceil(ms / 1000))
  return secs < 60 ? `${secs}s left` : `${Math.ceil(secs / 60)} min left`
}

/** The service that a secret's name speaks of, among those that `known` has: `STRIPE_API_KEY`, `GOOGLE_DRIVE_TOKEN`. */
export function serviceIn(name: string, known: (id: string) => boolean): string | undefined {
  const words = name.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean)
  const pairs = words.slice(1).map((word, at) => words[at] + word)
  // One letter says nothing: `X_TOKEN` is anybody's.
  return [...pairs, ...words].find((word) => word.length > 1 && known(word))
}
