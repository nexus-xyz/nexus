import { between, type Camera, drawer, gridOf, PLACES } from './places'

// Draws the place of the first run away from the page's own thread. It works only while the camera moves or a wave runs:
// at rest there is no timer.

export type Say =
  | { kind: 'start'; canvas: OffscreenCanvas; width: number; height: number; density: number; ink: number[]; at: number; still: boolean }
  | { kind: 'size'; width: number; height: number; density: number }
  | { kind: 'ink'; ink: number[] }
  /** The camera goes to a step's place. `still`: it is there at once. */
  | { kind: 'go'; at: number; still: boolean }
  /** Something connected: a ring of light goes out from there. */
  | { kind: 'wave'; x: number; y: number }

const EVERY = 1000 / 40
const MOVE = 1_500
const WAVE = 1_300

let canvas: OffscreenCanvas
let draw: ReturnType<typeof drawer>
let picture: ImageData
let ink: number[]
let camera: Camera
let move: { from: Camera; to: Camera; began: number } | undefined
let wave: { began: number; x: number; y: number } | undefined
let timer: ReturnType<typeof setInterval> | undefined

function size(width: number, height: number, density: number) {
  const grid = gridOf(width, height, density)
  canvas.width = grid.cols
  canvas.height = grid.rows
  draw = drawer(grid)
  picture = new ImageData(grid.cols, grid.rows)
  tint()
}
function tint() {
  const { data } = picture
  for (let i = 0; i < data.length; i++) if (i % 4 !== 3) data[i] = ink[i % 4]!
}
function paint(now = performance.now()) {
  if (move) {
    const share = Math.min(1, (now - move.began) / MOVE)
    // It starts gently and comes to rest slowly.
    const eased = share < 0.25 ? 4 * share * share : 1 - (0.75 * (1 - share) ** 3) / 0.421875
    camera = between(move.from, move.to, eased)
    if (share === 1) move = undefined
  }
  if (wave && now - wave.began >= WAVE) wave = undefined
  const levels = draw(camera, wave && { share: (now - wave.began) / WAVE, x: wave.x, y: wave.y })
  const { data } = picture
  for (let i = 0; i < levels.length; i++) data[i * 4 + 3] = levels[i]!
  canvas.getContext('2d')!.putImageData(picture, 0, 0)
}
function run() {
  timer ??= setInterval(() => {
    paint()
    if (move || wave) return
    clearInterval(timer)
    timer = undefined
    postMessage('rest')
  }, EVERY)
}
function go(at: number, still: boolean) {
  const to = PLACES[at] ?? PLACES[0]!
  if (still) {
    ;[camera, move] = [to, undefined]
    paint()
    if (!timer) postMessage('rest')
    return
  }
  move = { from: camera, to, began: performance.now() }
  run()
}

self.onmessage = ({ data }: MessageEvent<Say>) => {
  if (data.kind === 'start') {
    ;({ canvas, ink } = data)
    size(data.width, data.height, data.density)
    const to = PLACES[data.at] ?? PLACES[0]!
    // The first picture is from a little way back, and the camera comes in from there.
    camera = data.still ? to : { ...to, depth: to.depth - 0.5, turn: to.turn - 0.25 }
    paint()
    postMessage('drawn')
    go(data.at, data.still)
  } else if (data.kind === 'size') {
    size(data.width, data.height, data.density)
    paint()
  } else if (data.kind === 'go') go(data.at, data.still)
  else if (data.kind === 'wave') {
    wave = { began: performance.now(), x: data.x, y: data.y }
    run()
  } else {
    ink = data.ink
    tint()
    paint()
  }
}
