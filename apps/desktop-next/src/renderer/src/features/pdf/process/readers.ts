/** How many readers draw now. Work for later waits for none: it would run in their process. */
let open = 0
const changed = new Set<() => void>()
function tell() { for (const one of [...changed]) one() }

/** A reader's process starts. Call what comes back once, when it ends. */
export function readerOpened() {
  open++
  tell()
  let gone = false
  return () => {
    if (gone) return
    gone = true
    open--
    tell()
  }
}

/** Resolves when a reader is there (`true`) or none is (`false`), or when it is no longer asked for. */
export function readerIs(there: boolean, signal: AbortSignal) {
  return new Promise<void>(done => {
    const look = () => {
      if (!signal.aborted && open > 0 !== there) return
      changed.delete(look)
      signal.removeEventListener('abort', look)
      done()
    }
    changed.add(look)
    signal.addEventListener('abort', look)
    look()
  })
}
