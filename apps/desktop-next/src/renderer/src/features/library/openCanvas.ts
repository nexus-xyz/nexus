import type { Units } from './exports'

// The design or the deck that is open: what the one who edits it (./edit) needs of its frame.

export interface OpenCanvas {
  kind: Units['kind']
  send(message: object): void
  /** The SHA-256 of what it shows, when the pages host says it. */
  source?: string
  /** The version it was loaded for. None: with what is not saved. */
  version?: number
  /** All that the person changed since it loaded, in the canvas's words. */
  changed: { edits?: unknown; tweaks?: unknown }
}
export interface Hand {
  /** The canvas stays as it is while it is edited, until `load` is another one. */
  holds: boolean
  /** `version`: that one. None: the latest, with what is not saved. */
  load?: { n: number; version?: number }
  /** Another canvas shows. */
  onCanvas(canvas: OpenCanvas | undefined): void
  /** The person changed something on it. `some`: also after what they took back. */
  onChange(canvas: OpenCanvas, said: unknown, some: boolean): void
}

/** After this long without the person using the page, what it says is not from them. A drag can take a while. */
const ACTS = 30_000
let last = 0
/** Called with every word of a page: a press in its frame counts for this window too. */
export const noteActed = () => navigator.userActivation?.isActive && (last = Date.now())
export const actedJustNow = () => (noteActed(), Date.now() - last < ACTS)
