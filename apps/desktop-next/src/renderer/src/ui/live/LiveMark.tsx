import { useLayoutEffect, useRef } from 'react'
import { cn } from '@/lib/cn'
// Types only: the page comes without the module itself.
import type * as Painting from './paint'
import type { Draw } from './paint'
import type { Solid as Kind } from './solids'

// An agent's live marks, as the GPUI app drew them beside its now line: a 3D icon while the model works (`Solid`), the
// mark breathing while a session starts (`BreathingMark`) and a strip of dots under the words then (`DotStrip`).
//
// Each is a canvas. A part of an `<svg>` that moves lays the page out on each tick (docs/ARCHITECTURE.md, What makes it
// slow), and a canvas only paints itself. What paints them (./paint.ts) is a part of its own, so a session's page comes
// without it: the canvas holds its place from the first frame, and is painted once that part is here, at once after.

type Paint = typeof Painting
let here: Paint | undefined
const paint = () => import('./paint').then((one) => (here = one))

/** A canvas `width` by `height` that `draw` paints on the shared clock (./paint.ts, `live`). */
function useLive(width: number, height: number, draw: (paint: Paint) => Draw) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const drawer = useRef(draw)
  // What it paints may change with what it shows (another icon for the next turn): the clock keeps its place.
  useLayoutEffect(() => {
    drawer.current = draw
  })
  useLayoutEffect(() => {
    const element = canvas.current!
    let [stop, gone] = [undefined as (() => void) | undefined, false]
    const start = (one: Paint) => void (gone || (stop = one.live(element, width, height, () => drawer.current(one))))
    // One that does not come leaves the canvas empty; the next mark shown asks again.
    if (here) start(here)
    else paint().then(start, () => {})
    return () => {
      gone = true
      stop?.()
    }
  }, [width, height])
  return canvas
}

/**
 * One of the 3D icons of an agent at work (./solids.ts), `size` px square. Wire lines turned in 3D and drawn in
 * perspective, nearer lines brighter. Under less motion it stands still, facing front.
 */
export function Solid({ solid, size = 16, className }: { solid: Kind; size?: number; className?: string }) {
  const canvas = useLive(size, size, (one) => one.solid(solid, size))
  return <canvas ref={canvas} aria-hidden data-solid={solid} className={cn('block shrink-0', className)} style={{ width: size, height: size }} />
}

/**
 * The mark breathing, brand v5's thinking avatar: each of its 11 layers dims to 35 % and returns, from the crossing out
 * to the rim, 70 ms apart, while the mark turns once in 14 s. Under 24 px the layers breathe as one. Under less motion it
 * stands still at 60 %.
 */
export function BreathingMark({ size = 16, className }: { size?: number; className?: string }) {
  const canvas = useLive(size, size, (one) => one.breathing(size))
  return <canvas ref={canvas} aria-hidden data-breathing className={cn('block shrink-0', className)} style={{ width: size, height: size }} />
}

/**
 * A strip of dots under the now line while a session starts, in the language of the new-session backdrop: a dot lights
 * where a moving field passes its ordered-dither threshold, a ripple that a soft window carries left to right. A strip,
 * never a ground. Under less motion it is not drawn.
 */
export function DotStrip({ width = 240, height = 8, className }: { width?: number; height?: number; className?: string }) {
  const canvas = useLive(width, height, (one) => one.dots(width, height))
  return <canvas ref={canvas} aria-hidden data-dot-strip className={cn('block shrink-0', className)} style={{ width, height }} />
}
