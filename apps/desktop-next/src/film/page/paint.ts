import { start } from '../timing'

type FilmWindow = Window & { remotion_delayRenderHandles?: number[] }

export function held() {
  return !!(window as FilmWindow).remotion_delayRenderHandles?.length || document.fonts.status === 'loading'
}

// An animation callback runs before the compositor takes its picture.
// Count from the visible commit and restart if a film adds a late hold.
export function painted(stage: HTMLElement, matches: () => boolean, signal: AbortSignal, reveal?: () => void) {
  const finish = start('paint')
  return new Promise<void>((resolve, reject) => {
    let handle = 0
    let ticks = 0
    let ready: Promise<unknown> | undefined
    let visible = !reveal
    let finished = false
    const fonts = document.fonts
    const decoded = new Map<HTMLImageElement, { src: string; done: Promise<void> }>()
    function clear() {
      finished = true
      cancelAnimationFrame(handle)
      signal.removeEventListener('abort', cancel)
      fonts.removeEventListener?.('loading', reset)
      fonts.removeEventListener?.('loadingdone', reset)
      fonts.removeEventListener?.('loadingerror', failed)
      finish()
    }
    function fail(error: unknown) {
      clear()
      reject(error)
    }
    const cancel = () => fail(signal.reason)
    const failed = () => fail(Error("Couldn't load the film's fonts."))
    function reset() {
      ready = undefined
      ticks = 0
    }
    function blocked() {
      return !matches() || held() || Array.from(stage.querySelectorAll('video')).some((video) => video.seeking || video.readyState < 2)
    }
    function check(tick: boolean) {
      if (finished) return
      if (blocked()) reset()
      else {
        const images = Array.from(stage.querySelectorAll('img'))
        for (const image of images) {
          const src = image.currentSrc || image.src
          if (decoded.get(image)?.src === src) continue
          decoded.set(image, { src, done: image.decode() })
          reset()
        }
        if (!ready) {
          const resources = Promise.all([fonts.ready, ...images.map((image) => decoded.get(image)!.done)])
          ready = resources
          resources.then(() => {
            if (finished || ready !== resources) return
            if (blocked()) return reset()
            if (!visible) {
              visible = true
              reveal?.()
            }
          }, fail)
        }
        if (visible && tick && ++ticks === 2) {
          const resources = ready
          resources.then(() => {
            if (finished) return
            if (resources !== ready || blocked()) {
              reset()
              check(false)
              return
            }
            clear()
            resolve()
          }, fail)
          return
        }
      }
      handle = requestAnimationFrame(() => check(true))
    }
    if (signal.aborted) return cancel()
    signal.addEventListener('abort', cancel, { once: true })
    fonts.addEventListener?.('loading', reset)
    fonts.addEventListener?.('loadingdone', reset)
    fonts.addEventListener?.('loadingerror', failed)
    check(false)
  })
}

export function deadline(signal: AbortSignal, milliseconds: number) {
  const controller = new AbortController()
  const stop = () => controller.abort(signal.reason)
  const timer = setTimeout(() => controller.abort(Error("Couldn't draw the frame in time.")), milliseconds)
  function clear() {
    clearTimeout(timer)
    signal.removeEventListener('abort', stop)
  }
  controller.signal.addEventListener('abort', clear, { once: true })
  if (signal.aborted) stop()
  else signal.addEventListener('abort', stop, { once: true })
  return { controller, clear }
}

export function until<T>(task: Promise<T>, signal: AbortSignal) {
  return new Promise<T>((resolve, reject) => {
    const stop = () => reject(signal.reason)
    if (signal.aborted) return stop()
    signal.addEventListener('abort', stop, { once: true })
    task.then(resolve, reject).finally(() => signal.removeEventListener('abort', stop))
  })
}
