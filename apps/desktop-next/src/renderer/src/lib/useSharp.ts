import { useSyncExternalStore } from 'react'

/** Each time the scale changes, the question is another one. */
function watch(changed: () => void) {
  let scale: MediaQueryList
  const next = () => {
    scale = matchMedia(`(resolution: ${devicePixelRatio}dppx)`)
    scale.addEventListener('change', again, { once: true })
  }
  const again = () => {
    next()
    changed()
  }
  next()
  window.addEventListener('resize', changed)
  return () => {
    scale.removeEventListener('change', again)
    window.removeEventListener('resize', changed)
  }
}
/** How many of the screen's pixels one of ours has. It changes with the zoom, and when the window goes to another screen. */
export const useSharp = () => useSyncExternalStore(watch, () => devicePixelRatio)
