import type { Anchor, BoardAsk, PagePin } from '@shared/rest/pages'
import type { Units } from './exports'

// What a page's frame says about the spot a person picked in it, and what the app says back (`{nexusDesign: 1, …}`,
// the pages host's own words). The page is untrusted: everything it says is checked here, by itself it only marks a
// spot, and nothing goes out before the person presses a button of the app. Into the frame go places, never words.

/** Gateway's limits (GPUI page_comment_anchors.rs). */
const MAX_QUOTE = 2000
const CONTEXT = 64
/** The board that a pin on a part of a doc or a site names, as the GPUI app does. */
export const POINTED = 'page'
const PIN_KEYS = new Set(['board', 'x', 'y', 'at', 'tag', 'layer', 'path', 'px', 'py'])

export interface Box {
  x: number
  y: number
  w: number
  h: number
}
export type FromFrame =
  /** A passage is marked, or no longer. */
  | { type: 'passage'; anchor?: Anchor; box?: Box }
  /** A click with the canvas's Comment tool. */
  | { type: 'pin'; anchor: Anchor }
  | { type: 'pin-cancel' }
  /** A click on a thread's pin. */
  | { type: 'pin-open'; thread: string }
  /** The canvas can take pins now. A design names its boards, and a deck its slides and what to say at each. `source`: the SHA-256 of what it shows. */
  | { type: 'ready'; units?: Units; notes?: string[]; source?: string }
  /** Where the person is on the canvas, as the end of an address that opens there. */
  | { type: 'view'; place: string }
  /** The canvas's own Full view, a deck's Present and its Presenter view, and Escape with nothing on the canvas to clear. */
  | { type: 'fullscreen' | 'present' | 'presenter' | 'escape' }
  /** The canvas was changed (./edit/canvasSays.ts reads how). `some`: also a change that is not taken back by now. */
  | { type: 'change' | 'edits' | 'tweaks'; some: boolean }
  /** A board's menu asks Nexus for a change. The page's own scripts can say it too, so it only brings a question. */
  | { type: 'board'; ask: BoardAsk; board: string }

const record = (value: unknown): Record<string, unknown> | undefined => (typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : undefined)
const name = (value: unknown): value is string => typeof value === 'string' && value.trim() !== '' && [...value].length <= 200
const between = (value: unknown, least: number, most: number): value is number => typeof value === 'number' && Number.isFinite(value) && value >= least && value <= most

/** The pin, or undefined when a field is not as Gateway takes it. One bad or unknown field refuses it whole. */
export function pinOf(value: unknown): PagePin | undefined {
  const pin = record(value)
  if (!pin || Object.keys(pin).some((key) => !PIN_KEYS.has(key))) return undefined
  const { board, x, y, at, tag, layer, path, px, py } = pin
  if (!name(board) || !between(x, 0, 100_000) || !between(y, 0, 100_000)) return undefined
  if (at !== undefined && !(Number.isInteger(at) && between(at, 0, 2 ** 31 - 1))) return undefined
  if (tag !== undefined && !(typeof tag === 'string' && /^[a-z][a-z0-9:-]{0,40}$/.test(tag))) return undefined
  if (layer !== undefined && !name(layer)) return undefined
  if (path !== undefined && !(typeof path === 'string' && /^\d{1,5}(\.\d{1,5}){0,63}$/.test(path))) return undefined
  if ((px === undefined) !== (py === undefined) || (px !== undefined && !(between(px, 0, 1) && between(py, 0, 1)))) return undefined
  return { board, x, y, ...(at !== undefined && { at: at as number }), ...(tag !== undefined && { tag }), ...(layer !== undefined && { layer }), ...(path !== undefined && { path }), ...(px !== undefined && { px: px as number, py: py as number }) }
}

/** Words beside the passage: only its nearest end is of use, and none at all beats losing the comment. */
const beside = (value: unknown, end: 'start' | 'end') => {
  if (typeof value !== 'string' || !value) return undefined
  return end === 'end' ? value.slice(-CONTEXT) : value.slice(0, CONTEXT)
}

function boxOf(value: unknown): Box | undefined {
  const box = record(value)
  const [x, y, w, h] = [box?.x, box?.y, box?.w, box?.h]
  const fine = (n: unknown): n is number => between(n, -1e6, 1e6)
  return fine(x) && fine(y) && fine(w) && fine(h) ? { x, y, w, h } : undefined
}

const isAsk = (value: unknown): value is BoardAsk => value === 'regenerate' || value === 'variants' || value === 'keep'
/** No design has this many: a page that says so has its boards unnamed. */
const MAX_UNITS = 500
const MAX_NOTES = 8_000
/** A place on a design, with its panels open or closed, or a slide. */
const PLACE = /^(?:nx-view=-?\d+(?:\.\d+)?,-?\d+(?:\.\d+)?,\d+(?:\.\d+)?(?:&nx-panels=[01])?|nx-slide=\d{1,5})$/
const unitsOf = (kind: Units['kind'], names: unknown): Units | undefined => (Array.isArray(names) ? { kind, names: names.length <= MAX_UNITS && names.every(name) ? names : [] } : undefined)

/** What a frame said, or undefined when it is nothing we know. */
export function fromFrame(data: unknown): FromFrame | undefined {
  const said = record(data)
  if (said?.nexusDesign !== 1) return undefined
  if (said.type === 'select') {
    const { quote } = said
    if (typeof quote !== 'string' || !quote.trim() || quote.length > MAX_QUOTE) return { type: 'passage' }
    const [prefix, suffix] = [beside(said.prefix, 'end'), beside(said.suffix, 'start')]
    const box = boxOf(said.rect)
    return { type: 'passage', anchor: { quote, ...(prefix && { prefix }), ...(suffix && { suffix }) }, ...(box && { box }) }
  }
  if (said.type === 'pin') {
    const pin = pinOf(said.pin)
    return pin && { type: 'pin', anchor: { pin } }
  }
  if (said.type === 'pin-open') return typeof said.id === 'string' && /^[A-Za-z0-9_-]{1,64}$/.test(said.id) ? { type: 'pin-open', thread: said.id } : undefined
  if (said.type === 'pin-cancel' || said.type === 'fullscreen' || said.type === 'present' || said.type === 'presenter' || said.type === 'escape') return { type: said.type }
  if (said.type === 'ready') {
    const units = unitsOf('boards', said.artboards) ?? unitsOf('slides', said.slides)
    const { source, notes } = said
    return {
      type: 'ready',
      ...(units && { units }),
      ...(units?.kind === 'slides' && Array.isArray(notes) && { notes: units.names.map((_, at) => (typeof notes[at] === 'string' ? notes[at].slice(0, MAX_NOTES) : '')) }),
      ...(typeof source === 'string' && /^[0-9a-f]{64}$/.test(source) && { source }),
    }
  }
  if (said.type === 'view') return typeof said.hash === 'string' && PLACE.test(said.hash) ? { type: 'view', place: said.hash } : undefined
  if (said.type === 'change') return { type: 'change', some: true }
  if (said.type === 'edits') return { type: 'edits', some: Array.isArray(said.edits) && said.edits.length > 0 }
  if (said.type === 'tweaks') return { type: 'tweaks', some: Object.keys(record(said.values) ?? {}).length > 0 }
  if (said.type === 'board') return isAsk(said.ask) && typeof said.board === 'string' && /^[\w.:-]{1,64}$/.test(said.board) ? { type: 'board', ask: said.ask, board: said.board } : undefined
  return undefined
}

export interface Pinned {
  id: string
  pin: PagePin
  version: number
}
/** The pins as the canvas draws them: numbered by age. `exact`: made on the version that shows. */
export const pinsFor = (threads: readonly Pinned[], version: number, active?: string) => ({
  nexusDesign: 1,
  type: 'pins',
  pins: threads.map(({ id, pin, version: made }, at) => ({ ...pin, id, n: at + 1, exact: made === version })),
  active: active ?? null,
})

export const sameSpot = (a: Anchor | undefined, b: Anchor | undefined) => JSON.stringify(a) === JSON.stringify(b)
