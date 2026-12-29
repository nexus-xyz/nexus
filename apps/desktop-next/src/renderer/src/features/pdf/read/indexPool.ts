import type { PdfSource } from '../source'
import type { Measure } from './glyphs'
import { indexed, type Read, type Reply, type Request, type RangeRequest, type RangeAnswer } from './indexReader'
import type { PageIndex } from './pageIndex'

const IDLE_MS = 10_000
const SLICE_MS = 8
const MAX_WORKERS = 6
const IDLE_TIMEOUT_MS = 60

interface Job {
  n: number
  visible: boolean
  resolve: (value: Read) => void
  reject: (error: Error) => void
}

export class IndexPool {
  private readonly ports = new Map<Worker, Job | undefined>()
  private readonly foreground: Job[] = []
  private readonly background: Job[] = []
  private readonly pending = new Set<Job>()
  private readonly slices: (() => void)[] = []
  private idle?: ReturnType<typeof setTimeout>
  private cancelSlice?: () => void
  private closed = false

  constructor(
    private bytes: Uint8Array | PdfSource,
    private readonly pages: number,
    private readonly workers = Math.max(1, Math.min(navigator.hardwareConcurrency - 2 || 1, MAX_WORKERS)),
    // Until worker fonts match the page across the corpus, measure on the page.
    private readonly measure?: Measure,
    private password?: string,
  ) {}

  async page(n: number) {
    const { index, text } = await this.request(n, true)
    return { index, text: text! }
  }

  async all(from: number, each: (n: number, index: PageIndex) => void, held?: (n: number) => PageIndex | undefined) {
    if (this.closed) throw new Error('Index closed')
    from = Math.max(1, Math.min(from, this.pages))
    const order = [from]
    for (let distance = 1; order.length < this.pages; distance++) {
      if (from + distance <= this.pages) order.push(from + distance)
      if (from - distance >= 1) order.push(from - distance)
    }
    // A slow page can finish after its neighbours. Publish them in distance order.
    const ready = new Map<number, PageIndex>()
    let delivered = 0
    let next = 0
    let stopped = false
    const run = async () => {
      while (!stopped && next < order.length) {
        const n = order[next++]!
        const index = held?.(n) ?? (await this.request(n, false)).index
        if (stopped) return
        if (this.closed) throw new Error('Index closed')
        ready.set(n, index)
        while (delivered < order.length && ready.has(order[delivered]!)) {
          const page = order[delivered++]!
          each(page, ready.get(page)!)
          ready.delete(page)
        }
      }
    }
    try {
      await Promise.all(Array.from({ length: Math.min(this.pages, this.workers) }, run))
    } finally {
      stopped = true
    }
  }

  private request(n: number, visible: boolean) {
    return new Promise<Read>((resolve, reject) => {
      if (this.closed) return reject(new Error('Index closed'))
      clearTimeout(this.idle)
      const job = { n, visible, resolve, reject }
      this.pending.add(job)
      const queue = visible ? this.foreground : this.background
      queue.push(job)
      this.dispatch()
    })
  }

  private dispatch() {
    try {
      while (this.foreground.length || this.background.length) {
        let port = [...this.ports].find(([, job]) => !job)?.[0]
        if (!port) {
          if (this.ports.size >= this.workers) return
          const worker = new Worker(new URL('./index.worker.ts', import.meta.url), { type: 'module' })
          port = worker
          this.ports.set(port, undefined)
          port.onmessage = ({ data }: MessageEvent<Reply | RangeRequest | { type: 'failed' }>) => {
            // pdf.js also announces its own port with a ready message.
            if ('n' in data) this.answer(worker, data)
            else if (data.type === 'failed') this.lose(worker)
            else if (data.type === 'range' && !(this.bytes instanceof Uint8Array)) {
              const { begin, end, id } = data
              void this.bytes.read(begin, end).then((bytes) => {
                if (this.ports.has(worker)) worker.postMessage({ type: 'range', id, bytes } satisfies RangeAnswer, [bytes.buffer])
              }).catch(() => this.lose(worker))
            }
          }
          port.onerror = port.onmessageerror = () => this.lose(worker)
          const bytes = this.bytes instanceof Uint8Array ? this.bytes.slice() : new Uint8Array()
          const size = this.bytes instanceof Uint8Array ? undefined : this.bytes.size
          port.postMessage({ type: 'open', bytes, size, password: this.password } satisfies Request, [bytes.buffer])
        }
        const job = this.foreground.shift() ?? this.background.shift()!
        this.ports.set(port, job)
        port.postMessage({ type: 'page', n: job.n, mode: this.measure ? 'content' : job.visible ? 'text' : 'index' } satisfies Request)
      }
    } catch (error) {
      this.close(new Error('Cannot start PDF index worker', { cause: error }))
    }
  }

  /** One page can end its worker. The others go on, and the next request starts a new one. */
  private lose(port: Worker) {
    const job = this.ports.get(port)
    port.terminate()
    this.ports.delete(port)
    if (job && this.pending.delete(job)) job.reject(new Error('PDF index worker failed'))
    this.dispatch()
  }

  private answer(port: Worker, reply: Reply) {
    const job = this.ports.get(port)
    if (!job) return
    this.ports.set(port, undefined)
    this.dispatch()
    const finish = () => {
      if (!this.pending.delete(job)) return
      try {
        if ('error' in reply) throw new Error(reply.error)
        job.resolve('content' in reply ? indexed(reply, this.measure!) : reply)
      } catch (error) {
        job.reject(error as Error)
      }
      if (!this.pending.size) this.idle = setTimeout(() => this.stop(), IDLE_MS)
    }
    if (job.visible || !('content' in reply)) return finish()
    this.slices.push(finish)
    if (!this.cancelSlice) this.schedule()
  }

  private schedule() {
    if (typeof requestIdleCallback === 'function') {
      const id = requestIdleCallback(this.flush, { timeout: IDLE_TIMEOUT_MS })
      this.cancelSlice = () => cancelIdleCallback(id)
    } else {
      const id = setTimeout(() => this.flush())
      this.cancelSlice = () => clearTimeout(id)
    }
  }

  private flush = (deadline?: IdleDeadline) => {
    const end = performance.now() + SLICE_MS
    do {
      this.slices.shift()?.()
    } while (this.slices.length && performance.now() < end && (!deadline || deadline.timeRemaining() > 0))
    this.cancelSlice = undefined
    if (this.slices.length) this.schedule()
  }

  private stop() {
    for (const port of this.ports.keys()) port.terminate()
    this.ports.clear()
  }

  close(error = new Error('Index closed')) {
    this.closed = true
    clearTimeout(this.idle)
    this.cancelSlice?.()
    this.stop()
    for (const job of this.pending) job.reject(error)
    this.pending.clear()
    this.foreground.length = this.background.length = this.slices.length = 0
    this.bytes = new Uint8Array()
    this.password = undefined
  }
}
