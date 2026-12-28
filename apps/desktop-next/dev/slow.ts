import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { loadavg } from 'node:os'
import { resolve } from 'node:path'
import type { ElectronApplication, Page } from 'playwright-core'

// Once, a frame took 22 s, and nothing was left to say why (docs/ARCHITECTURE.md, "What makes it slow"). The scripts that measure the
// app run with this: Chromium keeps the last part of its own trace in memory, and it is written down only when a task or
// a frame took too long. Beside it goes what the computer did, second by second, for a full computer stops an app too.

/** A task, or the time between two frames of a window that shows, in ms. */
const SLOW = Number(process.env.SLOW ?? 2_000)
/** So many traces of one run. The first says the most. */
const MOST = 3
/** What the computer did is kept for so many seconds. */
const SECONDS = 90
const TRACED = {
  recording_mode: 'record-continuously',
  trace_buffer_size_in_kb: 100_000,
  included_categories: ['toplevel', 'devtools.timeline', 'blink.user_timing', 'v8', 'disabled-by-default-v8.cpu_profiler', '__metadata'],
  excluded_categories: ['*'],
}

export interface Slow {
  what: 'task' | 'frame'
  ms: number
  /** Opens in ui.perfetto.dev. `strings` finds the names of functions in it. */
  trace: string
}

/** Keeps a trace of `page` until `done`, which answers what was too slow. Call `done` before the app closes. */
export async function keepSlow(app: ElectronApplication, page: Page, name: string): Promise<{ done(): Promise<Slow[]> }> {
  await mkdir('out', { recursive: true })
  const slow: Slow[] = []
  const start = () => app.evaluate(({ contentTracing }, options) => contentTracing.startRecording(options as Electron.TraceConfig), TRACED)
  const stop = (path?: string) => app.evaluate(({ contentTracing }, path) => contentTracing.stopRecording(path), path)

  const computer: Record<string, unknown>[] = []
  let last = performance.now()
  const second = setInterval(() => {
    // Late itself: then the whole computer stood still, and not only the app.
    const late = Math.round(performance.now() - last - 1_000)
    last = performance.now()
    void look().then((now) => {
      computer.push({ at: new Date().toISOString(), scriptLateMs: late, ...now })
      if (computer.length > SECONDS) computer.shift()
    })
  }, 1_000)

  let writing: Promise<void> | undefined
  await page.exposeFunction('tooSlow', (what: Slow['what'], ms: number) => {
    // A long task is a long frame too: one trace for both.
    if (writing || slow.length >= MOST) return
    const trace = resolve(`out/slow-${name}-${slow.length + 1}.pftrace`)
    slow.push({ what, ms, trace })
    console.log(`A ${what} took ${ms} ms. Its trace: ${trace}`)
    writing = (async () => {
      // What ran last is handed in a moment after it ended.
      await new Promise((done) => setTimeout(done, 1_500))
      await stop(trace)
      await writeFile(trace.replace(/\.pftrace$/, '-computer.json'), JSON.stringify(computer, null, 1))
      if (slow.length < MOST) await start()
    })()
      .catch((error: unknown) => console.log('The trace was not kept:', String(error)))
      .finally(() => (writing = undefined))
  })
  const watch = (most: number) => {
    const told = (what: 'task' | 'frame', ms: number) => void (window as unknown as { tooSlow(what: string, ms: number): Promise<void> }).tooSlow(what, Math.round(ms))
    new PerformanceObserver((list) => list.getEntries().forEach(({ duration }) => duration > most && told('task', duration))).observe({ type: 'longtask' })
    let before = performance.now()
    const frame = (now: number) => {
      if (now - before > most) told('frame', now - before)
      before = now
      requestAnimationFrame(frame)
    }
    requestAnimationFrame(frame)
    // A hidden window has no frames, and that is right.
    document.addEventListener('visibilitychange', () => (before = performance.now()))
  }
  await start()
  // After a reload too. tsx puts this helper in functions, and the page does not have it.
  await page.addInitScript({ content: 'globalThis.__name = (value) => value' })
  await page.addInitScript(watch, SLOW)
  await page.evaluate(watch, SLOW)
  return {
    async done() {
      clearInterval(second)
      await writing
      if (slow.length < MOST) await stop().catch(() => undefined)
      return slow
    },
  }
}

/** Linux says how long programs waited for the processor, for memory and for the disk. Elsewhere only the load. */
async function look(): Promise<Record<string, unknown>> {
  const read = (path: string) => readFile(path, 'utf8').catch(() => '')
  const [cpu, memory, io, vm] = await Promise.all(['/proc/pressure/cpu', '/proc/pressure/memory', '/proc/pressure/io', '/proc/vmstat'].map(read))
  // In µs since the computer started, and pages: what counts is how much they grow from one second to the next.
  const waited = (text = '') => Number(/some .*total=(\d+)/.exec(text)?.[1] ?? 0)
  const pages = (which: string) => Number(new RegExp(`^${which} (\\d+)`, 'm').exec(vm ?? '')?.[1] ?? 0)
  return { load: loadavg()[0], waited: { cpu: waited(cpu), memory: waited(memory), io: waited(io) }, swapped: { in: pages('pswpin'), out: pages('pswpout') } }
}
