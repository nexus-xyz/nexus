export const PARK_IDLE_MS = 60_000
export const WAKE_NEAR_PX = 80
const DRAW_MS = 10_000
const PING_MS = 5_000
/** One missed answer can be a computer that slept, or a page that took long. */
const MISSED = 2
const RETRY_WINDOW_MS = 60_000

export interface Actions {
  open(): void
  rest(): void
  ping(): void
  end(): void
  failed(): void
}

export class Lifecycle {
  private timer?: ReturnType<typeof setTimeout>
  private pulse?: ReturnType<typeof setInterval>
  private unanswered = 0
  private lastDeath?: number
  private generation = 0
  phase: 'parked' | 'opening' | 'live' | 'saving' | 'closed' = 'parked'
  constructor(private actions: Actions) {}

  wake() {
    if (this.phase !== 'parked') return
    this.phase = 'opening'
    this.timer = setTimeout(() => {
      this.watch()
      this.ping()
    }, DRAW_MS)
    this.actions.open()
  }
  drawn() {
    if (this.phase !== 'opening') return
    this.phase = 'live'
    this.activity()
    this.watch()
  }
  private watch() {
    clearInterval(this.pulse)
    this.unanswered = 0
    this.pulse = setInterval(() => this.ping(), PING_MS)
  }
  private ping() {
    if (this.unanswered >= MISSED) return this.died()
    this.unanswered++
    this.actions.ping()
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
    const now = Date.now()
    const last = this.lastDeath
    this.lastDeath = now
    if (last !== undefined && now - last < RETRY_WINDOW_MS) return this.actions.failed()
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
