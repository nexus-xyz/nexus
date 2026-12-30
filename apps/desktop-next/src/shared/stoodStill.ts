// Notices when a process of the app stood still: a clock that should tick twice a second and came late. It runs in the
// page, in main and in the host, and main writes what they tell to the app's log (src/main/stoodStill.ts).

/** Shorter than this is not noted. */
export const STILL = 2_000
const TICK = 500

/** All that a note may say of what the app did. A fixed list: nothing of the person's can get into it. */
export const DOINGS = {
  starting: 'as it started',
  session: 'as a session opened',
  view: 'as another view opened',
  scrolling: 'while the person scrolled',
  typing: 'while the person typed',
  asked: 'as a call from a window came in',
  nothing: 'with nothing asked of it',
} as const
export type Doing = keyof typeof DOINGS

/** What the longest piece of code was started by. */
export const CAUSES = {
  message: 'messages from the engine or a server',
  timer: 'a timer',
  frame: 'the next picture',
  input: 'a key, the mouse or another event',
  promise: 'an answer that came in',
  other: 'other code',
} as const
export type Cause = keyof typeof CAUSES

export interface Late {
  /** `picture`: the page ran, and its picture did not come. */
  who: 'page' | 'picture' | 'main' | 'host'
  /** At least this long: a stop begins somewhere between two ticks. */
  ms: number
  /** When it went on, by `Date.now()`. */
  until: number
  /** Processor time that the process had meanwhile, in ms. Null: not known. */
  worked: number | null
  doing: Doing
  /** Of the page: how long its code and its layout took, and the longest piece of code by its place in our own build. */
  code?: { script: number; layout: number; cause: Cause; place: string | null }
}

export interface ClockOptions {
  /** Processor time of this process so far, in ms. */
  worked(): number | null
  late(ms: number, until: number, worked: number | null): void
}

/** Starts the clock. What it returns starts the count again: nobody was late in the time before. */
export function startClock({ worked, late }: ClockOptions): () => void {
  let last = performance.now()
  let spent = worked()
  const again = () => {
    last = performance.now()
    spent = worked()
  }
  setInterval(() => {
    const ms = performance.now() - last - TICK
    const before = spent
    again()
    if (ms >= STILL) late(Math.round(ms), Date.now(), before === null || spent === null ? null : Math.round(spent - before))
  }, TICK)
  return again
}

const isTime = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value) && value >= 0
/** A file of our own build, and the place in it. */
export const PLACE = /^[\w-]{1,60}\.js:\d{1,9}$/

/** What a page tells, with only what a note may hold. Null: it is not a note. */
export function readLate(told: unknown): Late | null {
  if (typeof told !== 'object' || told === null) return null
  const { who, ms, until, worked, doing, code } = told as Record<string, unknown>
  if ((who !== 'page' && who !== 'picture') || !isTime(ms) || ms < STILL || !isTime(until) || typeof doing !== 'string' || !Object.hasOwn(DOINGS, doing)) return null
  const late: Late = { who, ms, until, worked: isTime(worked) ? worked : null, doing: doing as Doing }
  if (typeof code !== 'object' || code === null) return late
  const { script, layout, cause, place } = code as Record<string, unknown>
  if (!isTime(script) || !isTime(layout) || typeof cause !== 'string' || !Object.hasOwn(CAUSES, cause)) return late
  return { ...late, code: { script, layout, cause: cause as Cause, place: typeof place === 'string' && PLACE.test(place) ? place : null } }
}
