import { useLayoutEffect, useRef } from 'react'
import { cn } from '@/lib/cn'
import { breath, CELL, DOT, dotLight, LOOP, MARK_TURN, markLayers, PASS, project, segments, type Solid as Kind, STILL_LIGHT } from './geometry'

// An agent's live marks, as the GPUI app drew them beside its now line: a 3D icon while the model works (`Solid`), the
// mark breathing while a session starts (`BreathingMark`) and a strip of dots under the words then (`DotStrip`).
//
// Each is a canvas. A part of an `<svg>` that moves lays the page out on each tick (docs/ARCHITECTURE.md, What makes it
// slow), and a canvas only paints itself. They all draw on one clock, in ticks of 50 ms as the app's CSS loops do, so
// they share their pictures. Its time counts from the first mark the app drew: one drawn anew (the line under it
// changed) goes on where the motion is, and never starts again.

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

/** A canvas `width` by `height` that `paint` draws on the shared clock, sharp at the screen's density, in the text colour
 *  of where it stands. */
function useLive(width: number, height: number, paint: (context: CanvasRenderingContext2D, t: number, still: boolean, ink: string) => void) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const painter = useRef(paint)
  // What it paints may change with what it shows (another icon for the next turn): the clock keeps its place.
  useLayoutEffect(() => {
    painter.current = paint
  })
  useLayoutEffect(() => {
    const element = canvas.current!
    const context = element.getContext('2d')
    if (!context) return
    let [ink, read] = ['', -1]
    return join((t, still) => {
      if (read !== inks) [ink, read] = [getComputedStyle(element).color, inks]
      const density = devicePixelRatio || 1
      const [w, h] = [Math.round(width * density), Math.round(height * density)]
      if (element.width !== w || element.height !== h) [element.width, element.height] = [w, h]
      context.setTransform(density, 0, 0, density, 0, 0)
      context.clearRect(0, 0, width, height)
      painter.current(context, t, still, ink)
    })
  }, [width, height])
  return canvas
}

/** Lights a frame's segments are rounded to, so segments of one light share one path. */
const LIGHTS = 8

/**
 * One of the 3D icons of an agent at work (./geometry.ts, `Solid`), `size` px square. Wire lines turned in 3D and drawn
 * in perspective, nearer lines brighter. Under less motion it stands still, facing front.
 */
export function Solid({ solid, size = 16, className }: { solid: Kind; size?: number; className?: string }) {
  const canvas = useLive(size, size, (context, t, still, ink) => {
    const scale = size / 120
    // One path for each light and width (a quarter pixel): a frame strokes a few dozen paths, not a thousand.
    const paths = new Map<string, { level: number; width: number; path: Path2D }>()
    for (const segment of segments(solid, t % LOOP, still)) {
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
  })
  return <canvas ref={canvas} aria-hidden data-solid={solid} className={cn('block shrink-0', className)} style={{ width: size, height: size }} />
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

/**
 * The mark breathing, brand v5's thinking avatar: each of its 11 layers dims to 35 % and returns, from the crossing out
 * to the rim, 70 ms apart, while the mark turns once in 14 s. Under 24 px the layers breathe as one. Under less motion it
 * stands still at 60 %.
 */
export function BreathingMark({ size = 16, className }: { size?: number; className?: string }) {
  const canvas = useLive(size, size, (context, t, still, ink) => {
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
  })
  return <canvas ref={canvas} aria-hidden data-breathing className={cn('block shrink-0', className)} style={{ width: size, height: size }} />
}

/**
 * A strip of dots under the now line while a session starts, in the language of the new-session backdrop: a dot lights
 * where a moving field passes its ordered-dither threshold, a ripple that a soft window carries left to right. A strip,
 * never a ground. Under less motion it is not drawn.
 */
export function DotStrip({ width = 240, height = 8, className }: { width?: number; height?: number; className?: string }) {
  const canvas = useLive(width, height, (context, t, still, ink) => {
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
  })
  return <canvas ref={canvas} aria-hidden data-dot-strip className={cn('block shrink-0', className)} style={{ width, height }} />
}
