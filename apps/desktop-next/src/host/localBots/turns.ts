import { createHash, randomUUID } from 'node:crypto'
import { GatewayError } from '@shared/gateway'
import { bool, num, obj, seg, str } from '@shared/rest/read'
import { log } from '../log'
import { type Book, type ClaimBot, type Ended, type Held, type Store, withTurn } from './kept'

// A local bot is one long conversation on its owner's computer. While this app is open, and the server has
// `features.localBotConversation`, it claims its local bots' turns, one at a time, and runs each in the bot's one session
// of the engine on this computer. The server holds the turn's lease and hears only markers: no words pass through it.
//
// States, and what moves between them (turns.test.ts has a test for each):
//   off      → idle      signed in, the engine runs, and the server has the feature
//   idle     → idle      a claim finds no turn (204): ask again after POLL_MS
//   idle     → claimed   a claim answers a turn. It is kept on disk at once
//   idle     → ending    a claim answers a turn `resumed` that the engine here already took: this app lost it, so the
//                        agent stops and the turn ends `interrupted` (`not_resumed`)
//   idle     → backoff   a claim or the feature's read fails: ask again later, twice as late each time
//   backoff  → idle      the wait is over
//   idle     → off       the server has no such call (404), or the feature is off
//   claimed  → running   the server heard `turnStart`, then the engine took the message: in the bot's one session, or in
//                        a new one when the turn opens a conversation or starts another generation
//   claimed  → ending    the engine refused the message: the turn failed
//   running  → running   the server heard `user`; then each renew keeps the lease, well inside it
//   running  → ending    the engine stayed away for ENGINE_GONE_MS, or the app closed before the engine took the message
//   running  → ending    the engine's turn ended, or a renew said `stop` (the agent is stopped)
//                        The end goes out as `completed`, `error` or `interrupted`
//   ending   → idle      the server heard `turnEnd`
//   any held → idle      `lease_lost` or 404: the turn is another's now. The agent stops, and the turn is dropped
//   any held → idle      the server was out of reach past the lease: the server ended or gave back the turn
//   (quit)   → held      the app quits: the turn stays on disk. The next start renews it and goes on, or drops it

export interface Rest {
  post<T>(path: string, body?: unknown, headers?: Record<string, string>): Promise<T>
  shared<T>(path: string, maxAge?: number): Promise<T>
}
/** The engine on this computer, as a turn needs it. */
export interface Engine {
  ready(): boolean
  /** Sends the turn's message to `session`, or to a new session when there is none. */
  start(turn: { session?: string; bot: ClaimBot; prompt: string; key: string }): Promise<{ session: string; turn: string; start: number }>
  /** Waits up to `ms` for the turn to end. Undefined: it still runs. */
  wait(session: string, turn: string, ms: number): Promise<Ended | undefined>
  stop(session: string): Promise<void>
  /** The seq of the session's last event. */
  head(session: string): Promise<number>
}
export interface ForTurns {
  /** Undefined: nobody is signed in. */
  rest(): Rest | undefined
  /** Whose turns these are: the server and the person. */
  scope(): string | undefined
  engine: Engine
  store: Store
  computer(): string
  /** The agents the engine here can run, for the claim. Undefined: not known, so any. */
  agents?(): Promise<readonly string[] | undefined>
  now?(): number
}

export type State =
  | { kind: 'off' }
  | { kind: 'idle' }
  | { kind: 'backoff'; tries: number; until: number }
  | { kind: 'claimed' | 'running' | 'ending'; run: string }

export const CLAIM = '/v1/bots/local/turns/claim'
const turnPath = (run: string, action: 'renew' | 'marks') => `/v1/bots/local/turns/${seg(run)}/${action}`

/** Between two claims that found nothing. */
export const POLL_MS = 10_000
/** How long the feature's answer stands, and how long a server without it is left alone. */
export const FLAG_MS = 5 * 60_000
/** Signed out, or no engine: looked at again so soon. */
export const OFF_MS = 30_000
const BACKOFF_MS = 5_000
export const MOST_BACKOFF_MS = 5 * 60_000
/** A renew goes out at the latest a third of the lease before it ends, and at least this often. The server sweeps every 20 s. */
export const RENEW_MS = 10_000
const LEAST_MS = 500
/** An engine that does not answer for this long failed the turn. */
export const ENGINE_GONE_MS = 2 * 60_000

/** A turn's end, as the server takes it. */
export const STATUS: Record<Ended, string> = { done: 'completed', failed: 'error', stopped: 'interrupted' }

const lost = (error: unknown) => error instanceof GatewayError && (error.status === 404 || (error.status === 409 && error.code === 'lease_lost'))
const reached = (error: unknown) => error instanceof GatewayError && error.status > 0 && error.status < 500
const said = (error: unknown) => (error instanceof GatewayError ? (error.code ?? String(error.status)) : (error as Error)?.message)

/** A claim's answer, or undefined when it names no turn this app can run. */
export function heldOf(answer: unknown): Held | undefined {
  const a = obj(answer)
  // `run` is the bot's run and `bot` the bot, each whole.
  const run = str(obj(a.run).id)
  const b = obj(a.bot)
  const [token, inputId, leaseUntilMs] = [str(a.token), str(a.inputId), num(a.leaseUntilMs)]
  if (!run || !token || !inputId || leaseUntilMs === undefined || !str(b.id)) return undefined
  const words = (value: unknown) => str(value) || undefined
  const bot: ClaimBot = { id: str(b.id), name: words(b.name), agent: words(b.agent), model: words(b.model), effort: words(b.effort) }
  return {
    run,
    token,
    leaseUntilMs,
    bot: Object.fromEntries(Object.entries(bot).filter(([, value]) => value !== undefined)) as ClaimBot,
    inputId,
    generation: num(a.generation) ?? 0,
    opening: bool(a.opening),
    prompt: str(a.prompt),
    ...(a.resumed === true && { resumed: true }),
  }
}

export class LocalTurns {
  #state: State = { kind: 'off' }
  #flag: { at: number; on: boolean; scope?: string } = { at: -Infinity, on: false }
  #claimKey: string | undefined
  #agents: { at: number; names: readonly string[] | undefined } | undefined
  #engineSince: number | undefined
  #timer: ReturnType<typeof setTimeout> | undefined
  #over = true
  #stepping: Promise<number> | undefined

  constructor(private readonly deps: ForTurns) {}

  get state(): State {
    return this.#state
  }
  #now = () => this.deps.now?.() ?? Date.now()

  /** Runs by itself until `quit`. */
  begin() {
    this.#over = false
    this.poke()
  }
  /** Something changed, such as who is signed in: the next step comes now. */
  poke() {
    if (this.#over) return
    this.#agents = undefined
    clearTimeout(this.#timer)
    void (this.#stepping ?? this.#loop())
  }
  async #loop() {
    const ms = await (this.#stepping = this.step().finally(() => (this.#stepping = undefined)))
    if (this.#over) return
    this.#timer = setTimeout(() => void this.#loop(), ms)
    this.#timer.unref?.()
  }
  /** The app quits. A turn that runs stays on disk: the next start goes on with it while its lease holds. */
  quit() {
    this.#over = true
    clearTimeout(this.#timer)
  }

  /** Where the turns of `bot` are in its session on this computer. */
  turnsOf(bot: string) {
    const scope = this.deps.scope()
    return scope ? (this.deps.store.read(scope).bots[bot] ?? null) : null
  }

  /** One move of the state machine. Answers how long until the next. */
  async step(): Promise<number> {
    const rest = this.deps.rest()
    const scope = this.deps.scope()
    if (!rest || !scope) return this.#to({ kind: 'off' }, OFF_MS)
    const held = this.deps.store.read(scope).held
    if (held) return this.#go(rest, scope, held)
    if (!this.deps.engine.ready()) return this.#to({ kind: 'off' }, OFF_MS)
    const state = this.#state
    if (state.kind === 'backoff' && this.#now() < state.until) return state.until - this.#now()
    try {
      if (!(await this.#on(rest, scope))) return this.#to({ kind: 'off' }, FLAG_MS)
      return await this.#claim(rest, scope)
    } catch (error) {
      return this.#backoff(error)
    }
  }

  #to(state: State, ms: number) {
    this.#state = state
    return ms
  }
  #backoff(error: unknown) {
    const tries = this.#state.kind === 'backoff' ? this.#state.tries + 1 : 1
    const wait = Math.min(MOST_BACKOFF_MS, BACKOFF_MS * 2 ** (tries - 1))
    if (tries === 1) log('warn', `local bot turns: could not claim (${said(error)}), trying again later`)
    return this.#to({ kind: 'backoff', tries, until: this.#now() + wait }, wait)
  }

  async #on(rest: Rest, scope: string): Promise<boolean> {
    if (this.#flag.scope === scope && this.#now() - this.#flag.at < FLAG_MS) return this.#flag.on
    const me = obj(await rest.shared('/v1/tenants/me', FLAG_MS))
    this.#flag = { at: this.#now(), on: obj(me.features).localBotConversation === true, scope }
    return this.#flag.on
  }

  async #claim(rest: Rest, scope: string): Promise<number> {
    // The same key until an answer comes: a turn the server gave to a lost answer is given again, not a second one.
    this.#claimKey ??= randomUUID()
    const agents = await this.#agentsHere()
    let answer: unknown
    try {
      answer = await rest.post(CLAIM, { computerId: this.deps.computer(), ...(agents && { agents }) }, { 'Idempotency-Key': this.#claimKey })
    } catch (error) {
      if (reached(error)) this.#claimKey = undefined
      if (error instanceof GatewayError && error.status === 404) {
        // A server without local turns.
        this.#flag = { at: this.#now(), on: false, scope }
        return this.#to({ kind: 'off' }, FLAG_MS)
      }
      throw error
    }
    this.#claimKey = undefined
    const held = heldOf(answer)
    if (!held) return this.#to({ kind: 'idle' }, POLL_MS)
    const was = this.deps.store.read(scope).bots[held.bot.id]
    const place = held.resumed && was?.generation === held.generation ? was.turns[held.run] : undefined
    if (was && place) {
      // This computer took the turn before and lost it: what the agent did with it is not known here.
      log('info', 'local bot turns: a turn came back that this app lost, ending it')
      await this.deps.engine.stop(was.session).catch(() => {})
      this.#keep(scope, (book) => ({ ...book, held: { ...held, began: true, session: was.session, start: place.start, told: true, ended: { status: 'stopped', reason: 'not_resumed' } } }))
      return this.#to({ kind: 'ending', run: held.run }, 0)
    }
    this.#keep(scope, (book) => ({ ...book, held }))
    return this.#to({ kind: 'claimed', run: held.run }, 0)
  }

  /** The engine's agents, read again after FLAG_MS or a poke. */
  async #agentsHere() {
    const { agents } = this.deps
    if (!agents) return undefined
    if (!this.#agents || this.#now() - this.#agents.at >= FLAG_MS) this.#agents = { at: this.#now(), names: await agents().catch(() => undefined) }
    return this.#agents.names
  }

  #keep(scope: string, change: (book: Book) => Book) {
    const { store } = this.deps
    store.write(scope, change(store.read(scope)))
  }
  #hold(scope: string, held: Held) {
    this.#keep(scope, (book) => ({ ...book, held }))
  }
  #drop(scope: string, held: Held, why: string) {
    log('info', `local bot turns: dropped a turn (${why})`)
    this.#keep(scope, ({ held: _held, ...book }) => (held.session && held.start !== undefined ? withTurn(book, held.bot.id, held.session, held.generation, held.run, { start: held.start }) : book))
    return this.#to({ kind: 'idle' }, 0)
  }

  async #marks(rest: Rest, held: Held, event: Record<string, unknown>) {
    // One key per lease and marker: a retry is the same marker, and a turn claimed again is a new lease.
    const lease = createHash('sha256').update(held.token).digest('hex').slice(0, 16)
    await rest.post(turnPath(held.run, 'marks'), { token: held.token, events: [{ ...event, inputId: held.inputId }] }, { 'Idempotency-Key': `${held.run}:${lease}:${String(event.kind)}` })
  }

  async #go(rest: Rest, scope: string, held: Held): Promise<number> {
    const { engine } = this.deps
    try {
      if (held.ended) {
        this.#state = { kind: 'ending', run: held.run }
        await this.#marks(rest, held, { kind: 'turnEnd', status: STATUS[held.ended.status], ...(held.ended.reason && { reason: held.ended.reason }) })
        const end = held.session ? await engine.head(held.session).catch(() => undefined) : undefined
        this.#keep(scope, ({ held: _held, ...book }) => (held.session && held.start !== undefined ? withTurn(book, held.bot.id, held.session, held.generation, held.run, { start: held.start, ...(end !== undefined && { end }) }) : book))
        return this.#to({ kind: 'idle' }, 0)
      }
      if (!held.began) return await this.#start(rest, scope, held)
      this.#state = { kind: 'running', run: held.run }
      // The app closed between the two: nothing ran.
      if (!held.session || !held.turn) return this.#end(scope, held, 'failed', 'app_closed')
      if (!held.told) {
        await this.#marks(rest, held, { kind: 'user' })
        this.#hold(scope, { ...held, told: true })
        return 0
      }
      const ended = await this.#wait(held)
      if (ended) return this.#end(scope, held, ended)
      if (this.#engineSince !== undefined && this.#now() - this.#engineSince > ENGINE_GONE_MS) return this.#end(scope, held, 'failed', 'engine_unavailable')
      const renewed = obj(await rest.post(turnPath(held.run, 'renew'), { token: held.token }))
      const lease = num(renewed.leaseUntilMs) ?? held.leaseUntilMs
      if (renewed.stop === true) {
        await engine.stop(held.session).catch((error: unknown) => log('warn', `local bot turns: the agent did not stop (${said(error)})`))
        return this.#end(scope, { ...held, leaseUntilMs: lease }, 'stopped')
      }
      this.#hold(scope, { ...held, leaseUntilMs: lease })
      return 0
    } catch (error) {
      if (lost(error) || this.#now() >= held.leaseUntilMs) {
        if (held.session && held.turn && !held.ended) await engine.stop(held.session).catch(() => {})
        return this.#drop(scope, held, lost(error) ? said(error) : 'lease lapsed')
      }
      log('warn', `local bot turns: ${said(error)}, trying again`)
      return Math.max(LEAST_MS, Math.min(BACKOFF_MS, (held.leaseUntilMs - this.#now()) / 3))
    }
  }

  /** claimed → running, or → ending when the engine refuses it. */
  async #start(rest: Rest, scope: string, held: Held): Promise<number> {
    this.#state = { kind: 'claimed', run: held.run }
    // Before the agent sees a word: a turn that began is never run a second time.
    await this.#marks(rest, held, { kind: 'turnStart' })
    const began: Held = { ...held, began: true }
    this.#hold(scope, began)
    const book = this.deps.store.read(scope)
    const was = book.bots[held.bot.id]
    const session = !held.opening && was && was.generation === held.generation ? was.session : undefined
    let started
    try {
      started = await this.deps.engine.start({ session, bot: held.bot, prompt: held.prompt, key: held.run })
    } catch (error) {
      log('warn', `local bot turns: the engine did not take the turn (${said(error)})`)
      return this.#end(scope, began, 'failed', 'start_failed')
    }
    const running: Held = { ...began, ...started }
    this.#keep(scope, (book) => ({ ...withTurn(book, held.bot.id, started.session, held.generation, held.run, { start: started.start }), held: running }))
    this.#state = { kind: 'running', run: held.run }
    return 0
  }

  /** Waits for the engine's turn until the next renew is due. */
  async #wait(held: Held): Promise<Ended | undefined> {
    const ms = Math.max(LEAST_MS, Math.min(RENEW_MS, (held.leaseUntilMs - this.#now()) / 3))
    try {
      const ended = await this.deps.engine.wait(held.session!, held.turn!, ms)
      this.#engineSince = undefined
      return ended
    } catch (error) {
      // The engine restarts, or is gone for now: the lease is kept meanwhile.
      this.#engineSince ??= this.#now()
      log('warn', `local bot turns: the engine did not answer (${said(error)})`)
      return undefined
    }
  }

  #end(scope: string, held: Held, status: Ended, reason?: string) {
    this.#engineSince = undefined
    this.#hold(scope, { ...held, ended: { status, ...(reason && { reason }) } })
    return this.#to({ kind: 'ending', run: held.run }, 0)
  }
}
