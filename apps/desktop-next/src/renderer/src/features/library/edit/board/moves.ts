import { type Box, type End, inLayers, isShape, type Kind, keys, type Point, type Shape, type Shapes, shapeAt } from './board'
import { around, boxOf, heightOf, holds, middleOf, roomOf, roomOfAll, touches } from './places'

// What a person does to the shapes of a whiteboard. Each answers what changes, and changes nothing itself.

/** New values of some fields. Undefined takes a field away. */
export type Patch = { [K in keyof Shape]?: Shape[K] | undefined }
export type Patches = Record<string, Patch>

const free = (end: End | undefined): end is Point => !!end && 'x' in end
const moveEnd = (end: End | undefined, x: number, y: number): End | undefined => (free(end) ? { x: end.x + x, y: end.y + y } : end)
const isOn = (end: End | undefined, on: ReadonlySet<string>) => !!end && 'shape' in end && on.has(end.shape)

/** These, and what is in the frames among them. */
export function withInside(shapes: Shapes, ids: Iterable<string>): Set<string> {
  const all = new Set(ids)
  for (const [id, { parent }] of Object.entries(shapes)) if (parent !== undefined && all.has(parent)) all.add(id)
  return all
}

/** What is on top at a place, of those that `may` say yes to. */
function topAt(shapes: Shapes, may: (id: string, shape: Shape) => boolean): string | undefined {
  return inLayers(Object.fromEntries(Object.entries(shapes).filter((one) => may(...one)))).at(-1)?.[0]
}
/** The shape that a connector's end at `at` holds on to. */
export const holdAt = (shapes: Shapes, at: Point, not: readonly (string | undefined)[] = []): string | undefined =>
  topAt(shapes, (id, shape) => {
    if (shape.type === 'connector' || shape.type === 'stroke' || not.includes(id)) return false
    const room = roomOf(shape, shapes)
    return !!room && holds(room, at, 6)
  })
/** Finds the frame that a shape is in, by its middle. */
export function framesOf(shapes: Shapes, not?: ReadonlySet<string>): (shape: Shape) => string | undefined {
  const frames = inLayers(Object.fromEntries(Object.entries(shapes).filter(([id, { type }]) => type === 'frame' && !not?.has(id)))).reverse()
  return (shape) => {
    if (!frames.length || shape.type === 'frame' || shape.type === 'connector') return undefined
    const room = roomOf(shape, shapes)
    return room && frames.find(([, frame]) => holds(boxOf(frame), middleOf(room)))?.[0]
  }
}
export const inBox = (shapes: Shapes, box: Box) =>
  Object.keys(shapes).filter((id) => {
    const room = roomOf(shapes[id]!, shapes)
    return room && touches(room, box)
  })

/** From where they were in `from`, so that a long drag adds up no rounding. A shape joins the frame it comes into. */
export function moved(from: Shapes, ids: readonly string[], x: number, y: number): Patches {
  const all = withInside(from, ids)
  const patches: Patches = {}
  const after: Record<string, Shape> = { ...from }
  for (const id of all) {
    const shape = shapeAt(from, id)
    if (!shape) continue
    patches[id] = shape.type === 'connector' ? { from: moveEnd(shape.from, x, y), to: moveEnd(shape.to, x, y) } : { x: (shape.x ?? 0) + x, y: (shape.y ?? 0) + y }
    after[id] = { ...shape, ...patches[id] } as Shape
  }
  const frameOf = framesOf(after, all)
  for (const id of ids) {
    const shape = shapeAt(after, id)
    // What goes along with its frame stays in it.
    if (!shape || shape.type === 'frame' || shape.type === 'connector' || (shape.parent !== undefined && all.has(shape.parent))) continue
    const parent = frameOf(shape)
    if (parent !== shape.parent) patches[id] = { ...patches[id], parent }
  }
  return patches
}

export const GRIPS = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'] as const
export type Grip = (typeof GRIPS)[number]
/** The least that a box gets. */
const LEAST = 8
/** `box` with one of its grips dragged. `keep`: it stays as wide for its height as it is. */
export function stretched(box: Box, grip: Grip, x: number, y: number, keep = false): Box {
  const across = grip.includes('e') ? 1 : grip.includes('w') ? -1 : 0
  const down = grip.includes('s') ? 1 : grip.includes('n') ? -1 : 0
  let [w, h] = [box.w + across * x, box.h + down * y]
  if (keep && box.w > 0 && box.h > 0) {
    const [wide, high] = [w / box.w, h / box.h]
    const by = !down ? wide : !across ? high : Math.abs(wide) > Math.abs(high) ? wide : high
    ;[w, h] = [box.w * by, box.h * by]
  }
  ;[w, h] = [Math.max(LEAST, w), Math.max(LEAST, h)]
  // The other side stays where it is.
  return { x: across < 0 ? box.x + box.w - w : box.x, y: down < 0 ? box.y + box.h - h : box.y, w, h }
}
/** These, which stood in `was`, made to stand in `now`. */
export function resized(from: Shapes, ids: readonly string[], was: Box, now: Box): Patches {
  const [across, down] = [was.w > 0 ? now.w / was.w : 1, was.h > 0 ? now.h / was.h : 1]
  const at = ({ x, y }: Point): Point => ({ x: now.x + (x - was.x) * across, y: now.y + (y - was.y) * down })
  const patches: Patches = {}
  for (const id of ids) {
    const shape = shapeAt(from, id)
    if (!shape) continue
    if (shape.type === 'connector') {
      const end = (one: End | undefined) => (free(one) ? at(one) : one)
      patches[id] = { from: end(shape.from), to: end(shape.to) }
      continue
    }
    const box = boxOf(shape)
    const [w, h] = [Math.max(1, box.w * across), Math.max(1, box.h * down)]
    patches[id] = {
      ...at(box),
      w,
      // The words of a text always have the room they need.
      h: shape.type === 'text' && shape.text ? Math.max(h, heightOf(shape.text, w, shape.size)) : h,
      ...(shape.points && { points: shape.points.map((one, n) => one * (n % 2 ? down : across)) }),
    }
  }
  return patches
}
/** The turn of a shape whose handle is dragged to `at`. `steps`: by 15 degrees. */
export function turnTo({ x, y }: Point, at: Point, steps = false): number {
  const degrees = (Math.atan2(at.x - x, y - at.y) * 180) / Math.PI
  return steps ? Math.round(degrees / 15) * 15 : Math.round(degrees * 10) / 10
}

export type Side = 'left' | 'center' | 'right' | 'top' | 'middle' | 'bottom'
export function aligned(shapes: Shapes, ids: readonly string[], side: Side): Patches {
  const all = roomOfAll(shapes, ids)
  const patches: Patches = {}
  for (const id of ids) {
    const shape = shapeAt(shapes, id)
    const room = shape && shape.type !== 'connector' && roomOf(shape, shapes)
    if (!all || !room) continue
    const x = side === 'left' ? all.x - room.x : side === 'right' ? all.x + all.w - room.x - room.w : side === 'center' ? all.x + all.w / 2 - room.x - room.w / 2 : 0
    const y = side === 'top' ? all.y - room.y : side === 'bottom' ? all.y + all.h - room.y - room.h : side === 'middle' ? all.y + all.h / 2 - room.y - room.h / 2 : 0
    if (x || y) patches[id] = { x: (shape.x ?? 0) + x, y: (shape.y ?? 0) + y }
  }
  return patches
}
/** To the front or the back, in the order they have among each other. */
export function layered(shapes: Shapes, ids: readonly string[], where: 'front' | 'back'): Patches {
  const order = [...ids].filter((id) => shapeAt(shapes, id)).sort((a, b) => (shapes[a]!.z < shapes[b]!.z || (shapes[a]!.z === shapes[b]!.z && a < b) ? -1 : 1))
  const made = keys(shapes, order.length, where)
  return Object.fromEntries(order.map((id, n) => [id, { z: made[n]! }]))
}
/** What goes when these are deleted: also what is in a frame, and the connectors to any of it. */
export function goWith(shapes: Shapes, ids: Iterable<string>): Set<string> {
  const all = withInside(shapes, ids)
  const gone = new Set(all)
  for (const [id, shape] of Object.entries(shapes)) if (shape.type === 'connector' && (isOn(shape.from, all) || isOn(shape.to, all))) gone.add(id)
  return gone
}

// ---- Copies

/** The text on the clipboard. The website reads and writes the same. */
export function copyOf(shapes: Shapes, ids: Iterable<string>): string {
  const all = withInside(shapes, ids)
  const taken = Object.entries(shapes).filter(([id, { type, from, to }]) => {
    if (all.has(id)) return true
    // A connector comes along when it is between two of them.
    return type === 'connector' && [from, to].some((end) => isOn(end, all)) && [from, to].every((end) => free(end) || isOn(end, all))
  })
  return JSON.stringify({ nexusBoardClip: 1, shapes: Object.fromEntries(taken) })
}
/** The shapes on the clipboard: those that a board can have. Undefined: it is other text. */
export function copied(text: string): Shapes | undefined {
  if (!text.startsWith('{')) return undefined
  try {
    const { nexusBoardClip, shapes } = JSON.parse(text) as { nexusBoardClip?: unknown; shapes?: unknown }
    if (nexusBoardClip !== 1 || typeof shapes !== 'object' || !shapes) return undefined
    return Object.fromEntries(Object.entries(shapes).filter((one): one is [string, Shape] => isShape(one[1])))
  } catch {
    return undefined
  }
}
/** `from` as new shapes, over all others. What they are tied to comes along, or the tie goes. */
export function pasted(shapes: Shapes, from: Shapes, x: number, y: number, newId: () => string): Record<string, Shape> {
  const order = Object.entries(from).sort(([a, one], [b, other]) => (one.z < other.z || (one.z === other.z && a < b) ? -1 : 1))
  const made = keys(shapes, order.length)
  const names = new Map(order.map(([id]) => [id, newId()]))
  const end = (one: End | undefined): End | undefined => {
    if (!one || 'x' in one) return moveEnd(one, x, y)
    const shape = names.get(one.shape)
    return shape && from[one.shape]!.type !== 'connector' ? { shape } : undefined
  }
  const all: Record<string, Shape> = {}
  for (const [n, [id, { parent, ...shape }]] of order.entries()) {
    const frame = parent !== undefined && from[parent]?.type === 'frame' ? names.get(parent) : undefined
    const one = { ...shape, z: made[n]!, ...(frame && { parent: frame }) }
    if (shape.type !== 'connector') {
      all[names.get(id)!] = { ...one, x: (shape.x ?? 0) + x, y: (shape.y ?? 0) + y }
      continue
    }
    const [a, b] = [end(shape.from), end(shape.to)]
    if (a && b) all[names.get(id)!] = { ...one, from: a, to: b }
  }
  return all
}
/** Plain text as sticky notes, one for a line, with the first at `at`. */
export function notesOf(text: string, at: Point): Record<string, Shape> {
  const lines = text.split('\n').flatMap((line) => line.trim() || []).slice(0, 50)
  return Object.fromEntries(lines.map((line, n) => [`n${n}`, { type: 'sticky', x: at.x + (n % 5) * 220, y: at.y + Math.floor(n / 5) * 220, w: 200, h: 200, z: 'a', color: 'apricot', text: [...line].slice(0, 4000).join('') }]))
}

// ---- New ones

/** How large a shape is that is placed with a press. */
export const PLACED: Record<Exclude<Kind, 'connector' | 'stroke'>, { w: number; h: number }> = {
  sticky: { w: 200, h: 200 },
  rect: { w: 180, h: 100 },
  ellipse: { w: 160, h: 120 },
  diamond: { w: 180, h: 120 },
  text: { w: 240, h: 24 },
  frame: { w: 640, h: 400 },
}
/** The box from one corner to the other. `square`: as wide as high. `middle`: `from` is its middle. */
export function boxFrom(from: Point, to: Point, square = false, middle = false): Box {
  let [x, y] = [to.x - from.x, to.y - from.y]
  if (square) {
    const long = Math.max(Math.abs(x), Math.abs(y))
    ;[x, y] = [x < 0 ? -long : long, y < 0 ? -long : long]
  }
  return around([{ x: from.x + x, y: from.y + y }, middle ? { x: from.x - x, y: from.y - y } : from])!
}
/** What the pen drew. Of a long stroke every second point goes, until Gateway takes it. */
export function strokeOf(drawn: readonly Point[]): Pick<Shape, 'x' | 'y' | 'w' | 'h' | 'points'> {
  let points = drawn
  while (points.length > 2_000) points = points.filter((_, n) => n % 2 === 0 || n === points.length - 1)
  const box = around(points)!
  const near = (value: number) => Math.round(value * 10) / 10
  return { ...box, points: points.flatMap(({ x, y }) => [near(x - box.x), near(y - box.y)]) }
}
