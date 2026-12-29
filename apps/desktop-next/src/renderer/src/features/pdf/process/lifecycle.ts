export const PARK_IDLE_MS = 60_000
export const WAKE_NEAR_PX = 80
const DRAW_MS = 10_000
const PING_MS = 5_000
/** One missed answer can be a computer that slept, or a page that took long. */
const MISSED = 2
/** A reader that lasted this long may start again, however often one ended before. */
const LASTED_MS = 60_000

export interface Actions {
  open(): void
  rest(): void
  ping(): void
  end(): void
  fallback(): void
  failed(): void
}

export class Lifecycle {
  private timer?: ReturnType<typeof setTimeout>
  private pulse?: ReturnType<typeof setInterval>
  private unanswered = 0
  private drawnAt = 0
  private retries = 0
  private generation = 0
  phase: 'parked' | 'opening' | 'live' | 'saving' | 'closed' = 'parked'
  constructor(private actions: Actions) {}

  wake() {
    if (this.phase !== 'parked') return
    this.phase = 'opening'
    this.timer = setTimeout(() => {
      this.close()
      this.actions.fallback()
    }, DRAW_MS)
    this.actions.open()
  }
  drawn() {
    if (this.phase !== 'opening') return
    this.phase = 'live'
    this.activity()
    this.unanswered = 0
    this.drawnAt = Date.now()
    this.pulse = setInterval(() => {
      if (this.unanswered >= MISSED) return this.died()
      this.unanswered++
      this.actions.ping()
    }, PING_MS)
  }
  pong() { this.unanswered = 0 }
  activity() {
    if (this.phase !== 'live' && this.phase !== 'saving') return
    this.generation++
    this.phase = 'live'
    clearTimeout(this.timer)
    this.timer = setTimeout(() => this.rest(), PARK_IDLE_MS)
  }
  rest() {
    if (this.phase !== 'live') return
    clearTimeout(this.timer)
    this.phase = 'saving'
    this.actions.rest()
  }
  async picture(make: () => Promise<(() => void) | undefined>) {
    if (this.phase !== 'saving') return
    const current = ++this.generation
    const show = await make().catch(() => undefined)
    if (current !== this.generation) return
    if (!show) return this.activity()
    show()
    this.stop()
    this.phase = 'parked'
  }
  died() {
    if (this.phase === 'parked' || this.phase === 'closed') return
    this.close()
    if (this.drawnAt && Date.now() - this.drawnAt > LASTED_MS) this.retries = 0
    this.drawnAt = 0
    if (this.retries++) return this.actions.failed()
    this.phase = 'parked'
    this.wake()
  }
  private stop() {
    this.generation++
    clearTimeout(this.timer)
    clearInterval(this.pulse)
    this.actions.end()
  }
  close() {
    if (this.phase !== 'closed' && this.phase !== 'parked') this.stop()
    this.phase = 'closed'
  }
}
