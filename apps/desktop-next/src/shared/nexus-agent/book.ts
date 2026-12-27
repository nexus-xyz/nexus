import type { Waiting } from './conversation'

// What went to Nexus and has no answer yet, and what waits behind it. The agent service keeps a question only together
// with its answer, so until then this is the one place that has it: after a reload, in another tab, and after a sleep.
// A question goes out once. Who finds one here that went out never sends it again, and only looks for its answer.

export interface Sent {
  /** Its Idempotency-Key. */
  key: string
  conversation: string
  turn: string
  /** The person's words, as they typed them. */
  text: string
  /** When it first went out and when it last did, by the service's clock, in ms. */
  at: number
  went: number
  /** No word came back, so it shows as not sent. The same words go out with the same key, since the service may have them. */
  unsure?: true
  /** The person stopped it. */
  stopped?: true
  /** It ended without an answer. The words stay for the person to send again. */
  error?: string
  /** The service says by its key what came of it, so the same words go out with the same key again. */
  again?: true
}

export interface Pages {
  sent: readonly Sent[]
  /** By conversation, in their order. */
  waiting: Readonly<Record<string, readonly Waiting[]>>
}

export interface Book {
  read(): Pages
  /** All tabs share the book, and one changes it at a time. */
  change(next: (pages: Pages) => Pages): Promise<void>
  /** This app is the one that sends the question with this key, until it lets go. Undefined: another one is. */
  claim(key: string): Promise<(() => void) | undefined>
  /** Another tab changed it. */
  heard(listener: () => void): void
}

export const EMPTY: Pages = { sent: [], waiting: {} }

/** For an app that is alone with its server. */
export function inMemory(): Book {
  let pages = EMPTY
  return { read: () => pages, change: async (next) => void (pages = next(pages)), claim: async () => () => {}, heard: () => {} }
}
