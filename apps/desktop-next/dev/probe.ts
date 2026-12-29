import type { CDPSession, Page } from 'playwright-core'

// What dev/interactions.ts reads in the page while it acts: when the result of an input is on the screen, long tasks,
// missed frames and React's commits.

interface Probe {
  commits: number
  long: [number, number][]
  frames: number[]
  t0: number
  keys: number[]
  key?: (event: KeyboardEvent) => void
  shown: Promise<number>
  arm(test: string): void
}
declare global {
  interface Window {
    probe: Probe
  }
}

/** Runs before React: it tells a devtools hook of each commit. */
export const PROBE = `(() => {
  globalThis.__name = (value) => value
  const probe = window.probe = { commits: 0, long: [], frames: [], t0: 0 }
  window.__REACT_DEVTOOLS_GLOBAL_HOOK__ = { supportsFiber: true, renderers: new Map(), inject: () => 1, onCommitFiberRoot: () => probe.commits++, onCommitFiberUnmount() {}, onPostCommitFiberRoot() {} }
  new PerformanceObserver((list) => list.getEntries().forEach((one) => probe.long.push([one.startTime, one.duration]))).observe({ type: 'longtask', buffered: true })
  const frame = (now) => { probe.frames.push(now); if (probe.frames.length > 20000) probe.frames.splice(0, 10000); requestAnimationFrame(frame) }
  requestAnimationFrame(frame)
  for (const type of ['pointerdown', 'keydown', 'wheel']) addEventListener(type, (event) => { if (probe.waits && !probe.t0) probe.t0 = event.timeStamp }, { capture: true, passive: true })
  // Resolves with the time of the first picture in which \`test\` holds.
  probe.arm = (test) => {
    const check = new Function('return (' + test + ')')
    probe.t0 = 0
    probe.waits = true
    probe.shown = new Promise((done, fail) => {
      const from = performance.now()
      const drawn = new MessageChannel()
      drawn.port1.onmessage = () => { probe.waits = false; done(performance.now() - probe.t0); drawn.port1.close(); drawn.port2.close() }
      const look = () => {
        if (probe.t0 && check()) return drawn.port2.postMessage(0)
        if (performance.now() - from > 120000) return fail(new Error('never shown: ' + test))
        requestAnimationFrame(look)
      }
      requestAnimationFrame(look)
    })
  }
})()`

export interface Sample {
  ms: number
  /** Long tasks over 50 ms from the input until the page rested. */
  long: number[]
  dropped: number
  commits: number
  /** Time of the page's main thread in tasks, scripts, style and layout, in ms. */
  task: number
  script: number
  style: number
  layout: number
}

const metrics = async (cdp: CDPSession) => Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map(({ name, value }) => [name, value]))

/**
 * One act and what it cost. `test` is true in the page once the result shows. `act` is real input, or `evaluate` for a
 * change of the address, which then starts the clock itself. `rest`: how long after that still counts.
 */
export async function sample(page: Page, cdp: CDPSession, test: string, act: () => Promise<unknown>, rest = 250): Promise<Sample> {
  await page.evaluate((test) => window.probe.arm(test), test)
  const before = await metrics(cdp)
  const commits = await page.evaluate(() => window.probe.commits)
  const from = await page.evaluate(() => performance.now())
  await act()
  const ms = await page.evaluate(() => window.probe.shown as Promise<number>)
  await page.waitForTimeout(rest)
  const after = await metrics(cdp)
  const seen = await page.evaluate((from) => {
    const { probe } = window
    const t0 = probe.t0 || from
    const to = performance.now()
    const frames = probe.frames.filter((at: number) => at >= t0 - 17 && at <= to)
    let dropped = 0
    for (let i = 1; i < frames.length; i++) dropped += Math.max(0, Math.round((frames[i]! - frames[i - 1]!) / (1000 / 60)) - 1)
    return { dropped, commits: probe.commits, long: probe.long.filter(([at, ms]) => at + ms > t0).map(([, ms]) => Math.round(ms)) }
  }, from)
  const spent = (name: string) => Math.round(((after[name] ?? 0) - (before[name] ?? 0)) * 10_000) / 10
  return { ms: Math.round(ms * 10) / 10, long: seen.long, dropped: seen.dropped, commits: seen.commits - commits, task: spent('TaskDuration'), script: spent('ScriptDuration'), style: spent('RecalcStyleDuration'), layout: spent('LayoutDuration') }
}

export const pick = (values: readonly number[], part: number) => [...values].sort((a, b) => a - b)[Math.min(values.length - 1, Math.floor(values.length * part))] ?? 0

export function summary(name: string, all: readonly Sample[]) {
  const of = (key: keyof Omit<Sample, 'long'>, part = 0.5) => pick(all.map((one) => one[key]), part)
  const long = all.flatMap((one) => one.long)
  return { name, n: all.length, p50: of('ms'), p95: of('ms', 0.95), worst: of('ms', 1), longTasks: long.length, longestTask: Math.max(0, ...long), dropped: of('dropped'), commits: of('commits'), taskMs: of('task'), scriptMs: of('script'), styleMs: of('style'), layoutMs: of('layout') }
}
