import type { Art } from './choice'
import { drawer, gridOf } from './fields'

// Draws the art away from the page's own thread: one pixel for each dot, and the page makes dots of them (Canvas.ts).

export type Say =
  | { kind: 'start'; canvas: OffscreenCanvas; art: Art; width: number; height: number; ink: number[]; moving: boolean }
  | { kind: 'size'; width: number; height: number }
  | { kind: 'ink'; ink: number[] }
  | { kind: 'moving'; moving: boolean }

/** Enough for dots that fade, and a third of what the screen could show. */
const EVERY = 1000 / 20

let canvas: OffscreenCanvas
let art: Art
let levels: (seconds: number) => Uint8Array
let picture: ImageData
let ink: number[]
let timer: ReturnType<typeof setInterval> | undefined
/** The art's own clock: it stands while nothing moves, and goes on from there. */
let seconds = 0
let last = 0

function size(width: number, height: number) {
  const grid = gridOf(width, height)
  canvas.width = grid.cols
  canvas.height = grid.rows
  levels = drawer(art, grid)
  picture = new ImageData(grid.cols, grid.rows)
  tint()
  paint()
}
function paint() {
  const { data } = picture
  const all = levels(seconds)
  for (let i = 0; i < all.length; i++) data[i * 4 + 3] = all[i]!
  canvas.getContext('2d')!.putImageData(picture, 0, 0)
}
/** Every pixel has the ink's colour, and a frame says only how much of it. */
function tint() {
  const { data } = picture
  const [r, g, b] = ink as [number, number, number]
  for (let i = 0; i < data.length; i += 4) {
    data[i] = r
    data[i + 1] = g
    data[i + 2] = b
  }
}
function move(on: boolean) {
  clearInterval(timer)
  timer = undefined
  if (!on) return
  last = performance.now()
  timer = setInterval(() => {
    const now = performance.now()
    // A computer that slept does not make up for it.
    seconds += Math.min(200, now - last) / 1000
    last = now
    paint()
  }, EVERY)
}

self.onmessage = ({ data }: MessageEvent<Say>) => {
  if (data.kind === 'start') {
    ;({ canvas, art, ink } = data)
    size(data.width, data.height)
    postMessage('drawn')
    move(data.moving)
  } else if (data.kind === 'size') size(data.width, data.height)
  else if (data.kind === 'moving') move(data.moving)
  else {
    ink = data.ink
    tint()
    paint()
  }
}
