import type { VoiceState } from './call'

// How the mark shows a call, as plain functions: its light and its ring carry the state and the voices. A port of
// crates/nexus-desktop-voice/src/motion.rs, which has them from the web kit. `clock` and `since` are in ms.

/** The mark's layers, from the rim (0) to the eye. */
export const LAYERS = 11
export const TICKS = 64
/** Thirty times a second: a mark this quiet needs no more, and the words that stream need the rest. */
export const FRAME = 33
const CROSS_FADE = 240
const BREATH = 2400
const TURN = 14_000
const REST = 600
/** A mark of 100 across has its ring at 85. */
const RADIUS = 85

const clamp = (value: number) => Math.min(1, Math.max(0, value))
const mix = (from: number, to: number, t: number) => from + (to - from) * t
const wave = (part: number) => (1 - Math.cos(2 * Math.PI * part)) / 2
const inward = (layer: number) => layer / (LAYERS - 1)

/** The level on its way to `target`: up in 40 ms, down in 180. With less motion only the light follows, over a second. */
export const follow = (level: number, target: number, dt: number, still: boolean) => level + (target - level) * (1 - Math.exp(-dt / (still ? 1000 : target > level ? 40 : 180)))
/** A spoken word's pulse goes down again. */
export const fade = (target: number, dt: number) => target * Math.exp(-dt / 240)

export interface Moment {
  level: number
  since: number
  clock: number
  /** Less motion: nothing moves, and only the light says it. */
  still: boolean
}

function light(state: VoiceState, { level, since, clock, still }: Moment): number {
  switch (state) {
    case 'listening':
      return 0.22 + 0.68 * level
    case 'speaking':
      return 0.3 + 0.6 * level
    case 'interrupted':
      return 0.5 - 0.28 * Math.min(1, since / 600)
    case 'ready':
      return still ? 0.35 : 0.35 + 0.15 * wave(clock / 5200)
    case 'ended':
      return 0.35
    default:
      return 0.5
  }
}

/** The light reaches the eye first. Thinking breathes from the eye to the rim. */
export function layerOpacity(state: VoiceState, layer: number, now: Moment): number {
  if (state === 'thinking') return now.still ? 0.6 : 1 - 0.65 * wave((now.clock - (LAYERS - 1 - layer) * 70) / BREATH)
  return 0.82 + 0.18 * clamp((light(state, now) - 0.35 * (1 - inward(layer))) / 0.65)
}

/** The eye draws in with the person's voice and breathes with Nexus's. The rim moves at most 1 %, the eye 4. */
export function layerScale(state: VoiceState, layer: number, { level, since, clock, still }: Moment): number {
  if (still) return 1
  const [u, loud] = [inward(layer), clamp(level)]
  if (state === 'listening') return 1 - loud * (0.004 + 0.032 * u)
  if (state === 'speaking') return 1 + loud * (0.006 + 0.03 * u) * Math.sin(2 * Math.PI * 1.5 * (clock / 1000) - 0.55 * (LAYERS - 1 - layer))
  if (state === 'interrupted') return 1 - 0.025 * u * Math.sin(Math.PI * Math.min(1, since / 600))
  return 1
}

const markOpacity = (state: VoiceState) => (state === 'muted' ? 0.4 : state === 'cant-hear' || state === 'poor' ? 0.38 : 1)
const RING: Partial<Record<VoiceState, number>> = { speaking: 0.45, listening: 0.28, thinking: 0.2 }

/** How long each tick of the ring is, in its units: 3 to 12 with the voice, each on a slow wave of its own. */
export function ringTicks(state: VoiceState, { level, clock, still }: Moment): number[] {
  return Array.from({ length: TICKS }, (_, k) => {
    if (still) return 3
    if (state === 'thinking') return 3 + 3 * wave(clock / BREATH)
    return 3 + 9 * clamp(level) * (0.55 + 0.45 * Math.sin(clock * (0.002 + 0.0007 * (k % 5)) + k * 2.4))
  })
}
/** The ring as one path. */
export const ringPath = (lengths: readonly number[]) =>
  lengths
    .map((length, k) => {
      const angle = (2 * Math.PI * k) / TICKS
      const at = (radius: number) => `${(Math.cos(angle) * radius).toFixed(2)},${(Math.sin(angle) * radius).toFixed(2)}`
      return `M${at(RADIUS)}L${at(RADIUS - length)}`
    })
    .join('')

/** A state whose mark comes to rest: then nothing draws. */
const rests = (state: VoiceState, still: boolean) => ['needs-you', 'muted', 'cant-hear', 'poor', 'ended'].includes(state) || (still && (state === 'ready' || state === 'thinking'))

export interface Frame {
  layers: { opacity: number; scale: number }[]
  mark: number
  ring: number
  ticks: number[]
  /** Degrees. */
  angle: number
}

/** The mark over time. */
export class MarkMotion {
  #state: VoiceState = 'ready'
  #was: VoiceState = 'ready'
  #changed = 0
  #clock = 0
  #level = 0
  #angle = 0
  #resting: { from: number; to: number; at: number } | undefined

  set(state: VoiceState) {
    if (state === this.#state) return
    this.#was = this.#state
    this.#state = state
    this.#changed = this.#clock
  }

  /** `dt` ms later, with a voice at `target`. */
  tick(dt: number, target: number, still: boolean): Frame & { moves: boolean } {
    this.#clock += dt
    this.#level = follow(this.#level, target, dt, still)
    const [state, was] = [this.#state, this.#was]
    const now: Moment = { level: this.#level, since: this.#clock - this.#changed, clock: this.#clock, still }
    const part = clamp(now.since / CROSS_FADE)
    const t = part * part * (3 - 2 * part)
    const at = (of: (state: VoiceState) => number) => (t >= 1 ? of(state) : mix(of(was), of(state), t))
    if (!still) this.#turn(dt)
    return {
      layers: Array.from({ length: LAYERS }, (_, layer) => ({ opacity: at((one) => layerOpacity(one, layer, now)), scale: at((one) => layerScale(one, layer, now)) })),
      mark: at(markOpacity),
      ring: at((one) => RING[one] ?? 0),
      ticks: ringTicks(state, now),
      angle: this.#angle,
      moves: !rests(state, still) || t < 1 || (!still && this.#angle % 60 !== 0),
    }
  }

  /** Only thinking turns it, once in 14 s. After that it goes on to the next sixth of a turn, where it looks as drawn. */
  #turn(dt: number) {
    if (this.#state === 'thinking') {
      this.#resting = undefined
      this.#angle = (this.#angle + (360 * dt) / TURN) % 360
    } else if (this.#angle % 60 !== 0) {
      this.#resting ??= { from: this.#angle, to: Math.ceil(this.#angle / 60) * 60, at: this.#clock }
      const { from, to, at } = this.#resting
      const part = Math.min(1, (this.#clock - at) / REST)
      this.#angle = part >= 1 ? to % 360 : mix(from, to, 1 - (1 - part) ** 3)
    }
  }
}
