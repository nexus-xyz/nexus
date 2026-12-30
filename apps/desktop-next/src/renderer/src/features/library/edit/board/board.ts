// A whiteboard is data: shapes by their id. Gateway checks each version of it, and the website and the pages host draw
// it too, so what a shape may be, and how it is written down, are a contract.

export const KINDS = ['rect', 'ellipse', 'diamond', 'sticky', 'text', 'connector', 'stroke', 'frame'] as const
export type Kind = (typeof KINDS)[number]
export const COLORS = ['ink', 'gray', 'ice', 'apricot', 'mint', 'iris', 'orchid', 'red'] as const
export type Color = (typeof COLORS)[number]
export const FILLS = ['none', 'tint', 'solid'] as const
export const SIZES = ['s', 'm', 'l', 'xl'] as const
export type Size = (typeof SIZES)[number]
export const ARROWS = ['none', 'end', 'start', 'both'] as const
export const ROUTES = ['straight', 'elbow'] as const

export interface Point {
  x: number
  y: number
}
export interface Box extends Point {
  w: number
  h: number
}
/** An end of a connector: on a shape, which it then follows, or at a point. */
export type End = { shape: string } | Point

export interface Shape extends Partial<Box> {
  type: Kind
  /** Degrees, clockwise. */
  rotation?: number
  /** Shapes lie in the order of these keys. Frames lie under all others. */
  z: string
  color: Color
  fill?: (typeof FILLS)[number]
  size?: Size
  text?: string
  /** The frame it is in. */
  parent?: string
  from?: End
  to?: End
  arrows?: (typeof ARROWS)[number]
  route?: (typeof ROUTES)[number]
  /** Of a stroke: x and y in turn, from its own corner. */
  points?: number[]
}
export type Shapes = Readonly<Record<string, Shape>>
export interface Board {
  shapes: Shapes
  /** The plan that Nexus laid it out by. It is kept as it is. */
  layout?: unknown
}

export const MOST_LETTERS = 4_000
/** Two numbers each. */
const MOST_POINTS = 2_000
const FAR = 1_000_000
const LARGE = 100_000

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value)
const within = (value: unknown, least: number, most: number) => typeof value === 'number' && value >= least && value <= most
const oneOf = (all: readonly string[], value: unknown) => value === undefined || all.includes(value as string)
export const shapeAt = (shapes: Shapes, id: string | undefined): Shape | undefined => (id !== undefined && Object.hasOwn(shapes, id) ? shapes[id] : undefined)

/** The board of a page's source. Throws when it is none: an editor that began with an empty one would save that. */
export function parse(source: string): Board {
  const value: unknown = JSON.parse(source)
  if (!isObject(value) || value.kind !== 'board' || value.version !== 1 || !isObject(value.shapes) || !Object.values(value.shapes).every(isObject)) throw new Error("This whiteboard can't be read. Update Nexus and try again.")
  return { shapes: value.shapes as Record<string, Shape>, ...(value.layout !== undefined && { layout: value.layout }) }
}

const isEnd = (end: unknown) => isObject(end) && (typeof end.shape === 'string' || (within(end.x, -FAR, FAR) && within(end.y, -FAR, FAR)))
/** Whether Gateway takes a shape like this. What it points to is not looked at: `whole` does that. */
export function isShape(value: unknown): value is Shape {
  if (!isObject(value) || !KINDS.includes(value.type as Kind) || !COLORS.includes(value.color as Color) || typeof value.z !== 'string' || !/^[0-9A-Za-z]{1,64}$/.test(value.z)) return false
  if (!oneOf(FILLS, value.fill) || !oneOf(SIZES, value.size) || !oneOf(ARROWS, value.arrows) || !oneOf(ROUTES, value.route)) return false
  if (value.text !== undefined && (typeof value.text !== 'string' || [...value.text].length > MOST_LETTERS)) return false
  if (value.rotation !== undefined && !within(value.rotation, -360, 360)) return false
  if (value.type === 'connector') return isEnd(value.from) && isEnd(value.to)
  if (!within(value.x, -FAR, FAR) || !within(value.y, -FAR, FAR) || !within(value.w, 0, LARGE) || !within(value.h, 0, LARGE)) return false
  const { points } = value
  return value.type !== 'stroke' || (Array.isArray(points) && points.length >= 2 && points.length % 2 === 0 && points.length <= MOST_POINTS * 2 && points.every((one) => within(one, -FAR, FAR)))
}

/** Without what two people at once can leave behind: a connector to a shape that is gone, and a frame that is none. */
export function whole({ shapes, ...rest }: Board): Board {
  const holds = (end: End | undefined) => {
    if (!end || !('shape' in end)) return true
    const to = shapeAt(shapes, end.shape)
    return !!to && to.type !== 'connector'
  }
  const kept: Record<string, Shape> = {}
  for (const [id, shape] of Object.entries(shapes)) {
    if (shape.type === 'connector' && !(holds(shape.from) && holds(shape.to))) continue
    if (shape.parent === undefined || shapeAt(shapes, shape.parent)?.type === 'frame') kept[id] = shape
    else {
      const { parent: _, ...free } = shape
      kept[id] = free
    }
  }
  return { ...rest, shapes: kept }
}

/** To hundredths, as Gateway rounds. Never -0. */
const rounded = (value: number) => Math.floor(value * 100 + 0.5) / 100 || 0
function inOrder(value: unknown): unknown {
  if (typeof value === 'number') return rounded(value)
  if (Array.isArray(value)) return value.map(inOrder)
  if (!isObject(value)) return value
  return Object.fromEntries(
    Object.keys(value)
      .sort()
      .flatMap((key) => (value[key] === undefined ? [] : [[key, inOrder(value[key])]])),
  )
}
/** The source of a board, letter for letter as Gateway writes it: one shape on a line, all names in order. */
export function sourceOf({ shapes, layout }: Board): string {
  const lines = Object.keys(shapes)
    .sort()
    .map((id) => `    ${JSON.stringify(id)}: ${JSON.stringify(inOrder(shapes[id]))}`)
  const plan = layout === undefined ? '' : `  "layout": ${JSON.stringify(inOrder(layout))},\n`
  return `{\n  "kind": "board",\n${plan}  "shapes": ${lines.length ? `{\n${lines.join(',\n')}\n  }` : '{}'},\n  "version": 1\n}\n`
}

// ---- What lies over what

const DIGITS = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz'
const LONG = 4
const MOST_KEY = DIGITS.length ** LONG - 1
/** The first letters of a key, as a number. */
const numberOf = (key: string) => [...key.slice(0, LONG).padEnd(LONG, '0')].reduce((sum, letter) => sum * DIGITS.length + DIGITS.indexOf(letter), 0)
function keyOf(number: number): string {
  let key = ''
  for (let n = 0, left = number; n < LONG; n++, left = Math.floor(left / DIGITS.length)) key = DIGITS[left % DIGITS.length] + key
  // Under a key that ends in 0 there may be no room, so none does.
  return key.endsWith('0') ? `${key}V` : key
}
/** A key over `key`, which is the highest. */
const over = (key: string) => (numberOf(key) < MOST_KEY ? keyOf(numberOf(key) + 1) : `${key}V`)
/** A key under `key`, which is the lowest. */
const under = (key: string) => (numberOf(key) > 0 ? keyOf(numberOf(key) - 1) : `0${key}`)

/** As many keys as asked for, in their order: over all shapes, or under them. */
export function keys(shapes: Shapes, count: number, where: 'front' | 'back' = 'front'): string[] {
  let edge: string | undefined
  for (const { z } of Object.values(shapes)) if (edge === undefined || (where === 'front' ? z > edge : z < edge)) edge = z
  const made: string[] = []
  for (let n = 0; n < count; n++) {
    edge = edge === undefined ? 'V' : where === 'front' ? over(edge) : under(edge)
    made.push(edge)
  }
  return where === 'front' ? made : made.reverse()
}

/** From the lowest to the highest. */
export const inLayers = (shapes: Shapes): [string, Shape][] =>
  Object.entries(shapes).sort(([idA, a], [idB, b]) => {
    if ((a.type === 'frame') !== (b.type === 'frame')) return a.type === 'frame' ? -1 : 1
    return a.z < b.z ? -1 : a.z > b.z ? 1 : idA < idB ? -1 : 1
  })
