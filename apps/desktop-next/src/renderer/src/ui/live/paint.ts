import { breath, CELL, DOT, dotLight, LOOP, MARK_TURN, markLayers, PASS, project, segments, STILL_LIGHT } from './geometry'
import type { Solid } from './solids'

// How the live marks (./LiveMark.tsx) paint their canvases. A part of its own: a session's page comes without it, and it
// comes when a mark is first shown.
//
// They all draw on one clock, in ticks of 50 ms as the app's CSS loops do, so they share their pictures. Its time counts
// from the first mark the app drew: one drawn anew (the line under it changed) goes on where the motion is, and never
// starts again.

/** One tick, in ms (tokens.css: "a tick of 50 ms, as all of these"). */
const TICK = 50

type Painter = (t: number, still: boolean) => void
const painters = new Set<Painter>()
let epoch: number | undefined
let frame: number | undefined
let last = -1

const less = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : undefined
/** Less motion, by the system's setting or by the app's own (models/settings.ts puts it on the page). */
const stands = () => !!less?.matches || document.documentElement.hasAttribute('data-reduce-motion')

/** Bumped when the theme's colours may have changed: each mark reads its ink again then, and not on every tick. */
let inks = 0
let watching = false
function watch() {
  if (watching) return
  watching = true
  const changed = () => {
    inks++
    last = -1
    paintAll(performance.now())
    wake()
  }
  new MutationObserver(changed).observe(document.documentElement, { attributes: true, attributeFilter: ['class', 'style', 'data-theme', 'data-reduce-motion'] })
  less?.addEventListener('change', changed)
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', changed)
}

function paintAll(now: number) {
  const tick = Math.floor(now / TICK)
  if (tick === last) return
  last = tick
  const [t, still] = [(tick * TICK - epoch!) / 1000, stands()]
  for (const paint of painters) paint(t, still)
}

function loop(now: number) {
  frame = undefined
  paintAll(now)
  // Under less motion each mark stands as it was painted: nothing needs a frame until the setting changes (`watch`).
  if (painters.size && !stands()) frame = requestAnimationFrame(loop)
}

const wake = () => {
  if (painters.size && !stands()) frame ??= requestAnimationFrame(loop)
}

/** Draws `paint` on the shared clock from now on, at once first. Returns what stops it. */
function join(paint: Painter) {
  epoch ??= Math.floor(performance.now() / TICK) * TICK
  watch()
  painters.add(paint)
  paint((Math.floor(performance.now() / TICK) * TICK - epoch) / 1000, stands())
  wake()
  return () => {
    painters.delete(paint)
    if (painters.size || frame === undefined) return
    cancelAnimationFrame(frame)
    frame = undefined
  }
}

export type Draw = (context: CanvasRenderingContext2D, t: number, still: boolean, ink: string) => void

/** Paints `element`, `width` by `height`, with what `draw()` gives on the shared clock, sharp at the screen's density, in
 *  the text colour of where it stands. Returns what stops it. */
export function live(element: HTMLCanvasElement, width: number, height: number, draw: () => Draw) {
  const context = element.getContext('2d')
  if (!context) return () => {}
  let [ink, read] = ['', -1]
  return join((t, still) => {
    if (read !== inks) [ink, read] = [getComputedStyle(element).color, inks]
    const density = devicePixelRatio || 1
    const [w, h] = [Math.round(width * density), Math.round(height * density)]
    if (element.width !== w || element.height !== h) [element.width, element.height] = [w, h]
    context.setTransform(density, 0, 0, density, 0, 0)
    context.clearRect(0, 0, width, height)
    draw()(context, t, still, ink)
  })
}

/** Lights a frame's segments are rounded to, so segments of one light share one path. */
const LIGHTS = 8

/** A 3D icon (./geometry.ts, `segments`), `size` px square: wire lines turned in 3D and drawn in perspective, nearer
 *  lines brighter. Under less motion it stands still, facing front. */
export const solid =
  (kind: Solid, size: number): Draw =>
  (context, t, still, ink) => {
    const scale = size / 120
    // One path for each light and width (a quarter pixel): a frame strokes a few dozen paths, not a thousand.
    const paths = new Map<string, { level: number; width: number; path: Path2D }>()
    for (const segment of segments(kind, t % LOOP, still)) {
      const [ax, ay, ak] = project(segment.from, size)
      const [bx, by, bk] = project(segment.to, size)
      const level = Math.round(segment.light * LIGHTS)
      if (!level) continue
      const quarters = Math.round(Math.max((segment.width * scale * (ak + bk)) / 2, 0.5) * 4)
      const key = `${level} ${quarters}`
      let one = paths.get(key)
      if (!one) paths.set(key, (one = { level, width: quarters / 4, path: new Path2D() }))
      one.path.moveTo(ax, ay)
      one.path.lineTo(bx, by)
    }
    context.strokeStyle = ink
    context.lineCap = 'round'
    for (const { level, width, path } of paths.values()) {
      context.globalAlpha = level / LIGHTS
      context.lineWidth = width
      context.stroke(path)
    }
    context.globalAlpha = 1
  }

/** The mark's layers as paths in a unit radius, once. */
let layerPaths: readonly { width: number; path: Path2D }[] | undefined
const pathsOfLayers = () =>
  (layerPaths ??= markLayers().map(([width, points]) => {
    const path = new Path2D()
    points.forEach(([x, y], at) => (at ? path.lineTo(x, y) : path.moveTo(x, y)))
    path.closePath()
    return { width, path }
  }))

/** The mark breathing, `size` px square: each layer dims and returns, from the crossing out to the rim, while the mark
 *  turns. Under less motion it stands still at 60 %. */
export const breathing =
  (size: number): Draw =>
  (context, t, still, ink) => {
    const half = size / 2
    context.translate(half, half)
    if (!still) context.rotate(((t / MARK_TURN) % 1) * Math.PI * 2)
    context.scale(half, half)
    context.strokeStyle = ink
    context.lineJoin = 'round'
    pathsOfLayers().forEach(({ width, path }, layer) => {
      context.globalAlpha = still ? STILL_LIGHT : breath(layer, t, size)
      // In the mark's units, as its `<svg>` has them, and never so thin that the layer is lost at this size.
      context.lineWidth = Math.max((width * 0.8853) / 84, 0.5 / half)
      context.stroke(path)
    })
    context.globalAlpha = 1
  }

/** The strip of dots, `width` by `height`: a ripple that a soft window carries left to right, through an ordered
 *  dither. Under less motion it is not drawn. */
export const dots =
  (width: number, height: number): Draw =>
  (context, t, still, ink) => {
    if (still) return
    const [columns, rows] = [Math.floor(width / CELL), Math.floor(height / CELL)]
    const phase = (t % PASS) / PASS
    context.fillStyle = ink
    for (let j = 0; j < rows; j++)
      for (let i = 0; i < columns; i++) {
        const light = dotLight(i, j, columns, phase)
        if (light <= 0.02) continue
        context.globalAlpha = light
        context.beginPath()
        context.arc(i * CELL + CELL / 2, j * CELL + CELL / 2, DOT / 2, 0, Math.PI * 2)
        context.fill()
      }
    context.globalAlpha = 1
  }
