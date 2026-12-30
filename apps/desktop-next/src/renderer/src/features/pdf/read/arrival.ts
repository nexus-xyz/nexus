import { useEffect, useRef } from 'react'
import { inSession } from '@/models/change'
import { mayKeep } from '@/models/kept'
import { isPdfPath, pdfHead, readFile, useFileList } from '@/models/workbench/files'
import { serverOf } from '@/models/workbench/server'
import { platform } from '@/services/platform'

const ARRIVAL_MAX_FILE = 128 * 1024 ** 2
const ARRIVAL_MAX_CLOUD_FILE = 32 * 1024 ** 2
const ARRIVAL_MAX_BYTES_PER_HOUR = 512 * 1024 ** 2
const ARRIVAL_SETTLE_MS = 2_000
const READER_PAUSE_MS = 2_000
const LOW_BATTERY = 0.2
const SLICE_MS = 8
const HOUR = 3_600_000

type File = { path: string; size?: number; sha256?: string }
type Pending = File & { ready: number }
type Charge = { at: number; size: number }
type Budget = { maxFile: number; perHour: number; charges: Charge[] }
interface Dependencies {
  budget: Budget
  probe?(path: string): Promise<{ size: number; sha256: string }>
  has(sha256: string): Promise<boolean>
  index(path: string, signal: AbortSignal, idle: () => Promise<void>, size: number, sha256?: string): Promise<void>
  idle(signal: AbortSignal): Promise<void>
}

export class ArrivalQueue {
  private pending = new Map<string, Pending>()
  private known = new Set<string>()
  private readonly stop = new AbortController()
  private timer?: ReturnType<typeof setTimeout>
  private retryAt = 0
  private running = false
  private paused = false
  private wake?: () => void

  constructor(private readonly deps: Dependencies) {}

  /** A full snapshot. New and changed paths go ahead of the previous batch. */
  offer(files: readonly File[]) {
    if (this.stop.signal.aborted) return
    const present = new Set<string>()
    const fresh = new Map<string, Pending>()
    const recheck = new Map<string, Pending>()
    const ready = Date.now() + ARRIVAL_SETTLE_MS
    for (const file of files) {
      if (!isPdfPath(file.path)) continue
      present.add(file.path)
      const old = this.pending.get(file.path)
      if (old && old.size === file.size && old.sha256 === file.sha256) continue
      this.pending.delete(file.path)
      const batch = !old && this.known.has(file.path) ? recheck : fresh
      batch.set(file.path, { ...file, ready })
    }
    for (const path of this.pending.keys()) if (!present.has(path)) this.pending.delete(path)
    this.pending = new Map([...fresh, ...this.pending, ...recheck])
    this.known = present
    this.schedule()
  }

  pause() {
    this.paused = true
    clearTimeout(this.timer)
  }

  resume() {
    this.paused = false
    this.wake?.()
    this.schedule()
  }

  close() {
    this.stop.abort()
    this.wake?.()
    clearTimeout(this.timer)
    this.pending.clear()
  }

  private idle = async () => {
    const { signal } = this.stop
    for (;;) {
      signal.throwIfAborted()
      if (this.paused) await new Promise<void>((done) => (this.wake = done))
      this.wake = undefined
      signal.throwIfAborted()
      await this.deps.idle(signal)
      signal.throwIfAborted()
      if (!this.paused) return
    }
  }

  private schedule() {
    clearTimeout(this.timer)
    if (this.running || this.paused || !this.pending.size) return
    const now = Date.now()
    if (this.retryAt > now) {
      this.timer = setTimeout(() => this.schedule(), this.retryAt - now)
      return
    }
    let next = Infinity
    let chosen: Pending | undefined
    for (const file of this.pending.values()) {
      next = Math.min(next, file.ready)
      if (file.ready <= now) {
        chosen = file
        break
      }
    }
    if (!chosen) {
      this.timer = setTimeout(() => this.schedule(), next - now)
      return
    }
    this.running = true
    void this.run(chosen).catch(() => {
      // A missing, encrypted or damaged file must not stop the rest.
    }).finally(() => {
      if (this.pending.get(chosen.path) === chosen && chosen.ready <= now) this.pending.delete(chosen.path)
      this.running = false
      this.schedule()
    })
  }

  private async run(file: Pending) {
    const { budget, probe, has, index } = this.deps
    await this.idle()
    if (this.pending.get(file.path) !== file) return
    const { size, sha256 } = file.size === undefined && probe ? await probe(file.path) : file
    if (!size || size > budget.maxFile || size > budget.perHour) return
    await this.idle()
    if (sha256 && await has(sha256)) return
    await this.idle()
    if (this.pending.get(file.path) !== file) return
    const now = Date.now()
    while (budget.charges.length && budget.charges[0]!.at + HOUR <= now) budget.charges.shift()
    if (budget.charges.reduce((sum, charge) => sum + charge.size, size) > budget.perHour) {
      this.retryAt = file.ready = budget.charges[0]!.at + HOUR
      return
    }
    budget.charges.push({ at: now, size })
    await index(file.path, this.stop.signal, this.idle, size, sha256)
  }
}

// Reuse the remainder of an idle callback, including across short worker replies.
function slices() {
  let until = 0
  return (signal: AbortSignal) => new Promise<void>((done) => {
    if (performance.now() < until) return done()
    let id = requestIdleCallback(begin)
    function begin(deadline: IdleDeadline) {
      if (!deadline.timeRemaining()) {
        id = requestIdleCallback(begin)
        return
      }
      signal.removeEventListener('abort', cancel)
      until = performance.now() + Math.min(SLICE_MS, deadline.timeRemaining())
      done()
    }
    function cancel() {
      cancelIdleCallback(id)
      done()
    }
    signal.addEventListener('abort', cancel, { once: true })
  })
}

type Battery = EventTarget & { charging: boolean; level: number }
export function watchArrival(queue: ArrivalQueue) {
  const controller = new AbortController()
  const { signal } = controller
  let battery: Battery | undefined
  let timer: ReturnType<typeof setTimeout> | undefined
  let last = -Infinity
  const update = () => {
    const remaining = last + READER_PAUSE_MS - performance.now()
    const busy = remaining > 0 && document.querySelector('[data-pdf-frame], .pdfViewer')
    clearTimeout(timer)
    if (busy) timer = setTimeout(update, Math.ceil(remaining))
    if (document.visibilityState !== 'visible' || busy || (battery && !battery.charging && battery.level < LOW_BATTERY)) queue.pause()
    else queue.resume()
  }
  const activity = (event: Event) => {
    const target = event.target
    if (!(target instanceof Element)) return
    // The scroll container is the viewer's parent.
    if (!target.closest('[data-pdf-frame], .pdfViewer') && !(event.type === 'scroll' && target.querySelector(':scope > .pdfViewer'))) return
    last = performance.now()
    queue.pause()
    clearTimeout(timer)
    timer = setTimeout(update, READER_PAUSE_MS)
  }
  for (const name of ['scroll', 'pointerdown', 'pointermove', 'pointerup', 'pdfactivity']) document.addEventListener(name, activity, { capture: true, signal })
  document.addEventListener('visibilitychange', update, { signal })
  const device: Navigator & { getBattery?(): Promise<Battery> } = navigator
  void device.getBattery?.().then((found) => {
    if (signal.aborted) return
    battery = found
    for (const name of ['chargingchange', 'levelchange']) found.addEventListener(name, update, { signal })
    update()
  }).catch(() => {})
  update()
  return () => {
    controller.abort()
    clearTimeout(timer)
    queue.close()
  }
}

const budgets = new Map<string, Budget>()
const sessions = new Map<string, { queue: ArrivalQueue; end(): void; users: number }>()

function start(session: string) {
  const maxFile = serverOf(session) === 'cloud' ? ARRIVAL_MAX_CLOUD_FILE : ARRIVAL_MAX_FILE
  const budget = budgets.get(session) ?? { maxFile, perHour: ARRIVAL_MAX_BYTES_PER_HOUR, charges: [] }
  budgets.set(session, budget)
  const queue = new ArrivalQueue({
    budget,
    idle: slices(),
    // A recursive listing gives only names. Even the shortest range gives the whole size and hash.
    probe: (path) => inSession(session, 'readSessionFile', { path, length: 1 }),
    has: async (sha) => (await import('./arrivalIndex')).hasIndex(sha),
    async index(path, signal, idle, size, sha256) {
      // The desktop app keeps pdf.js out of this page.
      if (location.origin === 'app://nexus') {
        const { indexAway } = await import('../process/indexAway')
        for (;;) {
          const file = await pdfHead(session, path)
          if (signal.aborted || file.cut || file.size !== size || file.sha256 !== sha256) return
          if (await indexAway(file, signal) || signal.aborted) return
          await idle()
        }
      }
      const file = await readFile(session, path)
      if (signal.aborted || file.cut || file.size !== size || file.sha256 !== sha256) return
      const { indexPdf } = await import('./arrivalIndex')
      await indexPdf(file.bytes, file.sha256, signal, idle)
    },
  })
  return { queue, end: watchArrival(queue), users: 0 }
}

export function useArrivalIndex(session: string) {
  const list = useFileList(session, true)
  const active = useRef<ReturnType<typeof start> | undefined>(undefined)
  useEffect(() => () => {
    const current = active.current
    if (current && --current.users === 0) {
      current.end()
      sessions.delete(session)
      const budget = budgets.get(session)
      setTimeout(() => {
        if (!sessions.has(session) && budgets.get(session) === budget && !budget?.charges.some(({ at }) => at + HOUR > Date.now())) budgets.delete(session)
      }, HOUR)
    }
    active.current = undefined
  }, [session])
  useEffect(() => {
    const entries = list.data?.entries
    if (!entries || !platform().has.desktop) return
    let gone = false
    void mayKeep().then((allowed) => {
      if (!allowed || gone) return
      const files = entries.filter((entry) => entry.kind === 'file' && isPdfPath(entry.path))
      if (!files.length && !active.current) return
      if (!active.current) {
        const current = sessions.get(session) ?? start(session)
        current.users++
        sessions.set(session, current)
        active.current = current
      }
      active.current.queue.offer(files.map(({ path }) => ({ path })))
    })
    return () => { gone = true }
  }, [session, list.data, list.dataUpdatedAt])
}

/** {@link useArrivalIndex} as a part that draws nothing, so its code can load apart from the session's page. */
export function ArrivalIndex({ session }: { session: string }) {
  useArrivalIndex(session)
  return null
}
