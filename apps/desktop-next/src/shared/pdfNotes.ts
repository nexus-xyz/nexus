// The notes a person leaves in a PDF, in the form that today's app keeps them in (nexus #2796, pdf_notes.rs): the page
// and the main process read the same files. Places are points from a page's top left as drawn, to 1/64 of a point.

export const MOST_NOTES = 5_000
/** Bytes of one card's words. */
export const MOST_TEXT = 20_000
export const MOST_POINTS = 200_000
export const PEN_WIDTH = 1.5
export const CARD_SIZE: readonly [number, number] = [150, 96]

export const HUES = ['apricot', 'ice', 'mint', 'iris', 'orchid'] as const
export type Hue = (typeof HUES)[number]
export type Pair = readonly [x: number, y: number]
export interface PagePoint {
  page: number
  x: number
  y: number
}
/** On the desk beside the pages, in pixels of the view. */
export interface DeskSpot {
  x: number
  y: number
}
export interface Ink {
  width: number
  strokes: readonly (readonly Pair[])[]
}
export interface Card {
  text: string
  /** From the passage's first line, so that it follows it. */
  offset: Pair
  size: Pair
  ink: Ink
}
export interface Passage {
  anchor: { quote: { exact: string; prefix: string; suffix: string }; position: { page: number; start: number } }
  at: PagePoint
  text: string
}
export type Kind = { kind: 'spot'; at: PagePoint } | ({ kind: 'passage' } & Passage) | { kind: 'desk'; at: DeskSpot } | { kind: 'ink'; page: number; ink: Ink }
export interface Note {
  id: string
  hue: Hue
  kind: Kind
  card: Card | null
  /** Seconds since 1970. */
  created: number
  edited: number
  /** Where it lies on the desk while it is off its page. */
  lifted?: DeskSpot
}

/** To 1/64 of a point: sums and differences stay exact. */
export const snap = (value: number) => (Number.isFinite(value) ? Math.round(value * 64) / 64 : 0)

class Damaged extends Error {}
const fail = (): never => {
  throw new Damaged()
}
const record = (value: unknown): Record<string, unknown> => (typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : fail())
const number = (value: unknown): number => (typeof value === 'number' && Number.isFinite(value) ? value : fail())
const whole = (value: unknown): number => (Number.isSafeInteger(value) && (value as number) >= 0 ? (value as number) : fail())
const text = (value: unknown): string => (typeof value === 'string' ? value : fail())
const pair = (value: unknown): Pair => (Array.isArray(value) && value.length === 2 ? [snap(number(value[0])), snap(number(value[1]))] : fail())
const desk = (value: unknown): DeskSpot => ({ x: snap(number(record(value).x)), y: snap(number(record(value).y)) })
const page = (value: unknown) => Math.max(whole(value), 1)
const point = (value: unknown): PagePoint => ({ page: page(record(value).page), ...desk(value) })

function ink(value: unknown): Ink {
  const { width, strokes } = record(value)
  const wide = number(width)
  const lines = (Array.isArray(strokes) ? strokes : fail()).map((stroke: unknown) => (Array.isArray(stroke) ? stroke : fail()).map(pair)).filter((stroke) => stroke.length)
  return { width: lines.length && wide > 0 ? snap(wide) : PEN_WIDTH, strokes: lines }
}
/** At most MOST_TEXT bytes, whole letters. */
function short(words: string): string {
  const all = new TextEncoder().encode(words)
  if (all.length <= MOST_TEXT) return words
  let end = MOST_TEXT
  while ((all[end]! & 0xc0) === 0x80) end--
  return new TextDecoder().decode(all.subarray(0, end))
}
export const newCard = (): Card => ({ text: '', offset: [0, 0], size: CARD_SIZE, ink: { width: PEN_WIDTH, strokes: [] } })
function card(value: unknown): Card {
  const { text: words, offset, size, ink: drawn } = record(value)
  const [wide, tall] = pair(size)
  return { text: short(text(words)), offset: pair(offset), size: [Math.max(wide, 1), Math.max(tall, 1)], ink: drawn === undefined ? newCard().ink : ink(drawn) }
}
function kind(value: unknown): Kind {
  const all = record(value)
  switch (all.kind) {
    case 'spot':
      return { kind: 'spot', at: point(all.at) }
    case 'desk':
      return { kind: 'desk', at: desk(all.at) }
    case 'ink':
      return { kind: 'ink', page: page(all.page), ink: ink(all.ink) }
    case 'passage': {
      const { quote, position } = record(all.anchor)
      const { exact, prefix = '', suffix = '' } = record(quote)
      const { page: on, start } = record(position)
      return { kind: 'passage', anchor: { quote: { exact: text(exact), prefix: text(prefix), suffix: text(suffix) }, position: { page: whole(on), start: whole(start) } }, at: point(all.at), text: text(all.text) }
    }
    default:
      return fail()
  }
}

/** A note as it is kept: whole and within bounds. Undefined for one that is damaged. */
export function noteOf(value: unknown): Note | undefined {
  try {
    const all = record(value)
    const what = kind(all.kind)
    const has = all.card === null || all.card === undefined ? null : card(all.card)
    // Ink on the page has no card, and a card on a page or on the desk is one.
    const own = what.kind === 'ink' ? null : what.kind === 'passage' ? has : { ...(has ?? newCard()), offset: [0, 0] as const }
    const lifted = all.lifted && own && what.kind !== 'desk' ? desk(all.lifted) : undefined
    return { id: text(all.id) || fail(), hue: HUES.includes(all.hue as Hue) ? (all.hue as Hue) : fail(), kind: what, card: own, created: whole(all.created), edited: whole(all.edited), ...(lifted && { lifted }) }
  } catch (error) {
    if (error instanceof Damaged) return
    throw error
  }
}

const inkPoints = ({ strokes }: Ink) => strokes.reduce((sum, stroke) => sum + stroke.length, 0)
export const pointsOf = ({ kind: what, card: own }: Note) => (what.kind === 'ink' ? inkPoints(what.ink) : 0) + (own ? inkPoints(own.ink) : 0)

/** As many as one PDF keeps. */
export function bounded(notes: readonly Note[]): Note[] {
  let points = 0
  const over = notes.findIndex((note, n) => n >= MOST_NOTES || (points += pointsOf(note)) > MOST_POINTS)
  return over < 0 ? [...notes] : notes.slice(0, over)
}
/**
 * What one writer changed since it last read or saved, so that two writers of a file do not undo each other. `save`
 * names this save, the same when it is sent again. A removal says which version of the note was seen.
 */
export interface NoteChange {
  save: string
  put: readonly Note[]
  remove: readonly { id: string; edited: number }[]
}

/** A newer version is neither removed nor replaced. On a tie the later save wins. */
export function applied(notes: readonly Note[], { put, remove }: NoteChange): Note[] {
  const all = new Map(notes.map((note) => [note.id, note]))
  for (const { id, edited } of remove) if ((all.get(id)?.edited ?? Infinity) <= edited) all.delete(id)
  for (const note of put) if ((all.get(note.id)?.edited ?? 0) <= note.edited) all.set(note.id, note)
  return [...all.values()]
}

const listed = <T>(value: unknown, one: (each: unknown) => T | undefined): T[] | undefined => {
  if (!Array.isArray(value) || value.length > MOST_NOTES) return
  const all = value.map(one)
  return all.includes(undefined) ? undefined : (all as T[])
}
/** Undefined unless all of it is whole and within bounds: nothing is cut from a change. */
export function changeOf(value: unknown): NoteChange | undefined {
  const { save, put, remove } = (value ?? {}) as Partial<Record<keyof NoteChange, unknown>>
  if (typeof save !== 'string' || !save || save.length > 64) return
  const puts = listed(put, noteOf)
  const removes = listed(remove, (each) => {
    const { id, edited } = (each ?? {}) as { id?: unknown; edited?: unknown }
    return typeof id === 'string' && id && Number.isSafeInteger(edited) ? { id, edited: edited as number } : undefined
  })
  return puts && removes && bounded(puts).length === puts.length ? { save, put: puts, remove: removes } : undefined
}

export const isNotesKey = (key: unknown): key is string => typeof key === 'string' && /^[0-9a-f]{1,12}-[0-9a-f]{32}$/.test(key)
