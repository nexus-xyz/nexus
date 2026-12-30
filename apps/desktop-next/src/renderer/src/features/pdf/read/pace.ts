/** Faster than this, in pixels a millisecond, a page goes by in a sixth of a second: nobody reads it or points at it. */
const FAST = 6
/** One long step is a jump. A person who flings makes many. */
const STEPS = 3
/** No scroll for this long, and the pages are read again. */
const STILL_MS = 80

/** How fast the pages go by. What only a reader needs of a page waits until one can read. */
export class Pace {
  private last = 0
  private top = 0
  private steps = 0
  private timer?: ReturnType<typeof setTimeout>
  private waiting: (() => void)[] = []

  constructor(private readonly host: HTMLElement, signal: AbortSignal) {
    this.top = host.scrollTop
    host.addEventListener('scroll', () => this.moved(performance.now(), host.scrollTop), { passive: true, signal })
    signal.addEventListener('abort', () => this.slow())
  }

  get fast() {
    return this.steps >= STEPS
  }

  /** At once, unless pages fly by. */
  settled(): Promise<void> | undefined {
    return this.fast ? new Promise((done) => this.waiting.push(done)) : undefined
  }

  moved(now: number, top: number) {
    const time = now - this.last
    const speed = Math.abs(top - this.top) / Math.max(time, 1)
    this.last = now
    this.top = top
    if (time > STILL_MS || speed < FAST) return this.slow()
    if (++this.steps === STEPS) this.host.setAttribute('data-flying', '')
    clearTimeout(this.timer)
    this.timer = setTimeout(() => this.slow(), STILL_MS)
  }

  private slow() {
    if (this.fast) this.host.removeAttribute('data-flying')
    this.steps = 0
    clearTimeout(this.timer)
    for (const done of this.waiting.splice(0)) done()
  }
}
