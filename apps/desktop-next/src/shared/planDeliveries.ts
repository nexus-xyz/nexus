import type { PlanDelivery } from './contract'

/** How the plan gets to the machine of each session, as the view says it. One run at a time for each. */
export class Deliveries {
  all: Record<string, PlanDelivery> = {}
  constructor(private readonly tell: () => void) {}

  /** `agent`: whose plan it is. `quiet`: what it says now stays until there is news. Nothing starts while one runs. */
  start(session: string, agent: string, quiet: boolean, work: (goesOn: () => boolean) => Promise<PlanDelivery | undefined>, whyOf: (error: unknown) => string | undefined): void {
    if (this.#running.has(session)) return
    const mine = {}
    this.#running.set(session, mine)
    const goesOn = () => this.#running.get(session) === mine
    const say = (now: PlanDelivery | undefined) => {
      const { [session]: before, ...others } = this.all
      this.all = now ? { ...others, [session]: now } : others
      if (JSON.stringify(before) !== JSON.stringify(now)) this.tell()
    }
    if (!quiet) say({ state: 'waiting', agent })
    const over = (end: PlanDelivery | undefined) => {
      if (!goesOn()) return
      this.#running.delete(session)
      say(end)
    }
    void work(goesOn).then(over, (error: unknown) => over({ state: 'failed', agent, why: whyOf(error) }))
  }
  readonly #running = new Map<string, object>()

  /** Somebody else is here: only one that still runs may tell, so none does. */
  clear() {
    this.#running.clear()
    this.all = {}
  }
}
