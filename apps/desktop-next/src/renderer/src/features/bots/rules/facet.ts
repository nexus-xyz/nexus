// How a bot looks. Each mark is built as the Nexus mark is: every layer is the last one turned and shrunk to sit inside
// it, thin at the rim, heaviest a third of the way in, thin again at the core. Only the outline changes. One ink.
// A port of crates/nexus-desktop-ui/src/facet.rs, number for number.

export const LOOKS = ['triangle', 'diamond', 'pentagon', 'orbit', 'page', 'lens'] as const
export type Look = (typeof LOOKS)[number]
export type Point = [number, number]
export interface Stroke {
  points: Point[]
  width: number
}

const LAYERS = 11
const LINE = 0.7
const EDGE = 0.12
const PEAK = 0.3
const CORE = 0.12
const RIM = 96
/** Half the side of the view, in the logo's units. */
export const VIEW = 94
const BULGE = 0.32
const DECAY = 0.7
const STEPS = 8
/** A point-up triangle is moved by this much, to stand in the middle. */
const NUDGE = 22

const SIDES: Partial<Record<Look, number>> = { triangle: 3, diamond: 4, pentagon: 5 }
/** The names that the first drawings had. */
const OLD: Record<string, Look> = { ice: 'triangle', apricot: 'diamond', mint: 'pentagon', iris: 'orbit', orchid: 'page' }

export const nudgeOf = (look: Look) => (look === 'triangle' ? NUDGE : 0)

const parse = (avatar: string): Look | undefined => {
  const key = avatar.trim().toLowerCase()
  return LOOKS.find((look) => look === key) ?? (Object.hasOwn(OLD, key) ? OLD[key] : undefined)
}

/** The look a bot saved, else one from its id: the same everywhere and every time. */
export function lookOf({ avatar, id }: { avatar: string; id: string }): Look {
  const saved = parse(avatar)
  if (saved) return saved
  let hash = 2166136261
  for (const byte of new TextEncoder().encode(id)) hash = Math.imul(hash ^ byte, 16777619) >>> 0
  return LOOKS[hash % LOOKS.length]!
}

/** A new bot's look: the first that no bot has yet, else the one that the fewest have. */
export function nextUnused(taken: readonly Look[]): Look {
  const count = (look: Look) => taken.filter((one) => one === look).length
  return LOOKS.reduce((best, look) => (count(look) < count(best) ? look : best))
}

/** The layers at a size, and the thinnest line in pixels. Eleven layers in 16 px are a blur of hairlines. */
export const cut = (size: number): [layers: number, thinnest: number] => (size <= 20 ? [3, 1] : size <= 32 ? [4, 1] : size <= 56 ? [6, 0.9] : [LAYERS, 0])

const rad = (degrees: number) => (degrees * Math.PI) / 180
const smooth = (value: number) => {
  const x = Math.min(1, Math.max(0, value))
  return x * x * (3 - 2 * x)
}
const roundEven = (value: number) => {
  const low = Math.floor(value)
  return value - low === 0.5 ? low + (low % 2) : Math.round(value)
}

function weight(layer: number, of: number): number {
  const u = (layer - 1) / (Math.max(of, 2) - 1)
  return u < PEAK ? EDGE + (1 - EDGE) * smooth(u / PEAK) : 1 - (1 - CORE) * smooth((u - PEAK) / (1 - PEAK))
}

/** The radius and the angle of layers 0 to `n`. Fewer layers take bigger steps, so the opening stays the same. */
function layers(look: Look, n: number): [r: number, a: number][] {
  const ratio = (Math.cos(Math.PI / 6) / Math.cos(Math.PI / 6 - rad(112 / 16))) ** (LAYERS / n)
  const sides = SIDES[look]
  const half = Math.PI / (sides ?? 1)
  const turn = sides ? half - Math.acos(Math.min(Math.cos(half) / ratio, 1)) : (rad(112 / 16 / 2) * LAYERS) / n
  const first = sides ? -Math.PI / 2 : -turn * roundEven(1 + PEAK * (n - 1))
  return Array.from({ length: n + 1 }, (_, i) => [RIM * ratio ** i, first + turn * i])
}

function polygon(sides: number, r: number, a: number, bulge: number): Point[] {
  const on = (at: number): Point => [r * Math.cos(a + (2 * Math.PI * at) / sides), r * Math.sin(a + (2 * Math.PI * at) / sides)]
  return Array.from({ length: sides * STEPS }, (_, at): Point => {
    const [side, u] = [Math.floor(at / STEPS), (at % STEPS) / STEPS]
    const [from, to, round] = [on(side), on(side + 1), on(side + u)]
    const mix = (axis: 0 | 1) => {
      const chord = from[axis] + (to[axis] - from[axis]) * u
      return chord + (round[axis] - chord) * bulge
    }
    return [mix(0), mix(1)]
  })
}

function outline(look: Look, r: number, a: number): Point[] {
  let points: Point[]
  if (look === 'orbit') points = Array.from({ length: 48 }, (_, i) => [r * Math.cos((2 * Math.PI * i) / 48), r * 0.64 * Math.sin((2 * Math.PI * i) / 48)])
  else if (look === 'lens') {
    const half = Array.from({ length: 24 }, (_, i): Point => [r * Math.cos((Math.PI * i) / 23), r * 0.42 * Math.sin((Math.PI * i) / 23)])
    points = [...half, ...half.map(([x, y]): Point => [-x, -y])]
  } else {
    // A tall page with round corners.
    const [w, corner] = [r * 0.7, r * 0.24]
    const corners: [number, number, number][] = [
      [w, -r, -90],
      [w, r, 0],
      [-w, r, 90],
      [-w, -r, 180],
    ]
    points = corners.flatMap(([x, y, from]) =>
      Array.from({ length: 5 }, (_, k): Point => [x - Math.sign(x) * corner + corner * Math.cos(rad(from + 22.5 * k)), y - Math.sign(y) * corner + corner * Math.sin(rad(from + 22.5 * k))]),
    )
  }
  const [sin, cos] = [Math.sin(a), Math.cos(a)]
  return points.map(([x, y]) => [x * cos - y * sin, x * sin + y * cos])
}

/** The outlines of `look` at `size` pixels, the rim first, in the logo's units. */
export function strokes(look: Look, size: number): Stroke[] {
  const [n, thinnest] = cut(size)
  const at = layers(look, n)
  const sides = SIDES[look]
  return Array.from({ length: n }, (_, k) => {
    const i = k + 1
    const [r, a] = at[i]!
    const inner = Math.min(i, n - 1)
    const gap = at[inner]![0] - at[inner + 1]![0]
    return {
      points: sides ? polygon(sides, r, a, Math.min(BULGE * DECAY ** ((i * LAYERS) / n), 1)) : outline(look, r, a),
      width: Math.max(gap * LINE * weight(i, n) * (n < LAYERS ? 0.45 : 1), (thinnest * 2 * VIEW) / size),
    }
  })
}
