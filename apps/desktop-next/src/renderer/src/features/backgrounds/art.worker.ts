import type { Art } from './choice'
import { drawer, gridOf, type Levels } from './fields'

// Draws the art away from the page's own thread: one pixel for each dot, and the page makes dots of them (Canvas.ts).

/** `colours`: one for each part of the art (`MEADOW_PARTS`), in place of the ink. Only an art with parts has a use for them. */
export type Say =
  | { kind: 'start'; canvas: OffscreenCanvas; art: Art; width: number; height: number; ink: number[]; colours?: number[][]; moving: boolean }
  | { kind: 'size'; width: number; height: number }
  | { kind: 'ink'; ink: number[]; colours?: number[][] }
  | { kind: 'moving'; moving: boolean }

/** Enough for dots that fade, and a third of what the screen could show. */
const EVERY = 1000 / 20

let canvas: OffscreenCanvas
let art: Art
let levels: Levels
let picture: ImageData
let ink: number[]
let colours: number[][] | undefined
let timer: ReturnType<typeof setInterval> | undefined
/** The art's own clock: it stands while nothing moves, and goes on from there. */
let seconds = 0
let last = 0

let grid: ReturnType<typeof gridOf>

function size(width: number, height: number) {
  grid = gridOf(width, height)
  canvas.width = grid.cols
  canvas.height = grid.rows
  levels = drawer(art, grid, !!colours)
  picture = new ImageData(grid.cols, grid.rows)
  tint()
  paint()
}
function paint() {
  const { data } = picture
  const all = levels(seconds)
  const { parts } = levels
  if (colours && parts) {
    // Each dot in the colour of its part, which moves with the frame.
    for (let i = 0; i < all.length; i++) {
      const [r, g, b] = colours[parts[i]!]!
      data[i * 4] = r!
      data[i * 4 + 1] = g!
      data[i * 4 + 2] = b!
      data[i * 4 + 3] = all[i]!
    }
  } else for (let i = 0; i < all.length; i++) data[i * 4 + 3] = all[i]!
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
    ;({ canvas, art, ink, colours } = data)
    size(data.width, data.height)
    postMessage('drawn')
    move(data.moving)
  } else if (data.kind === 'size') size(data.width, data.height)
  else if (data.kind === 'moving') move(data.moving)
  else {
    const was = !!colours
    ;({ ink, colours } = data)
    // Coloured, an art may draw more of some parts: it is worked out again.
    if (was !== !!colours) levels = drawer(art, grid, !!colours)
    tint()
    paint()
  }
}
