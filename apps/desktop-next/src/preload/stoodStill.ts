import { ipcRenderer } from 'electron'
import { type Cause, type Doing, type Late, PLACE, startClock, STILL } from '@shared/stoodStill'

// The page's part of src/main/stoodStill.ts. It runs here because this shares the page's thread and may read the processor
// time of its process. The page knows nothing of it.

/** Of Chromium's `long-animation-frame`: what a slow frame spent its time on. */
interface SlowFrame extends PerformanceEntry {
  styleAndLayoutStart: number
  scripts: (PerformanceEntry & { invoker: string; invokerType: string; sourceURL: string; sourceCharPosition: number; forcedStyleAndLayoutDuration: number })[]
}

/** How long the clock waits for Chromium's word on the slow frame. */
const WORD = 500

const causeOf = (type: string, invoker: string): Cause =>
  invoker.startsWith('MessagePort') || invoker.startsWith('WebSocket')
    ? 'message'
    : /setTimeout|setInterval/.test(invoker)
      ? 'timer'
      : invoker.startsWith('FrameRequestCallback')
        ? 'frame'
        : type === 'event-listener'
          ? 'input'
          : type.endsWith('-promise')
            ? 'promise'
            : 'other'

function codeOf(frame: SlowFrame): Late['code'] {
  const longest = frame.scripts.reduce<SlowFrame['scripts'][number] | undefined>((most, script) => (most && most.duration >= script.duration ? most : script), undefined)
  const forced = frame.scripts.reduce((sum, script) => sum + script.forcedStyleAndLayoutDuration, 0)
  const layout = Math.round(forced + (frame.styleAndLayoutStart ? frame.startTime + frame.duration - frame.styleAndLayoutStart : 0))
  // Chromium saw no code of the page, and no layout: nothing to say.
  if (!longest && layout < 100) return undefined
  const place = `${longest?.sourceURL.split('/').at(-1)}:${longest?.sourceCharPosition}`
  return {
    script: Math.round(frame.scripts.reduce((sum, script) => sum + script.duration, 0) - forced),
    layout,
    cause: longest ? causeOf(longest.invokerType, longest.invoker) : 'other',
    place: PLACE.test(place) ? place : null,
  }
}

export function watchPage() {
  const tell = (late: Late) => ipcRenderer.send('stood-still', late)
  let slow: SlowFrame[] = []
  let [wheel, key] = [-Infinity, -Infinity]
  window.addEventListener('wheel', () => (wheel = performance.now()), { capture: true, passive: true })
  window.addEventListener('keydown', () => (key = performance.now()), { capture: true, passive: true })
  new PerformanceObserver((list) => {
    for (const entry of list.getEntries()) if (entry.duration >= STILL / 2) slow = [...slow.slice(-4), entry as SlowFrame]
  }).observe({ type: 'long-animation-frame' })

  let address = location.hash
  let openedAt = -Infinity
  const doingAt = (from: number): Doing => {
    if (from < 5_000) return 'starting'
    // A clock's step more: what it stood still on may have come just before.
    const near = from - 1_500
    if (openedAt >= near) return address.startsWith('#/session/') ? 'session' : 'view'
    return wheel >= near && wheel >= key ? 'scrolling' : key >= near ? 'typing' : 'nothing'
  }
  const seeAddress = () => {
    if (location.hash === address) return
    address = location.hash
    openedAt = performance.now()
  }

  const again = startClock({
    worked: () => (process.getCPUUsage().cumulativeCPUUsage ?? 0) * 1_000,
    late(ms, until, worked) {
      seeAddress()
      const to = performance.now()
      stopped += ms
      // The clocks of a page that no one can see run slowly by design.
      if (document.hidden) return
      const doing = doingAt(to - ms)
      setTimeout(() => {
        const frame = slow.findLast(({ startTime, duration }) => startTime < to && startTime + duration > to - ms)
        tell({ who: 'page', ms, until, worked, doing, code: frame && codeOf(frame) })
      }, WORD)
    },
  })

  // Its picture: one frame asked for each two seconds, only while the person has the window in front.
  let asked: number | null = null
  let stopped = 0
  let round = 0
  const drop = () => {
    round++
    asked = null
    stopped = 0
  }
  setInterval(() => {
    seeAddress()
    if (asked !== null || document.hidden || !document.hasFocus()) return
    const from = (asked = performance.now())
    const mine = round
    stopped = 0
    requestAnimationFrame(() => {
      const ms = Math.round(performance.now() - from)
      const until = Date.now()
      // The clock's turn may come after this frame: then the page stood still, and its own note says so.
      setTimeout(() => {
        if (mine !== round) return
        asked = null
        if (ms - stopped >= STILL) tell({ who: 'picture', ms, until, worked: null, doing: doingAt(from) })
      }, 1_100)
    })
  }, 2_000)
  const start = () => {
    drop()
    again()
  }
  document.addEventListener('visibilitychange', start)
  window.addEventListener('blur', drop)
}
