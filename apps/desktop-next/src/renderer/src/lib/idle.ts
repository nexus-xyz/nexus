// When nothing else is to do: for what nobody waits for.

/** Nothing holds the page up for longer than this, in ms. */
const HOLD = 3_000
let held = 0
let free: Promise<void> | undefined
let release = () => {}

/** A session opens: what nobody waits for stays away until it shows. Answers what lets go of it. */
export function holdParts(): () => void {
  if (held++ === 0) free = new Promise((done) => (release = done))
  let over = false
  const letGo = () => {
    if (over) return
    over = true
    clearTimeout(timer)
    if (--held === 0) release()
  }
  const timer = setTimeout(letGo, HOLD)
  return letGo
}

/** After a click, a key or a turn of the wheel the next one often comes soon. A part takes up to 50 ms to run for the first time, and would hold it up. */
const REST = 400
let touched = -Infinity
const touch = () => void (touched = performance.now())
export function watchHands() {
  if (typeof window === 'undefined') return
  for (const type of ['pointerdown', 'keydown', 'wheel']) window.addEventListener(type, touch, { capture: true, passive: true })
}

/** The app is idle, the person's hands rest, and nothing opens. */
export async function idle() {
  do {
    if (held) await free
    for (let left = touched + REST - performance.now(); left > 0; left = touched + REST - performance.now()) await new Promise((done) => setTimeout(done, left))
    await new Promise<void>((resolve) => requestIdleCallback(() => resolve()))
  } while (held || performance.now() < touched + REST)
}
