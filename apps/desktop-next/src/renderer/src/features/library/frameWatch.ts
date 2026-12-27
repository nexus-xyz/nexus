// Whether a page's frame shows the page. A frame that the browser refuses, or that never got through, looks to us like
// any other: its `load` comes too. So only the page's own word counts. The pages host puts it first in every page
// (`{nexusFrame: 1, type: "loaded"}`), and a notice in place of a page says so as well (`type: "notice"`).

/** With no `load` by then it is slow. It may still come. */
export const SLOW = 15_000
/** Loaded, and not a word: what is in the frame is not ours. */
export const SILENT = 2_000
/** The page began and still loads something. It shows as it is by then. */
export const BEGUN = 1_500

export type Lost = 'slow' | 'refused'
export interface FrameWatch {
  /** The frame's `load`. */
  loaded(): void
  /** A message of the frame. True when it was for the watch. */
  heard(data: unknown): boolean
  end(): void
}

/** `here` may come after `lost('slow')`. After `lost('refused')` nothing comes. */
export function watchFrame({ here, lost }: { here(): void; lost(why: Lost): void }): FrameWatch {
  let [begun, load, over] = [false, false, false]
  let timer = setTimeout(() => lost('slow'), SLOW)
  const next = (ms: number, then: () => void) => {
    clearTimeout(timer)
    timer = setTimeout(then, ms)
  }
  const finish = (then: () => void) => {
    clearTimeout(timer)
    over = true
    then()
  }
  return {
    loaded() {
      if (over) return
      load = true
      if (begun) finish(here)
      else next(SILENT, () => finish(() => lost('refused')))
    },
    heard(data) {
      const said = data as { nexusFrame?: unknown; type?: unknown } | null
      if (typeof said !== 'object' || said?.nexusFrame !== 1) return false
      // A page that is here can say what it likes: it only speaks of itself.
      if (over || begun) return true
      if (said.type === 'notice') finish(() => lost('refused'))
      if (said.type === 'loaded') {
        begun = true
        if (load) finish(here)
        else next(BEGUN, () => finish(here))
      }
      return true
    },
    end: () => clearTimeout(timer),
  }
}
