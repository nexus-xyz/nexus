import { MARK_LAYERS } from '../Logo'

// What the live marks draw, without the drawing: the GPUI app's motion (nexus-desktop-ui's `motion/solid.rs`, `mark.rs`
// and `dot_strip.rs`), the same numbers. ./LiveMark.tsx paints it.

type P3 = readonly [number, number, number]

/** The mark's layers, rim first, as closed outlines in a unit radius, and their line widths in the mark's units. */
let layers: readonly (readonly [width: number, points: readonly (readonly [number, number])[]])[] | undefined
export function markLayers() {
  layers ??= MARK_LAYERS.map(([d, width]) => {
    // `M x,y` then `l dx,dy …` and `Z`: the mark's paths have nothing else.
    const numbers = d.match(/-?(?:\d+\.?\d*|\.\d+)/g)!.map(Number)
    const points: [number, number][] = []
    let [x, y] = [0, 0]
    for (let at = 0; at + 1 < numbers.length; at += 2) {
      ;[x, y] = at === 0 ? [numbers[0]!, numbers[1]!] : [x + numbers[at]!, y + numbers[at + 1]!]
      // The mark's frame: a 168-unit box, the paths scaled 0.8853.
      points.push([(x * 0.8853) / 84, (y * 0.8853) / 84])
    }
    return [width, points] as const
  })
  return layers
}

// ── The 3D icons ─────────────────────────────────────────────────────────────────────────────────────────────────────

/**
 * A 3D icon for an agent at work while the model generates, one of three:
 * - depth: the mark's 11 layers stand apart in depth, rim in front and core behind, so the mark becomes the tunnel it
 *   draws. The stack precesses, its axis circling 22° off the line of sight every 6 s, while the layers keep their 14 s
 *   turn.
 * - globe: a wire sphere on a tilted axis, turning once in 8 s.
 * - gyro: three of the mark's layers, each turning on its own axis.
 */
export type Solid = 'depth' | 'globe' | 'gyro'
export const SOLIDS: readonly Solid[] = ['depth', 'globe', 'gyro']

/** One of the three for `seed`, spread evenly: give a turn's identity, so the icon holds for the turn and changes with
 *  the next. */
export function pickSolid(seed: string): Solid {
  // FNV-1a, then SplitMix32's finaliser: neighbouring seeds (turn 4, turn 5) land far apart.
  let z = 0x811c9dc5
  for (let at = 0; at < seed.length; at++) z = Math.imul(z ^ seed.charCodeAt(at), 0x01000193)
  z = Math.imul(z ^ (z >>> 16), 0x85ebca6b)
  z = Math.imul(z ^ (z >>> 13), 0xc2b2ae35)
  z ^= z >>> 16
  return SOLIDS[(z >>> 0) % 3]!
}

/** The loop every motion fits in a whole number of times (6, 14, 8, 4 and 7 s all divide it), so it never jumps. */
export const LOOP = 168
/** The eye, this many radii in front of the centre: nearer is larger. */
const EYE = 3.2
/** The radius of the drawing, as a part of the icon's size. */
const REACH = 0.44

/** A wire line's piece: where it starts and ends in 3D (the radius is 1), how wide it is at 120 px, and how lit. */
export interface Segment {
  from: P3
  to: P3
  width: number
  light: number
}

const rz = ([x, y, z]: P3, a: number): P3 => [x * Math.cos(a) - y * Math.sin(a), x * Math.sin(a) + y * Math.cos(a), z]
const rx = ([x, y, z]: P3, a: number): P3 => [x, y * Math.cos(a) - z * Math.sin(a), y * Math.sin(a) + z * Math.cos(a)]
const ry = ([x, y, z]: P3, a: number): P3 => [x * Math.cos(a) + z * Math.sin(a), y, -x * Math.sin(a) + z * Math.cos(a)]
const clamp = (value: number, low = 0, high = 1) => Math.min(high, Math.max(low, value))
const TAU = Math.PI * 2

/** Where a point lands in an icon `size` wide, from its top left, and how much nearness scales it. */
export function project([x, y, z]: P3, size: number): [number, number, number] {
  const k = EYE / (EYE - z)
  return [size / 2 + x * k * size * REACH, size / 2 + y * k * size * REACH, k]
}

/** A closed outline's segments, each lit by `light` from its middle's depth. */
function outline(points: readonly P3[], width: number, light: (z: number) => number, out: Segment[]) {
  points.forEach((from, at) => {
    const to = points[(at + 1) % points.length]!
    out.push({ from, to, width, light: clamp(light((from[2] + to[2]) / 2)) })
  })
}

/** The icon's segments `t` seconds into its motion; `still` stands it facing front. */
export function segments(solid: Solid, t: number, still: boolean): Segment[] {
  const out: Segment[] = []
  if (solid === 'depth') {
    const [tilt, depth] = [still ? 0 : (22 * Math.PI) / 180, 0.09]
    const [around, spin] = [(t * TAU) / 6, still ? 0 : (t * TAU) / 14]
    markLayers().forEach(([width, points], at) => {
      const z = (5 - at) * depth
      const placed = points.map(([x, y]): P3 => {
        const [sx, sy] = rz([x, y, 0], spin)
        return ry(rx([sx, sy, z], tilt * Math.cos(around)), tilt * Math.sin(around))
      })
      outline(placed, Math.max(width * 1.15, 0.35), (z) => 0.38 + 0.62 * ((z / (5 * depth)) * 0.5 + 0.5), out)
    })
  } else if (solid === 'globe') {
    const [turn, radius] = [still ? 0.5 : (t * TAU) / 8, 0.92]
    const place = (p: P3) => rx(ry(p, turn), 0.45)
    const light = (z: number) => (z > 0 ? 0.35 + (0.65 * z) / radius : 0.16)
    const ring = (at: (angle: number) => P3) => Array.from({ length: 48 }, (_, k) => place(at((k / 48) * TAU)))
    for (const latitude of [-60, -30, 0, 30, 60]) {
      const la = (latitude * Math.PI) / 180
      outline(ring((lo) => [radius * Math.cos(la) * Math.sin(lo), -radius * Math.sin(la), radius * Math.cos(la) * Math.cos(lo)]), 1.4, light, out)
    }
    for (let meridian = 0; meridian < 6; meridian++) {
      const lo = (meridian * Math.PI) / 6
      outline(ring((la) => [radius * Math.cos(la) * Math.sin(lo), radius * Math.sin(la), radius * Math.cos(la) * Math.cos(lo)]), 1.4, light, out)
    }
  } else {
    // The rim on Y every 4 s, a middle layer on X every 6 s, the core on a tilted Z every 7 s.
    for (const [layer, size, axis, period] of [
      [0, 1, 0, 4],
      [4, 0.82, 1, 6],
      [9, 0.62, 2, 7],
    ] as const) {
      const [width, points] = markLayers()[layer]!
      const a = still ? 0 : (t * TAU) / period
      const placed = points.map(([x, y]): P3 => {
        let q: P3 = [(x * size) / 0.93, (y * size) / 0.93, 0]
        q = axis === 0 ? ry(q, a) : axis === 1 ? rx(q, a) : rx(rz(q, a), 0.6)
        return rx(ry(q, 0.35), -0.25)
      })
      outline(placed, Math.max(width, 1.6), (z) => 0.4 + 0.6 * (z * 0.5 + 0.5), out)
    }
  }
  return out
}

// ── The breathing mark ───────────────────────────────────────────────────────────────────────────────────────────────

/** One turn while breathing, in s. */
export const MARK_TURN = 14
/** One breath of a layer, how dim it gets, and how far apart the layers start, in s. */
const BREATH = 2.4
const DIM = 0.35
const STAGGER = 0.07
/** Under this size the ripple cannot be seen, so the layers breathe as one. */
const RIPPLE_FROM = 24
/** Under reduced motion the mark holds still at this opacity. */
export const STILL_LIGHT = 0.6

/** CSS `ease-in-out`: a breath. */
function inOut(t: number) {
  // cubic-bezier(0.42, 0, 0.58, 1), solved for x by bisection: close enough at 20 frames a second.
  const curve = (a: number, b: number, s: number) => 3 * a * s * (1 - s) ** 2 + 3 * b * s * s * (1 - s) + s ** 3
  let [low, high, s] = [0, 1, t]
  for (let step = 0; step < 20; step++) {
    const x = curve(0.42, 0.58, s)
    if (Math.abs(x - t) < 1e-5) break
    if (x < t) low = s
    else high = s
    s = (low + high) / 2
  }
  return curve(0, 1, s)
}

/** How lit layer `layer` (0 is the rim) is `t` seconds after the mark began to breathe, at `size` pixels: each dims
 *  to 35 % and returns, the crossing (the last layer) first and the rim last, 70 ms apart. */
export function breath(layer: number, t: number, size: number): number {
  const fromCore = Math.max(0, markLayers().length - 1 - layer)
  const into = t - (size < RIPPLE_FROM ? 0 : STAGGER * fromCore)
  // Before its turn a layer is fully lit, as an animation before its delay.
  if (into < 0) return 1
  const phase = (into / BREATH) % 1
  return phase < 0.5 ? 1 - (1 - DIM) * inOut(phase * 2) : DIM + (1 - DIM) * inOut(phase * 2 - 1)
}

// ── The strip of dots ────────────────────────────────────────────────────────────────────────────────────────────────

/** One pass of the window over the strip: π seconds, so the ripple (two waves a pass) loops with it. */
export const PASS = Math.PI
/** The dot grid's cell, and a dot's diameter in it. */
export const CELL = 4
export const DOT = 2.2
/** The 4 × 4 Bayer matrix the new-session backdrop dithers with. */
const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5]

/** How lit the dot in column `i` of `columns`, row `j`, is when the pass is at `phase` (0 to 1): a ripple that a soft
 *  window carries left to right, through an ordered dither. */
export function dotLight(i: number, j: number, columns: number, phase: number): number {
  const t = phase * PASS
  const x = i / Math.max(columns, 1)
  const ripple = Math.sin(i * 0.35 - t * 4) * 0.5 + 0.5
  // The window runs from a fifth of the strip before it to a fifth past it, and fades in and out with the pass, so the
  // next pass starts from a dark strip instead of jumping back.
  const centre = phase * 1.4 - 0.2
  const field = ripple * Math.exp(-(((x - centre) * 3) ** 2)) * Math.sin(Math.PI * phase)
  const threshold = (BAYER[(j % 4) * 4 + (i % 4)]! + 0.5) / 16
  return clamp((field - threshold) / 0.08)
}
