/** Three pictures at 60 a second. */
const LATE_MS = 50

/**
 * Until the reader is on screen nothing waits longer than this for the next picture. Chromium gives a frame whose last
 * pictures were not drawn one a second, and that is so when the app's page is too busy to draw them. pdf.js and the
 * reader wait for two or three before the first page is there: it came two seconds late. Call what comes back once the
 * reader is seen.
 */
export function hurry(on: Pick<Window, 'requestAnimationFrame' | 'cancelAnimationFrame'> = window) {
  const next = on.requestAnimationFrame.bind(on)
  const drop = on.cancelAnimationFrame.bind(on)
  const late = new Map<number, ReturnType<typeof setTimeout>>()
  on.requestAnimationFrame = (call) => {
    const run = (at: number) => {
      clearTimeout(late.get(id))
      late.delete(id)
      call(at)
    }
    const id = next(run)
    late.set(id, setTimeout(() => {
      drop(id)
      run(performance.now())
    }, LATE_MS))
    return id
  }
  // Stays: what was asked for before can still be taken back.
  on.cancelAnimationFrame = (id) => {
    clearTimeout(late.get(id))
    late.delete(id)
    drop(id)
  }
  return () => { on.requestAnimationFrame = next }
}
