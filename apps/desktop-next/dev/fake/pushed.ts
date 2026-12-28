// A cloud server with the `machines` feature: the machines of the world's REST list, pushed, and `changeMachine` on
// them. The engine's fake that is built here has neither. A wake goes through the steps of a start.

import { START } from './data'

/** By the fake's clock, which is not this computer's. */
const BORN = Date.now()
const time = (later = 0) => new Date(START + Date.now() - BORN + later).toISOString()

export type Listed = Record<string, unknown> & { id: string; state: string }

const STEPS = ['machine', 'connect', 'code', 'setup', 'agent']

export class Pushed {
  readonly #subs = new Map<number, (frame: string) => void>()
  #next = 9_000

  constructor(private readonly machines: () => Listed[]) {}

  /** The answer to `watchMachines`, `unwatch` of one, or `changeMachine`; undefined for any other call. */
  answer({ id, call, args = {} }: { id?: number; call?: string; args?: Record<string, unknown> }, send: (frame: string) => void): boolean {
    if (call === 'watchMachines') {
      const sub = ++this.#next
      this.#subs.set(sub, send)
      send(JSON.stringify({ id, ok: { sub } }))
      send(JSON.stringify({ event: 'machinesChanged', sub, payload: { reset: true, rows: this.machines().map(rowOf) } }))
      return true
    }
    if (call === 'unwatch' && this.#subs.delete(args.sub as number)) return (send(JSON.stringify({ id, ok: {} })), true)
    if (call !== 'changeMachine') return false
    const one = this.machines().find((machine) => machine.id === args.machine)
    const kind = (args.change as { kind?: string }).kind
    const error = !args.idempotencyKey ? 'changeMachine needs idempotencyKey.' : !one ? 'No such machine.' : (kind === 'sleep' || kind === 'hold') && one.state !== 'ready' ? 'The machine is not awake.' : undefined
    if (error || !one) return (send(JSON.stringify({ id, error: { type: 'invalid_request_error', code: 'invalid_request', message: error } })), true)
    if (kind === 'sleep') this.#change(one, { state: 'sleeping', hostOnline: false, sleepAt: undefined })
    const minutes = (args.change as { minutes?: number }).minutes
    if (kind === 'hold') this.#change(one, { hold: minutes ? { until: time(minutes * 60_000) } : {} })
    if (kind === 'release') this.#change(one, { hold: undefined })
    if (kind === 'wake' && one.state === 'sleeping') this.#wake(one)
    send(JSON.stringify({ id, ok: { machine: rowOf(one) } }))
    return true
  }

  /** The steps of a start. From the code on, the machine is up. */
  #wake(one: Listed, done: object[] = []) {
    const step = { kind: STEPS[done.length], startedAt: time() }
    this.#change(one, { state: done.length < 2 ? 'starting' : 'ready', hostOnline: done.length >= 2, stopReason: undefined, sleepingSince: undefined, work: undefined, start: [...done, step] })
    setTimeout(() => {
      const all = [...done, { ...step, finishedAt: time() }]
      if (all.length < STEPS.length) this.#wake(one, all)
      else this.#change(one, { start: all })
    }, 1_500)
  }

  /** The machine of a new session comes up, a step at a time. Answers whether it did. `stops`: the step where it ends, with
   *  why it failed there; without a reason it stays in it. */
  begin(one: Listed, wait: number, stops = STEPS.length, failure?: object): Promise<boolean> {
    this.machines().push(one)
    this.#change(one, {})
    return new Promise((ends) => {
      const next = (done: object[]) => {
        if (!this.machines().includes(one)) return
        if (done.length === STEPS.length) return (this.#change(one, { start: done }), ends(true))
        const step = { kind: STEPS[done.length], startedAt: time() }
        this.#change(one, { state: done.length < 2 ? 'starting' : 'ready', hostOnline: done.length >= 2, start: [...done, step] })
        if (done.length === stops && !failure) return
        setTimeout(() => {
          if (!this.machines().includes(one)) return
          if (done.length < stops) return next([...done, { ...step, finishedAt: time() }])
          // As Gateway: a session that failed lets its machine sleep.
          this.#change(one, { state: 'sleeping', hostOnline: false, failure: { ...failure, step: STEPS[done.length] } })
          ends(false)
        }, wait)
      }
      setTimeout(() => next([]), wait)
    })
  }

  /** The machine of `session` loses its connection for `ms`, and stays "ready" all along. */
  restart(session: string, ms: number) {
    const one = this.machines().find((machine) => machine.sessionId === session)
    if (!one) return
    this.#change(one, { hostOnline: false })
    setTimeout(() => this.#change(one, { hostOnline: true }), ms)
  }

  remove(id: string) {
    const all = this.machines()
    const at = all.findIndex((one) => one.id === id)
    if (at < 0) return
    all.splice(at, 1)
    for (const [sub, send] of this.#subs) send(JSON.stringify({ event: 'machinesChanged', sub, payload: { removed: [id] } }))
  }

  #change(one: Listed, change: Record<string, unknown>) {
    Object.assign(one, change)
    for (const [sub, send] of this.#subs) send(JSON.stringify({ event: 'machinesChanged', sub, payload: { rows: [rowOf(one)] } }))
  }
}

const rowOf = (one: Listed) => ({ id: one.id, name: one.name, kind: 'cloud', state: one.state, online: one.hostOnline !== false, session: one.sessionId, sleepAt: one.sleepAt, sleepingSince: one.sleepingSince, sleepReason: one.stopReason, nextRunAt: one.nextRunAt, start: one.start, hold: one.hold, work: one.work, failure: one.failure })
