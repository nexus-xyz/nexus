import { type Box, type End, type Point, type Shape, type Shapes, shapeAt, type Size } from './board'

// Where things are on a whiteboard, in its own units, and how its words break into lines. The pages host, which draws
// it for readers, works it out in the same way: what stands here on two lines stands there on two.

export const boxOf = ({ x = 0, y = 0, w = 0, h = 0 }: Shape): Box => ({ x, y, w, h })
export const middleOf = ({ x, y, w, h }: Box): Point => ({ x: x + w / 2, y: y + h / 2 })

export function turned({ x, y }: Point, degrees = 0): Point {
  if (!degrees) return { x, y }
  const [cos, sin] = [Math.cos((degrees * Math.PI) / 180), Math.sin((degrees * Math.PI) / 180)]
  return { x: x * cos - y * sin, y: x * sin + y * cos }
}
export function around(points: Iterable<Point>): Box | undefined {
  let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity]
  for (const { x, y } of points) [left, top, right, bottom] = [Math.min(left, x), Math.min(top, y), Math.max(right, x), Math.max(bottom, y)]
  return left === Infinity ? undefined : { x: left, y: top, w: right - left, h: bottom - top }
}
const cornersOf = ({ x, y, w, h }: Box): Point[] => [{ x, y }, { x: x + w, y }, { x: x + w, y: y + h }, { x, y: y + h }]
export const pointsOf = ({ points = [], ...shape }: Shape): Point[] => {
  const { x, y } = boxOf(shape)
  return Array.from({ length: Math.floor(points.length / 2) }, (_, n) => ({ x: x + points[n * 2]!, y: y + points[n * 2 + 1]! }))
}

/** How far a connector stays off a shape. */
const GAP = 4
/** Where a line from the middle of `shape` to `to` leaves its outline, and the gap after it. */
function edgeOf(shape: Shape, to: Point): Point {
  const box = boxOf(shape)
  const from = middleOf(box)
  const way = turned({ x: to.x - from.x, y: to.y - from.y }, -(shape.rotation ?? 0))
  const long = Math.hypot(way.x, way.y)
  if (long < 1e-9) return from
  const [across, down] = [Math.abs(way.x) / Math.max(box.w / 2, 1e-9), Math.abs(way.y) / Math.max(box.h / 2, 1e-9)]
  const out = shape.type === 'ellipse' ? Math.hypot(across, down) : shape.type === 'diamond' ? across + down : Math.max(across, down)
  const part = 1 / out + GAP / long
  const { x, y } = turned({ x: way.x * part, y: way.y * part }, shape.rotation)
  return { x: from.x + x, y: from.y + y }
}

/** The points of a connector's line. None: a shape it is on is gone. */
export function lineOf({ from, to, route }: Shape, shapes: Shapes): Point[] {
  const on = (end: End | undefined) => (end && 'shape' in end ? shapeAt(shapes, end.shape) : undefined)
  const [a, b] = [on(from), on(to)]
  const place = (end: End | undefined, shape: Shape | undefined) => (shape ? (shape.type === 'connector' ? undefined : middleOf(boxOf(shape))) : end && 'x' in end ? end : undefined)
  let [first, last] = [place(from, a), place(to, b)]
  if (!first || !last) return []
  if (a !== b || !a) [first, last] = [a ? edgeOf(a, last) : first, b ? edgeOf(b, first) : last]
  if (route !== 'elbow') return [first, last]
  if (Math.abs(last.x - first.x) >= Math.abs(last.y - first.y)) {
    const x = (first.x + last.x) / 2
    return [first, { x, y: first.y }, { x, y: last.y }, last]
  }
  const y = (first.y + last.y) / 2
  return [first, { x: first.x, y }, { x: last.x, y }, last]
}
/** The place halfway along a line. */
export function halfway(line: readonly Point[]): Point {
  const parts = line.slice(1).map((to, n) => ({ from: line[n]!, to, long: Math.hypot(to.x - line[n]!.x, to.y - line[n]!.y) }))
  let left = parts.reduce((sum, { long }) => sum + long, 0) / 2
  for (const { from, to, long } of parts) {
    if (long > 0 && left <= long) return { x: from.x + ((to.x - from.x) * left) / long, y: from.y + ((to.y - from.y) * left) / long }
    left -= long
  }
  return line[0]!
}

/** The room a shape takes, also a turned one. */
export function roomOf(shape: Shape, shapes: Shapes): Box | undefined {
  if (shape.type === 'connector') return around(lineOf(shape, shapes))
  if (shape.type === 'stroke') return around(pointsOf(shape))
  const box = boxOf(shape)
  if (!shape.rotation) return box
  const { x, y } = middleOf(box)
  return around(cornersOf(box).map((corner) => ((at) => ({ x: x + at.x, y: y + at.y }))(turned({ x: corner.x - x, y: corner.y - y }, shape.rotation))))
}
export const roomOfAll = (shapes: Shapes, ids: Iterable<string>): Box | undefined => around([...ids].flatMap((id) => cornersOfRoom(shapeAt(shapes, id), shapes)))
const cornersOfRoom = (shape: Shape | undefined, shapes: Shapes) => ((room) => (room ? cornersOf(room) : []))(shape && roomOf(shape, shapes))
/** The name of a frame stands over it. */
const NAME = 28
export const roomOfBoard = (shapes: Shapes): Box | undefined =>
  around(
    Object.values(shapes).flatMap((shape) => {
      const room = roomOf(shape, shapes)
      return room ? cornersOf(shape.type === 'frame' ? { ...room, y: room.y - NAME, h: room.h + NAME } : room) : []
    }),
  )
export const holds = ({ x, y, w, h }: Box, at: Point, more = 0) => at.x >= x - more && at.x <= x + w + more && at.y >= y - more && at.y <= y + h + more
export const touches = (a: Box, b: Box) => a.x <= b.x + b.w && b.x <= a.x + a.w && a.y <= b.y + b.h && b.y <= a.y + a.h

// ---- Words

export const LETTERS: Record<Size, number> = { s: 14, m: 18, l: 24, xl: 36 }
export const LINE = 1.3
/** How wide a letter is taken to be, of its height. Every place that draws a board guesses the same. */
export const WIDE = 0.52
/** Between the edge of a shape and its words. */
export const PADDING = 12

export function linesOf(text: string, width: number, letters: number): string[] {
  const most = Math.max(1, Math.floor(width / (letters * WIDE)))
  return text.split('\n').flatMap((part) => {
    const lines: string[] = []
    let line: string[] = []
    for (const [n, word] of part.split(/ +/).entries()) {
      let rest = [...word]
      if (n && line.length && line.length + 1 + rest.length <= most) {
        line.push(' ', ...rest)
        continue
      }
      if (line.length) lines.push(line.join(''))
      // A word that is longer than a line breaks where it must.
      for (; rest.length > most; rest = rest.slice(most)) lines.push(rest.slice(0, most).join(''))
      line = rest
    }
    return [...lines, line.join('')]
  })
}
export const heightOf = (text: string, width: number, size: Size = 'm') => linesOf(text, width, LETTERS[size]).length * LETTERS[size] * LINE
